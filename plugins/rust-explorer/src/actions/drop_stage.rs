//! Stages drag-source temp extracts in our own temp folder before the source cleans its folder up.
//!
//! A viewer that extracts into `%TEMP%` and does not honour OLE's async drop handshake deletes its
//! extraction as soon as `IDropTarget::Drop` returns. Copying into `%TEMP%\WinRust-drop` while the
//! source files still exist lets the real transfer (with its conflict prompts, undo and progress)
//! run afterwards on paths that outlive the drag.

use super::*;
use winrust_common::zip_temp::remove_extraction;

/// Staged copies of a drop and the `.done` marker that guards their cleanup.
pub(crate) struct StagedDrop {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) cleanup: PathBuf,
}

#[allow(clippy::permissions_set_readonly_false)] // Windows only: it clears the read-only attribute so cleanup can delete the copy
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.file_attributes() & 0x400 != 0 {
        return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "link inside the dropped folder"));
    }
    if meta.is_dir() {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        std::fs::copy(from, to)?;
        let mut perms = std::fs::metadata(to)?.permissions();
        perms.set_readonly(false);
        std::fs::set_permissions(to, perms)?;
    }
    Ok(())
}

/// Copies `paths` (files or folders) into a fresh `%TEMP%\WinRust-drop\<pid>-<n>` folder.
pub(crate) fn stage(paths: &[PathBuf]) -> Result<StagedDrop, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let root = env::temp_dir().join("WinRust-drop");
    super::from_zip::clean_old(&root, std::time::SystemTime::now());
    let out = loop {
        let out = root.join(format!("{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        if !out.exists() { break out; }
    };
    let marker = out.with_extension("done");
    let staged = (|| -> Result<Vec<PathBuf>, String> {
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let mut staged = Vec::with_capacity(paths.len());
        for p in paths {
            let name = p.file_name().ok_or_else(|| format!("{}: no file name", p.display()))?;
            let is_dir = std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
            let target = jobs::free_name(&out, &name.to_string_lossy(), is_dir);
            copy_tree(p, &target).map_err(|e| format!("{}: {e}", p.display()))?;
            staged.push(target);
        }
        std::fs::write(&marker, b"").map_err(|e| e.to_string())?;
        Ok(staged)
    })();
    match staged {
        Ok(paths) => Ok(StagedDrop { paths, cleanup: marker }),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&out);
            Err(e)
        }
    }
}

/// Removes a staged drop once its transfer is done (or never started).
pub(crate) fn cleanup_stage(cleanup: Option<PathBuf>) {
    if let Some(marker) = cleanup {
        let _ = remove_extraction(&marker, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_copies_nested_items_and_cleans_up_by_marker() {
        let base = env::temp_dir().join(format!("rx-stage-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("src");
        std::fs::create_dir_all(src.join("folder")).unwrap();
        std::fs::write(src.join("note.txt"), b"note").unwrap();
        std::fs::write(src.join("folder").join("deep.bin"), [1u8, 2, 3]).unwrap();
        let staged = stage(&[src.clone(), src.join("note.txt")]).unwrap();
        assert_eq!(staged.paths.len(), 2);
        assert!(staged.paths[0].starts_with(env::temp_dir().join("WinRust-drop")));
        assert_eq!(std::fs::read(staged.paths[0].join("note.txt")).unwrap(), b"note");
        assert_eq!(std::fs::read(staged.paths[0].join("folder").join("deep.bin")).unwrap(), [1, 2, 3]);
        assert_eq!(std::fs::read(&staged.paths[1]).unwrap(), b"note");
        // the source can disappear now; the staged copy is independent
        std::fs::remove_dir_all(&base).unwrap();
        assert!(staged.paths[0].join("folder").join("deep.bin").is_file());
        let marker = staged.cleanup.clone();
        cleanup_stage(Some(marker.clone()));
        assert!(!marker.exists());
        assert!(!staged.paths[0].exists());
        assert!(!staged.paths[1].exists());
    }

    #[test]
    fn staging_missing_source_reports_an_error_and_leaves_no_stage() {
        let missing = env::temp_dir().join(format!("rx-stage-missing-{}-nope", std::process::id()));
        let err = stage(std::slice::from_ref(&missing)).err().expect("missing source must fail");
        assert!(err.contains("nope"), "{err}");
    }
}
