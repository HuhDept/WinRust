//! Stages drag-source temp extracts in our own temp folder before the source cleans its folder up.
//!
//! A viewer that extracts into `%TEMP%` and does not honour OLE's async drop handshake deletes its
//! extraction as soon as `IDropTarget::Drop` returns. Taking the items into `%TEMP%\WinRust-drop`
//! (a rename on the same volume, copying only when that fails) while the source files still exist
//! lets the real transfer (with its conflict prompts, undo and progress) run afterwards on paths
//! that outlive the drag.

use super::*;
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;
use winrust_common::zip_temp::remove_extraction;

const REPARSE: u32 = 0x400;

/// Staged copies of a drop and the `.done` marker that guards their cleanup.
pub(crate) struct StagedDrop {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) cleanup: PathBuf,
}

struct Claimed {
    dir: PathBuf,
    marker: PathBuf,
    marker_file: Option<File>,
}

fn is_reparse(m: &fs::Metadata) -> bool {
    m.file_attributes() & REPARSE != 0
}

fn link_error() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Unsupported, "link inside the dropped item")
}

/// Rejects links in the item's own tree and in the path leading to it: moving through a junction
/// would take files that do not belong to the extraction.
fn reject_links(path: &Path) -> std::io::Result<()> {
    let mut cur = Some(path);
    while let Some(p) = cur {
        if p.as_os_str().is_empty() { break; }
        if is_reparse(&fs::symlink_metadata(p)?) { return Err(link_error()); }
        cur = p.parent();
    }
    fn tree(dir: &Path) -> std::io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let child = entry?.path();
            let meta = fs::symlink_metadata(&child)?;
            if is_reparse(&meta) { return Err(link_error()); }
            if meta.is_dir() { tree(&child)?; }
        }
        Ok(())
    }
    if fs::symlink_metadata(path)?.is_dir() { tree(path)?; }
    Ok(())
}

#[allow(clippy::permissions_set_readonly_false)] // Windows only: clears the read-only attribute so cleanup can delete the copy
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if is_reparse(&meta) {
        return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "link inside the dropped folder"));
    }
    if meta.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        fs::copy(from, to)?;
        let mut perms = fs::metadata(to)?.permissions();
        perms.set_readonly(false);
        fs::set_permissions(to, perms)?;
    }
    Ok(())
}

#[allow(clippy::permissions_set_readonly_false)] // Windows only: a renamed copy keeps the source's read-only mark
fn clear_readonly(path: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if is_reparse(&meta) {
        return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "link inside the dropped folder"));
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            clear_readonly(&entry?.path())?;
        }
    }
    if meta.permissions().readonly() {
        let mut perms = meta.permissions();
        perms.set_readonly(false);
        fs::set_permissions(path, perms)?;
    }
    Ok(())
}

/// Removes only what we created inside our own staging folder: links put there by someone else
/// are left alone and stop the parent from being removed.
#[allow(clippy::permissions_set_readonly_false)]
fn remove_owned(path: &Path) -> std::io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if is_reparse(&meta) {
        return Ok(());
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            remove_owned(&entry?.path())?;
        }
        match fs::remove_dir(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    } else {
        if meta.permissions().readonly() {
            let mut perms = meta.permissions();
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

fn ensure_root(root: &Path) -> std::io::Result<()> {
    let plain = |m: &fs::Metadata| m.is_dir() && !is_reparse(m);
    match fs::symlink_metadata(root) {
        Ok(m) if plain(&m) => Ok(()),
        Ok(_) => Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "the staging root is not a plain folder")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match fs::create_dir(root) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => match fs::symlink_metadata(root) {
                Ok(m) if plain(&m) => Ok(()),
                _ => Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "the staging root is not a plain folder")),
            },
            Err(e) => Err(e),
        },
        Err(e) => Err(e),
    }
}

/// Claims a staging folder and its marker exclusively; a folder or marker already taken (another
/// process, a leftover or a collision) is skipped, never reused or cleaned by us.
fn claim_in(root: &Path, pid: u32, next: &AtomicUsize) -> std::io::Result<Claimed> {
    loop {
        let n = next.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("{pid}-{n}"));
        let marker = dir.with_extension("done");
        match fs::create_dir(&dir) {
            Ok(()) => match OpenOptions::new().write(true).create_new(true).open(&marker) {
                Ok(file) => return Ok(Claimed { dir, marker, marker_file: Some(file) }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let _ = fs::remove_dir(&dir); // empty and ours
                    continue;
                }
                Err(e) => {
                    let _ = fs::remove_dir(&dir);
                    return Err(e);
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Takes `paths` (files or folders) into a fresh `%TEMP%\WinRust-drop\<pid>-<n>` folder, renaming
/// them when possible and copying them otherwise.
pub(crate) fn stage(paths: &[PathBuf]) -> Result<StagedDrop, String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = env::temp_dir().join("WinRust-drop");
    super::from_zip::clean_old(&root, SystemTime::now());
    ensure_root(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut claimed = claim_in(&root, std::process::id(), &NEXT).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut staged = Vec::with_capacity(paths.len());
    let result = (|| -> Result<(), String> {
        for p in paths {
            let name = p.file_name().ok_or_else(|| format!("{}: no file name", p.display()))?;
            reject_links(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let is_dir = fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()))?.is_dir();
            let target = jobs::free_name(&claimed.dir, &name.to_string_lossy(), is_dir);
            match fs::rename(p, &target) {
                Ok(()) => {
                    clear_readonly(&target).map_err(|e| format!("{}: {e}", p.display()))?;
                    moved.push((p.clone(), target.clone()));
                }
                Err(_) => copy_tree(p, &target).map_err(|e| format!("{}: {e}", p.display()))?,
            }
            staged.push(target);
        }
        if let Some(file) = claimed.marker_file.as_ref() {
            file.set_modified(SystemTime::now()).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            claimed.marker_file.take(); // close the handle; the marker stays as the cleanup guard
            Ok(StagedDrop { paths: staged, cleanup: claimed.marker.clone() })
        }
        Err(e) => {
            // Put renamed items back before dropping our own folder; copied items disappear with it.
            let mut rollback_failed = false;
            for (orig, target) in moved.iter().rev() {
                if target.exists() && !orig.exists() && fs::rename(target, orig).is_err() {
                    rollback_failed = true;
                }
            }
            if rollback_failed {
                // Never delete files that could not be returned; let the normal age sweep remove this later.
                if let Some(file) = claimed.marker_file.as_ref() {
                    let _ = file.set_modified(SystemTime::now());
                }
                claimed.marker_file.take();
            } else {
                claimed.marker_file.take();
                let _ = fs::remove_file(&claimed.marker);
                let _ = remove_owned(&claimed.dir);
            }
            Err(e)
        }
    }
}

/// Removes a staged drop once its transfer is done (or never started), off the UI thread.
pub(crate) fn cleanup_stage(cleanup: Option<PathBuf>) {
    let Some(marker) = cleanup else { return };
    let spare = marker.clone();
    let spawned = std::thread::Builder::new().name("stage-cleanup".into()).spawn(move || {
        let _ = remove_extraction(&marker, None);
    });
    if spawned.is_err() {
        let _ = remove_extraction(&spare, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_gone(path: &Path) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while path.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!path.exists(), "{} was not cleaned up in time", path.display());
    }

    fn temp_base(name: &str) -> PathBuf {
        let base = env::temp_dir().join(format!("rx-stage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    #[test]
    fn staging_takes_nested_items_and_cleans_up_by_marker() {
        let base = temp_base("test");
        let src = base.join("src");
        fs::create_dir_all(src.join("folder")).unwrap();
        fs::write(src.join("note.txt"), b"note").unwrap();
        fs::write(src.join("folder").join("deep.bin"), [1u8, 2, 3]).unwrap();
        let extra = base.join("extra.txt");
        fs::write(&extra, b"extra").unwrap();
        let staged = stage(&[src.clone(), extra.clone()]).unwrap();
        assert_eq!(staged.paths.len(), 2);
        assert!(staged.paths[0].starts_with(env::temp_dir().join("WinRust-drop")));
        assert_eq!(fs::read(staged.paths[0].join("note.txt")).unwrap(), b"note");
        assert_eq!(fs::read(staged.paths[0].join("folder").join("deep.bin")).unwrap(), [1, 2, 3]);
        assert_eq!(fs::read(&staged.paths[1]).unwrap(), b"extra");
        // the source can disappear now; the staged copy is independent
        fs::remove_dir_all(&base).unwrap();
        assert!(staged.paths[0].join("folder").join("deep.bin").is_file());
        let marker = staged.cleanup.clone();
        cleanup_stage(Some(marker.clone()));
        wait_gone(&marker);
        assert!(!staged.paths[0].exists());
        assert!(!staged.paths[1].exists());
    }

    #[test]
    fn staging_moves_same_volume_items_out_of_the_source() {
        let base = temp_base("move");
        let file = base.join("inside.txt");
        fs::write(&file, b"payload").unwrap();
        let staged = stage(std::slice::from_ref(&file)).unwrap();
        assert!(!file.exists(), "same-volume staging renames instead of copying");
        assert_eq!(fs::read(&staged.paths[0]).unwrap(), b"payload");
        cleanup_stage(Some(staged.cleanup.clone()));
        wait_gone(&staged.cleanup);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn staging_falls_back_to_copy_when_the_source_cannot_be_renamed() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_EXISTING};
        let base = temp_base("locked");
        let file = base.join("locked.txt");
        fs::write(&file, b"still readable").unwrap();
        let wide: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        let handle = unsafe {
            CreateFileW(wide.as_ptr(), GENERIC_READ, FILE_SHARE_READ, std::ptr::null(), OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut())
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE, "test setup must hold the source without delete sharing");
        let staged = stage(std::slice::from_ref(&file)).unwrap();
        assert!(file.exists(), "copy fallback leaves the source in place");
        assert_eq!(fs::read(&staged.paths[0]).unwrap(), b"still readable");
        unsafe { CloseHandle(handle) };
        cleanup_stage(Some(staged.cleanup.clone()));
        wait_gone(&staged.cleanup);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn staging_missing_source_reports_an_error_and_leaves_no_stage() {
        let missing = env::temp_dir().join(format!("rx-stage-missing-{}-nope", std::process::id()));
        let err = stage(std::slice::from_ref(&missing)).err().expect("missing source must fail");
        assert!(err.contains("nope"), "{err}");
    }

    #[test]
    fn cancelling_a_staged_drop_cleans_its_stage_and_marker() {
        let base = temp_base("cancel");
        let file = base.join("cancelled.txt");
        fs::write(&file, b"cancelled").unwrap();
        let staged = stage(std::slice::from_ref(&file)).unwrap();
        let marker = staged.cleanup.clone();
        assert!(staged.paths[0].is_file() && marker.is_file());
        // A cancelled transfer never runs, but its completion path still drops the staged data.
        cleanup_stage(Some(marker.clone()));
        wait_gone(&marker);
        assert!(!staged.paths[0].exists());
        cleanup_stage(None); // no marker: nothing to do
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_taken_stage_dir_or_marker_is_never_reused_or_deleted() {
        let base = temp_base("claim");
        let next = AtomicUsize::new(0);
        let pid = std::process::id();
        let foreign_dir = base.join(format!("{pid}-0"));
        fs::create_dir_all(&foreign_dir).unwrap();
        fs::write(foreign_dir.join("keep.txt"), b"not ours").unwrap();
        let foreign_marker = base.join(format!("{pid}-1.done"));
        fs::write(&foreign_marker, b"someone else").unwrap();
        let mut claimed = claim_in(&base, pid, &next).unwrap();
        assert_eq!(claimed.dir, base.join(format!("{pid}-2")));
        assert_eq!(fs::read(foreign_dir.join("keep.txt")).unwrap(), b"not ours");
        assert_eq!(fs::read(&foreign_marker).unwrap(), b"someone else");
        claimed.marker_file.take();
        let _ = fs::remove_file(&claimed.marker);
        let _ = remove_owned(&claimed.dir);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn staging_rejects_a_path_through_a_junction() {
        let base = temp_base("junction");
        let real = base.join("real");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("mine.txt"), b"keep").unwrap();
        let link = base.join("link");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&real)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !made {
            let _ = fs::remove_dir_all(&base);
            return; // junction creation unavailable in this environment
        }
        let err = stage(&[link.join("mine.txt")]).err().expect("a path through a junction is not staged");
        assert!(err.contains("link"), "{err}");
        assert_eq!(fs::read(real.join("mine.txt")).unwrap(), b"keep");
        let _ = fs::remove_dir(&link);
        let _ = fs::remove_dir_all(&base);
    }
}
