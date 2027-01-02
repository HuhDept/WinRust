//! What our own delete may not touch goes to the shell, which asks for administrator rights like Explorer (#4778).
use super::{Arc, Mutex, OleGuard, Path, PathBuf, Progress};
use crate::sh::Outcome;

/// The files and folders Windows refused to delete.
#[derive(Default)]
pub(super) struct Refused(Mutex<Vec<PathBuf>>);

impl Refused {
    /// Notes `path` when `e` says that access was denied; any other error is not for administrator rights.
    pub(super) fn takes(&self, path: &Path, e: &std::io::Error) -> bool {
        let denied = e.kind() == std::io::ErrorKind::PermissionDenied;
        if denied { self.0.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_owned()); }
        denied
    }

    /// The items of `from` that something refused is in: the shell deletes each with all that is left of it.
    pub(super) fn of(self, from: &[PathBuf]) -> Option<Vec<PathBuf>> {
        let refused = self.0.into_inner().unwrap_or_else(|e| e.into_inner());
        let left: Vec<_> = from.iter().filter(|root| refused.iter().any(|p| p.starts_with(root))).cloned().collect();
        (!left.is_empty()).then_some(left)
    }
}

/// All in one operation, so Windows asks once. The user has already confirmed the delete.
pub(super) fn delete(h: isize, left: &[PathBuf], p: &Arc<Progress>) -> Outcome {
    crate::jobs::foreground_io();
    match OleGuard::init() {
        Ok(_ole) => crate::sh::delete_permanent(h as *mut _, left, p.clone()).outcome,
        Err(e) => Outcome::Failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::delete_local, *};
    use std::{fs, os::windows::process::CommandExt};

    fn icacls(dir: &Path, args: &[&str]) {
        let done = std::process::Command::new("icacls").arg(dir).args(args).creation_flags(0x0800_0000).output().unwrap(); // CREATE_NO_WINDOW
        assert!(done.status.success(), "{done:?}");
    }

    #[test]
    fn a_folder_that_needs_administrator_rights_goes_to_the_shell() {
        let root = std::env::temp_dir().join(format!("rx-refused-{}", std::process::id()));
        let (program, mine) = (root.join("Program"), root.join("mine"));
        for d in [&program, &mine] {
            fs::create_dir_all(d.join("bin")).unwrap();
            fs::write(d.join("bin").join("a.dll"), "a").unwrap();
        }
        icacls(&program, &["/deny", "*S-1-1-0:(OI)(CI)(DE,DC)"]); // what a folder in Program Files answers without those rights
        let mut asked = vec![];
        let done = delete_local(&[program.clone(), mine.clone()], &Progress::new(String::new()), |left| {
            asked = left.to_vec();
            Outcome::Cancelled
        });
        let (kept, gone) = (program.join("bin").join("a.dll").exists(), !mine.exists());
        icacls(&program, &["/reset", "/T"]);
        fs::remove_dir_all(&root).unwrap();
        assert!(done.is_ok(), "{:?}", done.err().map(|e| e.message));
        assert_eq!(asked, [program]);
        assert!(kept && gone);
    }
}
