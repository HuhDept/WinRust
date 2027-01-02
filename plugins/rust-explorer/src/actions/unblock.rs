//! "Unblock": the explicit action that removes the Mark of the Web (`Zone.Identifier`) of the selected picture.
//! Opening, previewing, copying or extracting a file never removes the mark.

use super::*;

/// The menu entry is offered only for one picture that still carries its Mark of the Web.
pub(crate) fn available(path: &Path) -> bool {
    path.is_file() && is_pic(path) && zipx::mark::marked(path)
}

pub(crate) fn label() -> &'static str { tr!("common_lib.ctx_unblock") }

/// Text and whether it is a warning for the outcome of an Unblock of `path`.
fn outcome(path: &Path, result: Result<(), zipx::mark::UnblockError>) -> (bool, String) {
    match result {
        Ok(()) => (false, trf!("rust_explorer.unblocked", path.display())),
        Err(zipx::mark::UnblockError::Missing | zipx::mark::UnblockError::NotAFile) => (
            true,
            trf!("rust_explorer.couldn_t_unblock", path.display(), tr!("rust_explorer.file_or_folder_unavailable")),
        ),
        Err(zipx::mark::UnblockError::NoMark) => (
            true,
            trf!("rust_explorer.couldn_t_unblock", path.display(), tr!("rust_explorer.the_file_has_no_mark_of_the_web")),
        ),
        Err(zipx::mark::UnblockError::Io(e)) => (true, trf!("rust_explorer.couldn_t_unblock", path.display(), e)),
    }
}

/// Removes the Mark of the Web of `path` and reports the result; a failure is never shown as success.
pub(crate) fn run(h: HWND, path: &Path) {
    let (warning, text) = outcome(path, zipx::mark::unblock(path));
    if text.trim().is_empty() { return; }
    let icon = if warning { MB_ICONWARNING } else { MB_ICONINFORMATION };
    unsafe { MessageBoxW(h, w(&text).as_ptr(), w("WinRust Explorer").as_ptr(), icon) };
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
    fn dir(tag: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("rx-unblock-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn marked_file(d: &Dir, name: &str) -> PathBuf {
        let f = d.0.join(name);
        fs::write(&f, "data").unwrap();
        zipx::mark::put(&f, "[ZoneTransfer]\r\nZoneId=3\r\n");
        f
    }

    #[test]
    fn only_a_marked_picture_offers_unblock() {
        let d = dir("available");
        if !zipx::mark::marked(&marked_file(&d, "probe.jpg")) { return; } // no streams on this volume
        for name in ["photo.jpg", "photo.PNG", "photo.webp", "photo.heic", "photo.tiff"] {
            assert!(available(&marked_file(&d, name)), "{name}");
        }
        // documents, programs, scripts and archives are never offered and never unblocked automatically
        for name in ["notes.txt", "report.docx", "setup.exe", "run.bat", "run.cmd", "run.ps1", "archive.zip"] {
            assert!(!available(&marked_file(&d, name)), "{name}");
        }
        let clean = d.0.join("clean.jpg");
        fs::write(&clean, "data").unwrap();
        assert!(!available(&clean));
        assert!(!available(&d.0.join("missing.jpg")));
    }

    #[test]
    fn outcome_never_reports_a_failure_as_success() {
        let p = Path::new(r"C:\Pictures\photo.jpg");
        let (warn_ok, ok) = outcome(p, Ok(()));
        assert!(!warn_ok && ok.contains("photo.jpg"));
        for err in [
            zipx::mark::UnblockError::Missing,
            zipx::mark::UnblockError::NotAFile,
            zipx::mark::UnblockError::NoMark,
            zipx::mark::UnblockError::Io(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied")),
        ] {
            let (warning, text) = outcome(p, Err(err));
            assert!(warning, "an error must be shown as a warning");
            assert!(text.contains("photo.jpg") && text != ok);
        }
    }

    #[test]
    fn explicit_unblock_removes_the_mark() {
        let d = dir("run");
        let f = marked_file(&d, "photo.jpg");
        if !zipx::mark::marked(&f) { return; }
        assert!(available(&f));
        let (warning, text) = outcome(&f, zipx::mark::unblock(&f));
        assert!(!warning && text.contains("photo.jpg"));
        assert!(!zipx::mark::marked(&f));
        assert!(!available(&f));
        assert_eq!(fs::read(&f).unwrap(), b"data");
    }
}
