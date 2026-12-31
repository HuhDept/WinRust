use crate::*;
use crate::exact as fs;
use super::{UndoAction, run::UndoOutcome};

pub(crate) fn already_exists_text(path: &Path) -> String {
    trf!("rust_explorer.already_exists", path.display())
}

pub(super) fn not_found_text(path: &Path) -> String {
    trf!("rust_explorer.not_found", path.display())
}

pub(super) fn moved_missing_text(path: &Path) -> String {
    trf!("rust_explorer.the_moved_item_is_no_longer_there", path.display())
}

/// Removes a folder / file made by New folder / New text document, never anything that has been filled in, changed
/// since it was `made` or replaced by a link.
pub(super) fn remove_created(path: &Path, made: super::Made) -> Result<(), String> {
    let md = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let kind = md.file_type();
    if kind.is_symlink() {
        return Err(trf!("rust_explorer.the_item_is_now_a_link_and_was_not_remov", path.display()));
    }
    if kind.is_dir() {
        let empty = fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?.next().is_none();
        if !empty { return Err(trf!("rust_explorer.the_folder_is_not_empty", path.display())); }
        fs::remove_dir(path).map_err(|e| format!("{}: {e}", path.display()))
    } else if kind.is_file() {
        if md.len() != made.0 || (made.0 != 0 && md.modified().ok() != made.1) { return Err(trf!("rust_explorer.the_file_has_been_changed", path.display())); }
        fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))
    } else {
        Err(trf!("rust_explorer.the_item_is_no_longer_a_regular_file_or", path.display()))
    }
}

pub(super) fn recreate_created(path: &Path, dir: bool) -> Result<(), String> {
    let r = if dir {
        fs::create_dir(path)
    } else {
        fs::OpenOptions::new().write(true).create_new(true).open(fs::exact(path)).map(drop)
    };
    r.map_err(|e| format!("{}: {e}", path.display()))
}

enum Step {
    Done,
    Cancelled,
    Failed(String),
}

fn move_back_one(h: HWND, orig: &Path, cur: &Path) -> Step {
    if fs::symlink_metadata(orig).is_ok() { return Step::Failed(already_exists_text(orig)); }
    if fs::symlink_metadata(cur).is_err() { return Step::Failed(moved_missing_text(cur)); }
    let Some(parent) = orig.parent() else { return Step::Failed(orig.display().to_string()); };
    if let Err(e) = fs::create_dir_all(parent) { return Step::Failed(format!("{}: {e}", parent.display())); }
    if jobs::same_volume(cur, orig) {
        match recycle::move_no_replace(cur, orig) {
            Ok(()) => Step::Done,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Step::Failed(already_exists_text(orig)),
            Err(e) => Step::Failed(format!("{}: {e}", orig.display())),
        }
    } else {
        // Shell move with the exact destination name: no intermediate "cur_name" that could collide in `parent`.
        match sh::move_as(h, cur, orig) {
            sh::Outcome::Done => Step::Done,
            sh::Outcome::Cancelled => Step::Cancelled,
            sh::Outcome::Failed(e) => Step::Failed(e),
        }
    }
}

fn move_forward_one(h: HWND, orig: &Path, cur: &Path) -> Step {
    if fs::symlink_metadata(orig).is_err() { return Step::Failed(not_found_text(orig)); }
    if fs::symlink_metadata(cur).is_ok() { return Step::Failed(already_exists_text(cur)); }
    let Some(parent) = cur.parent() else { return Step::Failed(cur.display().to_string()); };
    if fs::symlink_metadata(parent).is_err() { return Step::Failed(not_found_text(parent)); }
    if jobs::same_volume(orig, cur) {
        match recycle::move_no_replace(orig, cur) {
            Ok(()) => Step::Done,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Step::Failed(already_exists_text(cur)),
            Err(e) => Step::Failed(format!("{}: {e}", cur.display())),
        }
    } else {
        match sh::move_as(h, orig, cur) {
            sh::Outcome::Done => Step::Done,
            sh::Outcome::Cancelled => Step::Cancelled,
            sh::Outcome::Failed(e) => Step::Failed(e),
        }
    }
}

pub(super) fn move_back(h: HWND, pairs: &[(PathBuf, PathBuf)]) -> UndoOutcome {
    let mut completed = Vec::new();
    let mut remaining = Vec::new();
    let mut errors = Vec::new();
    for (i, pair) in pairs.iter().enumerate() {
        let (orig, cur) = pair;
        match move_back_one(h, orig, cur) {
            Step::Done => completed.push(pair.clone()),
            Step::Cancelled => {
                remaining.extend_from_slice(&pairs[i..]);
                return UndoOutcome { remaining: Some(UndoAction::Move(remaining)), completed: (!completed.is_empty()).then_some(UndoAction::Move(completed)), error: None };
            }
            Step::Failed(e) => {
                errors.push(e);
                remaining.push(pair.clone());
            }
        }
    }
    UndoOutcome {
        remaining: (!remaining.is_empty()).then_some(UndoAction::Move(remaining)),
        completed: (!completed.is_empty()).then_some(UndoAction::Move(completed)),
        error: (!errors.is_empty()).then(|| trf!("rust_explorer.couldn_t_move_back", errors.join("\n"))),
    }
}

pub(super) fn move_forward(h: HWND, pairs: &[(PathBuf, PathBuf)]) -> UndoOutcome {
    let mut completed = Vec::new();
    let mut remaining = Vec::new();
    let mut errors = Vec::new();
    for (i, pair) in pairs.iter().enumerate() {
        let (orig, cur) = pair;
        match move_forward_one(h, orig, cur) {
            Step::Done => completed.push(pair.clone()),
            Step::Cancelled => {
                remaining.extend_from_slice(&pairs[i..]);
                return UndoOutcome { remaining: Some(UndoAction::Move(remaining)), completed: (!completed.is_empty()).then_some(UndoAction::Move(completed)), error: None };
            }
            Step::Failed(e) => {
                errors.push(e);
                remaining.push(pair.clone());
            }
        }
    }
    UndoOutcome {
        remaining: (!remaining.is_empty()).then_some(UndoAction::Move(remaining)),
        completed: (!completed.is_empty()).then_some(UndoAction::Move(completed)),
        error: (!errors.is_empty()).then(|| errors.join("\n")),
    }
}

/// Several renamed at once go back (`undo`) or forward again; one that cannot stays for the next try.
pub(super) fn rename_many(h: HWND, pairs: &[(PathBuf, PathBuf)], undo: bool) -> UndoOutcome {
    let way: Vec<(PathBuf, PathBuf)> = pairs.iter().map(|(orig, now)| if undo { (now.clone(), orig.clone()) } else { (orig.clone(), now.clone()) }).collect();
    let (at, error) = batch_rename::run(h, &way, false);
    let (completed, remaining) = sort_renamed(pairs, at, undo);
    let action = |v: Vec<_>| (!v.is_empty()).then_some(UndoAction::Renames(v));
    UndoOutcome { remaining: action(remaining), completed: action(completed), error }
}

type Pairs = Vec<(PathBuf, PathBuf)>;

/// (done, still to do) by where each file is after `rename_many`; both keep the name the file really has.
fn sort_renamed(pairs: &[(PathBuf, PathBuf)], at: Vec<PathBuf>, undo: bool) -> (Pairs, Pairs) {
    let (mut done, mut left) = (vec![], vec![]);
    for ((orig, now), at) in pairs.iter().zip(at) {
        let home = at == *orig;
        let pair = (orig.clone(), if home { now.clone() } else { at });
        if home == undo { done.push(pair) } else { left.push(pair) }
    }
    (done, left)
}

fn copy_forward_one(h: HWND, src: &Path, dst: &Path, tracker: &super::copies::Tracker) -> Step {
    if fs::symlink_metadata(src).is_err() { return Step::Failed(not_found_text(src)); }
    if fs::symlink_metadata(dst).is_ok() { return Step::Failed(already_exists_text(dst)); }
    let Some(parent) = dst.parent() else { return Step::Failed(dst.display().to_string()); };
    if fs::symlink_metadata(parent).is_err() { return Step::Failed(not_found_text(parent)); }
    match sh::tracked_copy_as(h, src, dst, Some(tracker)) {
        sh::Outcome::Done => Step::Done,
        sh::Outcome::Cancelled => Step::Cancelled,
        sh::Outcome::Failed(e) => Step::Failed(e),
    }
}

pub(super) fn copy_forward(h: HWND, items: &[super::copies::CopyRecord]) -> UndoOutcome {
    let mut completed = Vec::new();
    let mut remaining = Vec::new();
    let mut errors = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let tracker = super::copies::Tracker::default();
        match copy_forward_one(h, &item.src, &item.dst, &tracker) {
            Step::Done => completed.extend(tracker.finish(vec![(item.src.clone(), item.dst.clone())])),
            Step::Cancelled => {
                remaining.extend_from_slice(&items[i..]);
                break;
            }
            Step::Failed(e) => {
                errors.push(e);
                remaining.push(item.clone());
            }
        }
    }
    // Redo creates new files with new identities even at the same paths.
    UndoOutcome {
        remaining: (!remaining.is_empty()).then_some(UndoAction::Copy(remaining)),
        completed: (!completed.is_empty()).then_some(UndoAction::Copy(completed)),
        error: (!errors.is_empty()).then(|| errors.join("\n")),
    }
}

#[cfg(test)]
#[test]
fn shell_copy_and_redo_record_the_actual_new_files() {
    use std::fs;
    sh::init();
    let root = std::env::temp_dir().join(format!("rx-shell-copy-history-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    let source = root.join("notes.txt");
    fs::write(&source, "original").unwrap();
    let target = dest.join("notes.txt");
    let tracker = super::copies::Tracker::default();
    let outcome = sh::tracked_fileop(ptr::null_mut(), sh::Op::Copy, std::slice::from_ref(&source), &dest, Some(&tracker), false);
    assert!(matches!(outcome, sh::Outcome::Done));
    let old = tracker.finish(vec![(source, target.clone())]);
    assert!(old[0].unchanged(|| true));
    fs::rename(&target, root.join("aside")).unwrap();
    let result = copy_forward(ptr::null_mut(), &old);
    let Some(UndoAction::Copy(new)) = result.completed else { panic!("redo failed: {:?}", result.error) };
    assert!(!old[0].unchanged(|| true));
    assert!(new[0].unchanged(|| true));
    fs::write(&target, "edited").unwrap();
    assert!(!new[0].unchanged(|| true));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
#[test]
fn undone_and_redone_renames_are_sorted_by_where_the_files_are() {
    let p = |v: &[(&str, &str)]| -> Pairs { v.iter().map(|(a, b)| (a.into(), b.into())).collect() };
    let batch = p(&[("a", "1"), ("b", "2"), ("c", "3")]);
    let at = |v: [&str; 3]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
    // undo: a is back, b was locked, c is stuck under a temporary name
    assert_eq!(sort_renamed(&batch, at(["a", "2", "~c"]), true), (p(&[("a", "1")]), p(&[("b", "2"), ("c", "~c")])));
    // redo: b was locked and keeps its place in the redo list
    assert_eq!(sort_renamed(&batch, at(["1", "b", "3"]), false), (p(&[("a", "1"), ("c", "3")]), p(&[("b", "2")])));
}
