//! Only replay the affected memberships. Windows, tabs, sort settings and other
//! files can all change while a file operation is running.
use super::*;
use crate::undo::UndoAction;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
struct Place { sheet: u64, index: usize, name: String }

#[derive(Clone, Default)]
pub(super) struct Snapshot(Vec<Place>);

#[derive(Clone)]
pub(crate) struct Change { before: Snapshot, after: Snapshot }

fn capture(fences: &[Fence]) -> Snapshot {
    Snapshot(fences.iter().flat_map(|f| &f.sheets).filter(|s| s.folder.is_none()).flat_map(|s|
        s.items.iter().enumerate().map(move |(index, name)| Place { sheet: s.id, index, name: name.clone() })
    ).collect())
}

pub(super) fn snapshot() -> Snapshot {
    FENCES.lock().map(|v| capture(&v)).unwrap_or_default()
}

pub(super) fn record(mut before: Snapshot, names: &[String], files: Option<UndoAction>) {
    let mut after = snapshot();
    before.0.retain(|p| names.contains(&p.name));
    after.0.retain(|p| names.contains(&p.name));
    if before.0 != after.0 {
        crate::undo::record(UndoAction::Fence(Change { before, after }, files.map(Box::new)));
    } else if let Some(files) = files {
        crate::undo::record(files);
    }
}

// Deletion and moves into a real directory run on workers. The periodic refresh
// can already have removed their source entries by the time the job completes.
thread_local! {
    static SOURCES: RefCell<HashMap<PathBuf, Vec<Place>>> = RefCell::new(HashMap::new());
}

pub(crate) fn remember(paths: &[PathBuf]) {
    if !desk() { return; }
    let dirs = sh::desktop_dirs();
    let current = snapshot();
    SOURCES.with_borrow_mut(|map| {
        if map.len() > 2048 { map.clear(); }
        for p in paths {
            if p.parent().is_none_or(|d| !dirs.iter().any(|root| root == d)) { continue; }
            map.remove(p);
            let places: Vec<_> = current.0.iter().filter(|x| p.file_name() == Some(x.name.as_ref())).cloned().collect();
            if !places.is_empty() { map.insert(p.clone(), places); }
        }
    });
}

pub(crate) fn attach(action: UndoAction) -> UndoAction {
    let mut before = Snapshot::default();
    SOURCES.with_borrow_mut(|map| {
        if map.is_empty() { return; }
        let mut take = |path: &PathBuf| {
            if let Some(places) = map.remove(path) { before.0.extend(places); }
        };
        match &action {
            UndoAction::Recycle(items) => { for it in items { take(&it.orig); } }
            UndoAction::Move(items) => { for (path, _) in items { take(path); } }
            _ => {}
        }
    });
    if before.0.is_empty() { return action; }
    UndoAction::Fence(Change { before, after: Snapshot::default() }, Some(Box::new(action)))
}

impl Change {
    fn update(&self, fences: &mut [Fence], redo: bool, exists: impl Fn(&str) -> bool) -> Vec<isize> {
        let (remove, add) = if redo { (&self.before, &self.after) } else { (&self.after, &self.before) };
        let mut dirty = vec![];
        for f in fences {
            for (k, s) in f.sheets.iter_mut().enumerate() {
                if s.folder.is_some() { continue; }
                let old = s.items.clone();
                s.items.retain(|name| !remove.0.iter().any(|p| p.sheet == s.id && p.name == *name));
                let mut places: Vec<_> = add.0.iter().filter(|p| p.sheet == s.id).collect();
                places.sort_by_key(|p| p.index);
                for p in places {
                    if !s.items.contains(&p.name) && exists(&p.name) {
                        s.items.insert(p.index.min(s.items.len()), p.name.clone());
                    }
                }
                if old != s.items && k == f.active {
                    f.sel.borrow_mut().clear();
                    dirty.push(f.hwnd.get());
                }
            }
        }
        dirty
    }

    pub(crate) fn apply(&self, redo: bool) {
        let dirs = sh::desktop_dirs();
        let dirty = FENCES.lock().map(|mut v| self.update(&mut v, redo, |n| dirs.iter().any(|d| d.join(n).exists()))).unwrap_or_default();
        invalidate_hwnds(&dirty);
        refresh_folder_sheets();
        save();
    }

    pub(crate) fn subset(&self, action: &UndoAction) -> Self {
        let keep = |p: &Place| {
            let matches = |path: &Path| path.file_name() == Some(p.name.as_ref());
            match action {
                UndoAction::Recycle(v) => v.iter().any(|it| matches(&it.orig)),
                UndoAction::Move(v) => v.iter().any(|(a, b)| matches(a) || matches(b)),
                UndoAction::Copy(v) => v.iter().any(|it| matches(&it.dst)),
                _ => true,
            }
        };
        let mut change = self.clone();
        change.before.0.retain(keep);
        change.after.0.retain(keep);
        change
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn undo_memberships_survives_tab_moves_and_keeps_later_files() {
        let mut v = load_text("fence\t0\t0\t400\t300\nsheet\tA\titems\ticons\t100\nitem\ta\nitem\tb\nsheet\tB\titems\ticons\t100\n");
        let mut before = capture(&v);
        before.0.retain(|p| p.name == "b");
        v[0].sheets[0].items.pop();
        v[0].sheets[1].items.push("b".into());
        let mut after = capture(&v);
        after.0.retain(|p| p.name == "b");
        let change = Change { before, after };
        v[0].sheets.swap(0, 1);
        v[0].sheets[0].items.push("later".into());
        change.update(&mut v, false, |_| true);
        assert_eq!(v[0].sheets[1].items, ["a", "b"]);
        assert_eq!(v[0].sheets[0].items, ["later"]);
        change.update(&mut v, true, |_| true);
        assert_eq!(v[0].sheets[0].items, ["b", "later"]);
    }
}
