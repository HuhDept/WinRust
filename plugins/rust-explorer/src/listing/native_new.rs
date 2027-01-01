//! Native Shell New completes on the Shell worker, possibly after a tab change (#5130).
use crate::*;

pub(crate) struct NativeNewItem {
    tab: u32,
    nav: u32,
    dir: PathBuf,
}

impl NativeNewItem {
    pub(crate) fn origin(dir: &Path) -> Option<Self> {
        if ui::searching() || listing::loading() || !dir.is_absolute() { return None; }
        ST.with_borrow(|st| {
            let tab = st.tabs.get(st.active)?;
            if st.dir != dir || tab.dir != dir { return None; }
            Some(Self { tab: tab.id, nav: wm::NETWORK_NAV.current(), dir: dir.to_owned() })
        })
    }

    fn matches(&self, st: &State, nav: u32) -> bool {
        self.nav == nav && self.dir == st.dir
            && st.tabs.get(st.active).is_some_and(|tab| tab.id == self.tab && tab.dir == self.dir)
    }

    pub(super) fn active(&self) -> bool {
        !ui::searching() && !listing::loading() && ST.with_borrow(|st| self.matches(st, wm::NETWORK_NAV.current()))
    }

    /// Runs on the Shell worker. Keep the Shell's exact leaf name when Windows spells the parent differently.
    pub(crate) fn edit_path(&self, path: PathBuf) -> Option<PathBuf> {
        let parent = path.parent()?;
        if parent == self.dir { return Some(path); }
        if !same_directory(parent, &self.dir)? { return None; }
        Some(self.dir.join(path.file_name()?))
    }

    pub(super) fn rename(self, h: HWND, path: PathBuf) {
        if !self.active() || unsafe { GetForegroundWindow() != h } || focus_is_text_input(h) { return; }
        // Details groups can keep the exact item outside the visible rows.
        let folded = ST.with_borrow(|st| st.hidden.iter().position(|rows| item_name(&self.dir, rows, &path).is_some()));
        if let Some(group) = folded { toggle_collapse(h, group); }
        if !self.active() { return; }
        let name = ST.with_borrow(|st| item_name(&self.dir, &st.rows, &path));
        rename_new(name);
    }
}

fn same_directory(a: &Path, b: &Path) -> Option<bool> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;

    // Follow directory junctions as the listing does. Hold both handles while comparing their identities.
    let open = |path: &Path| fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(exact::exact(path)).ok();
    let id = |file: &std::fs::File| {
        if !file.metadata().ok()?.is_dir() { return None; }
        let mut info = FILE_ID_INFO::default();
        let ok = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileIdInfo, (&raw mut info).cast(), size_of::<FILE_ID_INFO>() as u32) };
        (ok != 0 && info.FileId.Identifier != [0; 16]).then_some((info.VolumeSerialNumber, info.FileId.Identifier))
    };
    let (a, b) = (open(a)?, open(b)?);
    Some(id(&a)? == id(&b)?)
}

fn item_name(dir: &Path, rows: &[Row], path: &Path) -> Option<String> {
    if path.parent()? != dir { return None; }
    let name = path.file_name()?.to_str()?;
    // rename_new uses the first case-insensitive match. Reject a different row in a case-sensitive directory.
    let row = rows.iter().find(|r| r.name.eq_ignore_ascii_case(name))?;
    (!row.hdr && exact::row_path(dir, &row.name) == path).then(|| row.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> Row { Row { dir: true, ..row(name.into(), None) } }

    #[test]
    fn exact_shell_name_wins_over_duplicates_and_concurrent_creations() {
        let dir = Path::new(r"C:\test");
        let rows = [folder("New folder"), folder("unrelated"), folder("New folder (2)")];
        assert_eq!(item_name(dir, &rows, &dir.join("New folder (2)")).as_deref(), Some("New folder (2)"));
        assert_eq!(item_name(dir, &rows, &dir.join("New folder (3)")), None);
        assert_eq!(item_name(dir, &rows, Path::new(r"C:\other\New folder")), None);
        assert_eq!(item_name(dir, &rows, &dir.join("NEW FOLDER")), None);
    }

    #[test]
    fn shell_parent_identity_allows_aliases_and_rejects_other_directories() {
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = env::temp_dir().join(format!("winrust-5130-{}-{stamp}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let root = Temp(root);
        let dir = root.0.join("MixedCase");
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("New folder (2)")).unwrap();
        let alias = root.0.join("mixedcase");
        let other = root.0.join("other");
        fs::create_dir(&other).unwrap();
        let origin = NativeNewItem { tab: 1, nav: 1, dir: dir.clone() };
        let rows = [folder("New folder"), folder("New folder (2)"), folder("unrelated")];
        let leaf = "New folder (2)";
        assert_ne!(alias, dir);
        if alias.is_dir() {
            let edit = origin.edit_path(alias.join(leaf)).unwrap();
            assert_eq!(edit, dir.join(leaf));
            assert_eq!(item_name(&dir, &rows, &edit).as_deref(), Some(leaf));
            let wrong_case = origin.edit_path(alias.join("NEW FOLDER (2)")).unwrap();
            assert_eq!(item_name(&dir, &rows, &wrong_case), None);
        } else {
            fs::create_dir(&alias).unwrap();
            assert_eq!(origin.edit_path(alias.join(leaf)), None);
        }
        assert_eq!(origin.edit_path(other.join(leaf)), None);
        assert_eq!(origin.edit_path(root.0.join("missing").join(leaf)), None);
    }

    #[test]
    fn exact_file_can_be_edited_but_missing_rows_and_headings_cannot() {
        let dir = Path::new(r"C:\test");
        let path = dir.join("item");
        assert_eq!(item_name(dir, &[], &path), None);
        let file = dir.join("New Text Document.txt");
        let rows = [Row { dir: false, ..folder("Unrelated.txt") }, Row { dir: false, ..folder("New Text Document.txt") }];
        assert_eq!(item_name(dir, &rows, &file).as_deref(), Some("New Text Document.txt"));
        assert_eq!(item_name(dir, &rows, &dir.join("NEW TEXT DOCUMENT.TXT")), None);
        assert_eq!(item_name(dir, &rows, Path::new(r"C:\elsewhere\New Text Document.txt")), None);
        assert_eq!(item_name(dir, &[Row { hdr: true, ..folder("item") }], &path), None);
    }

    #[test]
    fn switching_closing_or_reusing_the_tab_and_navigating_invalidate_the_request() {
        let dir = PathBuf::from(r"C:\test");
        ST.with_borrow_mut(|st| {
            st.dir = dir.clone();
            st.tabs = vec![Tab::new(dir.clone()), Tab::new(dir.clone())];
            st.active = 0;
            let origin = NativeNewItem { tab: st.tabs[0].id, nav: 42, dir: dir.clone() };
            assert!(origin.matches(st, 42));
            st.active = 1;
            assert!(!origin.matches(st, 42));
            st.active = 0;
            assert!(!origin.matches(st, 43)); // navigated away and back during reload
            st.dir = PathBuf::from(r"C:\other");
            assert!(!origin.matches(st, 42));
            st.dir = dir;
            st.tabs.remove(0);
            assert!(!origin.matches(st, 42)); // same index and directory
            st.tabs.clear();
            assert!(!origin.matches(st, 42));
            st.dir.clear();
        });
    }
}
