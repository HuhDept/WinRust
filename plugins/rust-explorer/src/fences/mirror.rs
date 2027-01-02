use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{INVALID_HANDLE_VALUE, WAIT_TIMEOUT},
    Storage::FileSystem::{FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FindCloseChangeNotification, FindFirstChangeNotificationW},
    System::Threading::WaitForSingleObject,
};

/// One non-recursive notification per mapped sheet. Poll it without blocking the desktop
/// thread. Periodically reopen by path in case the directory itself was replaced.
pub(super) struct FolderWatch {
    handle: isize,
    started: Instant,
}

impl FolderWatch {
    fn open(folder: &Path) -> Option<Self> {
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
        let mask = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME;
        let handle = unsafe { FindFirstChangeNotificationW(path.as_ptr(), 0, mask) };
        (handle != INVALID_HANDLE_VALUE).then(|| Self { handle: handle as isize, started: Instant::now() })
    }

    fn quiet(&self) -> bool {
        self.started.elapsed() < Duration::from_secs(60)
            && unsafe { WaitForSingleObject(self.handle as _, 0) == WAIT_TIMEOUT }
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        unsafe { FindCloseChangeNotification(self.handle as _); }
    }
}

/// Generated title of a blank items sheet at 1-based tab position `n`, shared by "+", the New sheet menu item and
/// conversion of a folder mirror back to an ordinary storage sheet.
pub(crate) fn default_sheet_title(n: usize) -> String { format!("{} {}", tr!("rust_explorer.fence_2"), n) }

/// Default tab title for a newly mapped folder: its own final path component (e.g. `示例资料`), so the mirror is
/// recognizable without the user renaming the blank sheet first. Drive roots have no file name and keep the title.
pub(crate) fn folder_sheet_title(folder: &Path) -> Option<String> {
    folder.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty())
}

/// Reads a mirrored folder's direct children for its sheet. `std::fs::read_dir` follows the sync-root / reparse paths
/// used by OneDrive and lists cloud-placeholder names without downloading file contents. Names are sorted
/// case-insensitively so the wall does not reshuffle between enumerations. None on an unavailable folder: the caller
/// keeps its last successfully loaded names.
pub(crate) fn folder_names(folder: &Path) -> Option<Vec<String>> {
    let rd = fs::read_dir(folder).ok()?;
    let mut names = Vec::new();
    for entry in rd {
        let name = entry.ok()?.file_name().to_string_lossy().into_owned();
        if !name.eq_ignore_ascii_case("desktop.ini") { names.push(name); }
    }
    names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    Some(names)
}

/// Reconciles a live folder listing with the sheet's remembered display order: members still present keep their
/// positions (including a manual drag or menu sort), names that disappeared are dropped, and newly created files are
/// appended in the folder's case-insensitive name order.
pub(crate) fn merge_folder_order(existing: &[String], current_alpha: &[String]) -> Vec<String> {
    let mut remaining: std::collections::HashSet<&str> = current_alpha.iter().map(String::as_str).collect();
    let mut order: Vec<String> = existing.iter().filter(|n| remaining.remove(n.as_str())).cloned().collect();
    for name in current_alpha { if remaining.remove(name.as_str()) { order.push(name.clone()); } }
    order
}

/// Refreshes one folder-backed sheet's runtime item list from disk while preserving the remembered relative order.
/// True when the visible membership or order changed.
pub(crate) fn refresh_sheet_folder(sheet: &mut Sheet) -> bool {
    let Some(folder) = sheet.folder.as_deref() else { return false };
    // Arm before reading so changes during enumeration trigger another pass. An unavailable
    // folder or unsupported watch falls back to the next ordinary two-second poll.
    sheet.watch = None;
    let watch = FolderWatch::open(folder);
    let Some(current) = folder_names(folder) else { return false };
    sheet.watch = watch;
    let names = merge_folder_order(&sheet.items, &current);
    if sheet.items == names { return false; }
    sheet.items = names;
    true
}

fn poll_sheet_folder(sheet: &mut Sheet) -> bool {
    if sheet.watch.as_ref().is_some_and(FolderWatch::quiet) { return false; }
    refresh_sheet_folder(sheet)
}

/// Initial load and explicit drops need an immediate listing even before a notification arrives.
pub(crate) fn refresh_folder_sheets() { refresh_orders(true); }

pub(crate) fn poll_folder_sheets() { refresh_orders(false); }

// On the two-second look timer, unchanged name/type orders need no per-file
// metadata or sorting. Time and size can change without a new directory entry.
fn refresh_orders(force: bool) {
    let mut changed = vec![];
    if let Ok(mut fences) = FENCES.lock() {
        for f in fences.iter_mut() {
            let mut dirty = false;
            let mut active_changed = false;
            for (k, sh) in f.sheets.iter_mut().enumerate() {
                let refreshed = sh.folder.is_some() && if force { refresh_sheet_folder(sh) } else { poll_sheet_folder(sh) };
                let sorted = sh.sort.is_some_and(|(col, _)| {
                    (force || refreshed || matches!(col, 1 | 3)) && sort_sheet_items(sh, col)
                });
                if k == f.active { sh.clamp_scroll(f.w, f.h); }
                if refreshed || sorted {
                    dirty = true;
                    if k == f.active { active_changed = true; }
                }
            }
            if active_changed { f.sel.borrow_mut().clear(); }
            if dirty { changed.push(f.hwnd.get()); }
        }
    }
    invalidate_hwnds(&changed);
}

/// Drops item-sheet members whose real desktop file no longer exists (deleted, cut/moved or renamed through a Shell
/// menu opened from the fence). They were only references, so keeping a ghost icon after a successful Shell verb
/// would misrepresent the filesystem. The timer reconciles shortly after the Shell's asynchronous verb completes.
pub(crate) fn prune_missing_item_members() {
    let dirs: Vec<PathBuf> = sh::desktop_dirs();
    if dirs.is_empty() { return; }
    let mut changed = vec![];
    if let Ok(mut fences) = FENCES.lock() {
        for f in fences.iter_mut() {
            let mut dirty = false;
            let mut active_changed = false;
            for (k, sh) in f.sheets.iter_mut().enumerate() {
                if sh.folder.is_some() { continue; }
                let before = sh.items.len();
                sh.items.retain(|name| dirs.iter().any(|d| d.join(name).exists()));
                if sh.items.len() != before {
                    dirty = true;
                    if k == f.active {
                        sh.clamp_scroll(f.w, f.h);
                        active_changed = true;
                    }
                }
            }
            if active_changed { f.sel.borrow_mut().clear(); }
            if dirty { changed.push(f.hwnd.get()); }
        }
    }
    invalidate_hwnds(&changed);
}

/// Sorts a sheet's items in place with the same `listing::sort_rows` rules and real file metadata as the desktop's
/// right-click "Sort icons by …" commands: folders first, by name / time / type / size. For mirrors
/// this starts from the live folder metadata; for storage sheets from the real desktop files. True when order changed.
pub(crate) fn sort_sheet_items(sheet: &mut Sheet, col: usize) -> bool {
    if sheet.items.len() < 2 { return false; }
    let before = sheet.items.clone();
    let roots = sheet.folder.clone().map_or_else(sh::desktop_dirs, |d| vec![d]);
    let mut rows: Vec<Row> = sheet.items.iter().map(|name| {
        let path = item_path(sheet, name);
        let md = roots.iter().find_map(|d| fs::metadata(d.join(name)).ok());
        let dir = md.as_ref().is_some_and(|m| m.is_dir());
        let size = if dir { SIZE_UNKNOWN } else { md.as_ref().map_or(0, |m| m.len()) };
        let time = md.as_ref().map_or(0, |m| m.last_write_time());
        let avail = crate::availability::state_at(&path, md.as_ref().map_or(0, |m| m.file_attributes()));
        Row { avail, display_date: None, name: name.clone(), dir, size, time, created: 0, duration: None, icon: -1, thumb: -2, hdr: false, grp: -1 }
    }).collect();
    crate::listing::sort_rows(&mut rows, col, sheet.sort.is_none_or(|(_, asc)| asc), None);
    sheet.items = rows.into_iter().map(|r| r.name).collect();
    let changed = sheet.items != before;
    // A sort that produced no movement still materializes the chosen order for a mirror whose runtime list had not
    // yet been persisted; the caller saves on any successful invocation below.
    changed
}

/// The real path of an item name: a folder sheet's folder, else the first desktop folder (the user's, then the
/// public one) that holds the name — the listing merges both, so a fence may hold either kind.
pub(crate) fn item_path(sheet: &Sheet, name: &str) -> PathBuf {
    if let Some(d) = sheet.dir() { return d.join(name); }
    let dirs = sh::desktop_dirs();
    for d in &dirs { let p = d.join(name); if p.exists() { return p; } }
    dirs.first().map_or_else(|| PathBuf::from(name), |d| d.join(name))
}

/// The real path and current directory flag of an item, from one metadata probe for desktop sheets (which merges the
/// user's and public desktop folders) and one for mirrored folder sheets (whose direct children may be folders too).
/// Not cached across paints: a same-path file ↔ folder replacement must not keep a stale display label.
pub(crate) fn item_path_and_kind(sheet: &Sheet, name: &str) -> (PathBuf, bool) {
    let probe = |p: PathBuf| fs::metadata(&p).ok().map(|md| (p, md.is_dir()));
    if let Some(d) = sheet.dir() {
        let p = d.join(name);
        return probe(p.clone()).unwrap_or((p, false));
    }
    let dirs = sh::desktop_dirs();
    for d in &dirs {
        let p = d.join(name);
        if let Some(found) = probe(p) { return found; }
    }
    let p = dirs.first().map_or_else(|| PathBuf::from(name), |d| d.join(name));
    (p, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_kind_follows_a_same_path_file_folder_replacement() {
        let dir = env::temp_dir().join(format!("rx-fence-kind-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let sh = Sheet { id: next_sheet_id(), title: "test".into(), items: vec!["photos.2024".into()], folder: Some(dir.clone()), watch: None, view: View::Icons, sort: None, first_row: 0, scale: 100 };
        let item = dir.join("photos.2024");
        fs::write(&item, "x").unwrap();
        assert_eq!(item_path_and_kind(&sh, "photos.2024"), (item.clone(), false));
        fs::remove_file(&item).unwrap();
        fs::create_dir(&item).unwrap();
        assert_eq!(item_path_and_kind(&sh, "photos.2024"), (item.clone(), true));
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn type_order_is_saved_per_sheet_and_applied_to_new_items() {
    let mut v = load_text("fence\t0\t0\t400\t300\nsheet\tA\titems\ticons\t100\nsheet\tB\titems\ticons\t100\n");
    v[0].sheets[0].sort = Some((2, false));
    let mut v = load_text(&save_text(&v));
    assert_eq!(v[0].sheets[1].sort, None);
    let s = &mut v[0].sheets[0];
    assert_eq!(s.sort, Some((2, false)));
    s.items = vec!["A2.txt".into(), "b.mp3".into(), "A10.TXT".into()];
    sort_sheet_items(s, 2);
    let first = s.items.clone();
    assert_ne!(first[1], "b.mp3");
    s.sort = Some((2, true));
    sort_sheet_items(s, 2);
    assert_eq!(s.items, first.into_iter().rev().collect::<Vec<_>>());
}

#[cfg(test)]
mod watch_tests {
    use super::*;

    #[test]
    fn idle_poll_keeps_the_watch_and_name_changes_refresh_the_sheet() {
        let dir = std::env::temp_dir().join(format!("winrust-fence-watch-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("b"), "").unwrap();
        let mut sheet = Sheet::new("mirror");
        sheet.folder = Some(dir.clone());
        assert!(poll_sheet_folder(&mut sheet));
        let started = sheet.watch.as_ref().unwrap().started;
        for _ in 0..30 { assert!(!poll_sheet_folder(&mut sheet)); }
        assert_eq!(sheet.watch.as_ref().unwrap().started, started);

        let refresh = |sheet: &mut Sheet| {
            let watch = sheet.watch.as_ref().unwrap();
            assert_eq!(unsafe { WaitForSingleObject(watch.handle as _, 2000) }, 0);
            assert!(poll_sheet_folder(sheet));
        };
        fs::create_dir(dir.join("a")).unwrap();
        refresh(&mut sheet);
        assert_eq!(sheet.items, ["b", "a"]);
        fs::rename(dir.join("b"), dir.join("c")).unwrap();
        refresh(&mut sheet);
        assert_eq!(sheet.items, ["a", "c"]);
        fs::remove_dir(dir.join("a")).unwrap();
        refresh(&mut sheet);
        assert_eq!(sheet.items, ["c"]);

        sheet.watch.as_mut().unwrap().started -= Duration::from_secs(61);
        assert!(!poll_sheet_folder(&mut sheet));
        assert!(sheet.watch.as_ref().unwrap().quiet());
        drop(sheet);
        fs::remove_dir_all(dir).unwrap();
    }
}
