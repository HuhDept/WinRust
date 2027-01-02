//! rust-explorer: things inside a .zip as files on disk, for the clipboard, a drag and "open".

use super::*;

/// Things from an archive as real files in a temp folder: the clipboard, drag and "open with" need files on disk. One path per name.
/// Folders of earlier days are cleaned up here.
pub(crate) fn materialize(arc: &Path, names: &[String]) -> Result<Vec<PathBuf>, String> {
    let out = temp_out();
    zipx::extract_some(arc, names, &out)?;
    Ok(taken_out(&out, names))
}

/// A new temp folder for things from an archive.
fn temp_out() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let root = env::temp_dir().join("WinRust-zip");
    clean_old(&root, std::time::SystemTime::now());
    // never into a folder an earlier run (same process id) left behind
    loop {
        let out = root.join(format!("{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
        if !out.exists() { break out; }
    }
}

/// `names` are in the temp folder `out` now: one path for each.
pub(crate) fn taken_out(out: &Path, names: &[String]) -> Vec<PathBuf> {
    let _ = fs::write(out.with_extension("done"), ""); // newer than anything just taken out
    // where the extraction put them: a name Windows cannot store was changed on the way out
    names.iter().filter_map(|n| zipx::safe_path(out, n.rsplit('/').next().unwrap_or(n)).ok().flatten()).collect()
}

/// Much to take out of an archive: a job with its progress and Cancel does it, then opens the file or fills the clipboard.
/// False: not in an archive, or small enough to do at once.
pub(super) fn taken_by_job(h: HWND, paths: &[PathBuf], open: bool) -> bool {
    const BIG: u64 = 32 << 20;
    const STREAM_BG: u64 = 2 << 20;
    let Some((arc, names)) = zip_names(paths).filter(|(arc, names)| {
        // Stream-compressed TARs and larger TAR/RAR files skip synchronous UI-thread header scans.
        if jobs::tar_rar::is_stream_compressed(arc)
            || (jobs::tar_rar::stem(arc).is_some() && fs::metadata(arc).is_ok_and(|m| m.len() > STREAM_BG))
        {
            return true;
        }
        zipx::size_of(arc, names) > BIG
    }) else { return false };
    jobs::take_out(h as isize, arc, names, temp_out(), open);
    true
}

/// Fallback when the Shell cannot supply virtual files. Large synchronous extractions froze the window (#3529): the job
/// takes it out to the clipboard instead, and the user is told to paste.
pub(crate) fn drag_taken_by_job(h: HWND, paths: &[PathBuf]) -> bool {
    let busy = jobs::busy(); // then the job is refused with its own words
    if !taken_by_job(h, paths, false) { return false; }
    if !busy { warn(h, tr!("rust_explorer.this_is_too_much_to_drag_out_of_the_arch")); }
    true
}

/// Copy / Cut of `paths`, things in an archive too.
pub(crate) fn copy_paths(h: HWND, paths: &[PathBuf], cut: bool) {
    if taken_by_job(h, paths, false) { return; }
    match real_paths(paths) {
        Ok(p) => if let Err(e) = sh::clip_set(h, &p, cut && !in_zip()) { warn(h, &e.message()) },
        Err(e) => warn(h, &e),
    }
}

/// Only a completion marker gives us a baseline. Directory creation time cannot tell us
/// whether someone edited a file during the first minute after extraction.
pub(super) fn clean_old(root: &Path, now: std::time::SystemTime) {
    use std::os::windows::fs::MetadataExt;
    use winrust_common::zip_temp::{remove_extraction, zip_marker};
    let Some(before) = now.checked_sub(std::time::Duration::from_secs(86_400)) else { return };
    if !std::fs::symlink_metadata(root).is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0) { return; }
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(zip_marker) {
            let _ = remove_extraction(&entry.path(), Some(before));
        }
    }
}

/// `paths` as files on disk: unchanged, or taken out of the archive they are in first.
pub(crate) fn real_paths(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    drag_paths(paths).map(|(p, _)| p)
}

/// `paths` for a drag, and whether they are fresh extracts from an archive (then the drag may only copy:
/// the extracted files are a temporary cache, not the user's originals).
pub(crate) fn drag_paths(paths: &[PathBuf]) -> Result<(Vec<PathBuf>, bool), String> {
    match zip_names(paths) {
        Some((arc, names)) => Ok((materialize(&arc, &names)?, true)),
        None => Ok((paths.to_vec(), false)),
    }
}

/// Such a job is done: the file opens, or the files are on the clipboard.
pub(crate) fn taken(h: HWND, mut files: Vec<PathBuf>, open: bool) {
    if open { unsafe { activate(h, files.remove(0), false) } } else if let Err(e) = sh::clip_set(h, &files, false) { warn(h, &e.message()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_paths_are_not_marked_as_archive_extracts() {
        let ordinary = vec![PathBuf::from(r"C:\Users\me\note.txt")];
        let (out, extract) = drag_paths(&ordinary).unwrap();
        assert_eq!(out, ordinary);
        assert!(!extract);
    }
}
