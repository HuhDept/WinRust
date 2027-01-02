//! Back and forward: the folders that were open, and which one a step leads to. Pure.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Step { To, Back, Forward, Stay }

#[derive(Default)]
pub(crate) struct Trail { back: Vec<PathBuf>, forward: Vec<PathBuf> }

impl Trail {
    pub(crate) fn target(&self, step: Step) -> Option<PathBuf> {
        match step { Step::Back => self.back.last(), Step::Forward => self.forward.last(), _ => None }.cloned()
    }

    /// `to` is open now, and `from` was before it.
    pub(crate) fn went(&mut self, step: Step, from: &Path, to: &Path) {
        if from.as_os_str().is_empty() || from == to { return; }
        match step {
            Step::Back => { self.back.pop(); self.forward.push(from.into()); }
            Step::Forward => { self.forward.pop(); self.back.push(from.into()); }
            Step::To => { self.back.push(from.into()); self.forward.clear(); }
            Step::Stay => {}
        }
    }

    /// The folder `step` leads to cannot be opened: the next press goes past it.
    pub(crate) fn gone(&mut self, step: Step) {
        match step { Step::Back => { self.back.pop(); } Step::Forward => { self.forward.pop(); } _ => {} }
    }
}

/// The row of `to` that leads to `from`, the folder one comes from: `C:\a\b\c` seen from `C:\a` is `b`, from the drives it is `C:\`.
pub(crate) fn child_towards(to: &Path, from: &Path) -> Option<String> {
    if to == Path::new(winrust_common::THIS_PC) { return from.ancestors().last().filter(|r| r.has_root()).map(|r| r.to_string_lossy().into_owned()); }
    let next = from.strip_prefix(to).ok()?.components().next()?;
    Some(next.as_os_str().to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward_walk_the_folders_that_were_open() {
        let (a, b, c) = (Path::new(r"C:\a"), Path::new(r"C:\b"), Path::new(r"C:\c"));
        let mut t = Trail::default();
        t.went(Step::To, Path::new(""), a);
        assert_eq!(t.target(Step::Back), None, "the first folder has none before it");
        t.went(Step::To, a, b);
        t.went(Step::To, b, c);
        t.went(Step::Back, c, b);
        assert_eq!((t.target(Step::Back).as_deref(), t.target(Step::Forward).as_deref()), (Some(a), Some(c)));
        t.went(Step::Forward, b, c);
        assert_eq!((t.target(Step::Back).as_deref(), t.target(Step::Forward)), (Some(b), None));
        t.gone(Step::Back);
        assert_eq!(t.target(Step::Back).as_deref(), Some(a), "a deleted folder is passed over");
        t.went(Step::Back, c, a);
        t.went(Step::Stay, a, a);
        t.went(Step::To, a, b);
        assert_eq!(t.target(Step::Forward), None, "going elsewhere ends the way forward");
    }

    #[test]
    fn the_folder_one_comes_from_is_found_in_the_one_above() {
        let pc = Path::new(winrust_common::THIS_PC);
        let from = Path::new(r"C:\a\b\c");
        assert_eq!(child_towards(Path::new(r"C:\a"), from).as_deref(), Some("b"));
        assert_eq!(child_towards(Path::new(r"C:\"), from).as_deref(), Some("a"));
        assert_eq!(child_towards(pc, from).as_deref(), Some(r"C:\"));
        assert_eq!(child_towards(Path::new(r"C:\x"), from), None);
        assert_eq!(child_towards(from, from), None);
        assert_eq!(child_towards(pc, pc), None);
    }
}
