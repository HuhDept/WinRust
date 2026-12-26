//! Reads the folders of the tree, always on a worker: a disk that spins up or a share that is away must not stop the window.
use super::model::{Kid, Stamp};
use crate::*;
use std::time::{Duration, Instant};

/// What a worker found in `path`; `kids` None: it cannot be read. `asked`: the user opened it, it was no look for changes.
pub(crate) struct Answer { pub(crate) path: PathBuf, pub(crate) stamp: Stamp, pub(crate) kids: Option<Vec<Kid>>, pub(crate) asked: bool }

/// `Open`: a folder of the tree was clicked; `Row`: another row of the pane, `tab` with the middle button.
pub(crate) enum TreeMsg { Read(Answer), Open(PathBuf), Row { path: PathBuf, tab: bool } }

/// Only so many folders of one folder are looked into for folders of their own; the rest keep their arrow.
const PROBES: usize = 512;
/// Looking into them may hold up the rows for so long; after that they show with arrows that may go again.
const PATIENCE: Duration = Duration::from_millis(40);

fn stamp_of(dir: &Path) -> Stamp {
    Stamp { time: changed_at(dir), hidden: SHOW_HIDDEN.load(Relaxed), system: SHOW_SYSTEM.load(Relaxed) }
}

/// Folders and links to folders, by their own marks: nothing is opened for them.
fn shown_folder(e: &fs::DirEntry, stamp: Stamp) -> bool {
    e.metadata().is_ok_and(|m| m.file_attributes() & 0x10 != 0 && !concealed(m.file_attributes(), stamp.hidden, stamp.system)) // FILE_ATTRIBUTE_DIRECTORY
}

fn is_link(e: &fs::DirEntry) -> bool { e.metadata().is_ok_and(|m| m.file_attributes() & 0x400 != 0) } // FILE_ATTRIBUTE_REPARSE_POINT: junctions, OneDrive

/// `dir` is a link or in the cloud, or a link above it leads to another computer: its folders are not looked into.
fn elsewhere(dir: &Path) -> bool {
    exact::symlink_metadata(dir).is_ok_and(|m| m.file_attributes() & 0x400 != 0) // as in `is_link`
        || exact::canonicalize(dir).is_ok_and(|p| p.as_os_str().as_encoded_bytes().starts_with(br"\\?\UNC\"))
}

/// The folders in `dir` in the order of the list, and which of them are links.
fn folders_in(dir: &Path, stamp: Stamp) -> std::io::Result<Vec<(String, bool)>> {
    let mut v: Vec<_> = exact::read_dir(dir)?.flatten().filter(|e| shown_folder(e, stamp)).map(|e| (exact::show_name(&e.file_name()), is_link(&e))).collect();
    v.sort_by_cached_key(|(name, _)| listing::name_key(name));
    Ok(v)
}

/// Whether `dir` surely holds no folder that would be shown; stops at the first one.
fn no_folders(dir: &Path, stamp: Stamp) -> bool {
    exact::read_dir(dir).is_ok_and(|mut rd| !rd.any(|e| e.is_ok_and(|e| shown_folder(&e, stamp))))
}

fn read(path: PathBuf, probe: bool, asked: bool, send: &dyn Fn(Answer)) {
    let (start, stamp) = (Instant::now(), stamp_of(&path)); // the time before the rows: a change in between is not missed
    let answer = |kids| Answer { path: path.clone(), stamp, kids, asked };
    let Ok(found) = folders_in(&path, stamp) else { return send(answer(None)) };
    let mut kids: Vec<Kid> = found.iter().map(|(name, _)| Kid { name: name.clone(), leaf: false }).collect();
    let mut early = false;
    if probe && !elsewhere(&path) {
        for i in (0..found.len()).filter(|&i| !found[i].1).take(PROBES) { // a link leads elsewhere, maybe to the cloud
            if asked && !early && start.elapsed() > PATIENCE {
                early = true;
                send(answer(Some(kids.clone())));
            }
            kids[i].leaf = no_folders(&exact::row_path(&path, &kids[i].name), stamp);
        }
    }
    if !early || kids.iter().any(|k| k.leaf) { send(answer(Some(kids))); }
}

fn sender(h: HWND) -> impl Fn(Answer) + Send + 'static {
    let hw = h as isize; // HWND is not Send
    move |a| _ = wm::TREE.post(hw, TreeMsg::Read(a))
}

/// Reads `path` for the window `h`. `probe`: its folders are looked into too (a look costs a round trip on a network).
pub(super) fn ask(h: HWND, path: PathBuf, probe: bool) {
    let send = sender(h);
    let _ = std::thread::Builder::new().name("tree".into()).spawn(move || read(path, probe, true, &send));
}

/// Looks at open folders again and reads those that changed. One look at a time; without open folders there is none.
pub(super) fn look(h: HWND, open: Vec<(PathBuf, Stamp)>) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if open.is_empty() || BUSY.swap(true, Relaxed) { return; }
    let send = sender(h);
    let started = std::thread::Builder::new().name("tree-look".into()).spawn(move || {
        for (path, seen) in open {
            let now = stamp_of(&path);
            if now.time.is_none() || now != seen { read(path, true, false, &send); }
        }
        BUSY.store(false, Relaxed);
    });
    if started.is_err() { BUSY.store(false, Relaxed); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_folders_behind_a_link_are_not_looked_into() {
        let root = env::temp_dir().join(format!("winrust-tree-link-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(r"real\empty")).unwrap();
        let link = root.join("link");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(root.join("real")).output();
        if made.is_ok_and(|o| o.status.success()) && fs::symlink_metadata(&link).is_ok() {
            for (dir, leaf) in [(root.join("real"), true), (link.clone(), false)] {
                let got = RefCell::new(vec![]);
                read(dir, true, false, &|a| got.borrow_mut().push(a));
                assert_eq!(got.into_inner()[0].kids, Some(vec![Kid { name: "empty".into(), leaf }]));
            }
            let _ = fs::remove_dir(&link);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn only_folders_are_read_in_the_order_of_the_list() {
        let root = env::temp_dir().join(format!("winrust-tree-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["b10", "b2", r"a\inside", "empty"] { fs::create_dir_all(root.join(d)).unwrap(); }
        fs::write(root.join("file.txt"), "x").unwrap();
        fs::write(root.join(r"b2\file.txt"), "x").unwrap();
        let got = RefCell::new(vec![]);
        read(root.clone(), true, false, &|a| got.borrow_mut().push(a));
        read(root.join("gone"), true, false, &|a| got.borrow_mut().push(a));
        let got = got.into_inner();
        let names: Vec<_> = got[0].kids.as_ref().unwrap().iter().map(|k| (k.name.as_str(), k.leaf)).collect();
        assert_eq!(names, [("a", false), ("b2", true), ("b10", true), ("empty", true)]);
        assert!(got[0].stamp.time.is_some());
        assert!(got[1].kids.is_none());
        let _ = fs::remove_dir_all(&root);
    }
}
