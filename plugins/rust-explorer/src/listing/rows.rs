//! rust-explorer: formatting, reading, diffing, and refreshing folder rows.

use super::{auto_sizes_marker, fill_icon_groups_at, group_by, pictures, sort_and_regroup, sort_rows, sync_group_state};
use crate::*;

/// A Shift-click moves the focus but leaves the start of the range on the last plain click.
/// Preserve both across sort, grouping, and a background reload, even if a header moves.
pub(super) struct RangeAnchor { focus: Option<String>, mark: Option<String> }

impl RangeAnchor {
    pub(super) fn capture(st: &State) -> Self {
        let name = |i| usize::try_from(i).ok().and_then(|i: usize| st.rows.get(i)).filter(|r| !r.hdr).map(|r| r.name.clone());
        Self {
            focus: name(put(st.list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize)),
            mark: name(put(st.list, LVM_GETSELECTIONMARK, 0, 0)),
        }
    }

    pub(super) fn indices(&self, rows: &[Row]) -> (Option<usize>, Option<usize>) {
        let find = |name: &String| rows.iter().position(|r| !r.hdr && &r.name == name);
        let focus = self.focus.as_ref().and_then(find);
        (focus, self.mark.as_ref().and_then(find).or(focus))
    }
}

#[test]
fn shift_anchor_stays_on_the_plain_click_even_when_focus_moves_and_a_header_has_the_same_name() {
    let row = |name: &str, hdr| Row { avail: 0, display_date: None, name: name.into(), dir: false, size: 0, time: 0, created: 0, duration: None, icon: -1, thumb: -1, hdr, grp: -1 };
    let anchor = RangeAnchor { focus: Some("last".into()), mark: Some("first".into()) };
    let rows = [row("first", true), row("last", false), row("middle", false), row("first", false)];
    assert_eq!(anchor.indices(&rows), (Some(1), Some(3)));
    assert_eq!(anchor.indices(&rows[..3]), (Some(1), Some(1)));
    assert_eq!(anchor.indices(&rows[..1]), (None, None));
}

/// The list is sorted by `col` (Size, Availability or Length) and its values keep arriving: sort again. Nothing to do in the
/// thumbnail views for the first two, which are not listed there; Length has no column and is offered in every view.
/// False = a name box is open; its row must not move, so the caller tries again later.
pub(crate) fn resort_by_column(list: HWND, col: usize) -> bool {
    let (pictures, grouped) = ST.with_borrow(|st| (st.thumbs || st.grouped_icons, st.grouped_icons));
    if pictures && col != sort_extra::DURATION_COL { return true; }
    if unsafe { SendMessageW(list, LVM_GETEDITCONTROL, 0, 0) } != 0 { return false; }
    let keep = if grouped { super::select::chosen() } else { vec![] };
    sync_group_state(); // a group folded meanwhile stays folded
    let n = resort(list, col, SORT_ASC.load(Relaxed));
    if pictures {
        if !search_live() { pictures::renumber(); } // as in `sort_column`: it would stop the search
        if grouped {
            let mut at = POINT { x: 0, y: 0 };
            let y = (put(list, LVM_GETORIGIN, 0, &mut at as *mut _ as isize) != 0).then_some(at.y);
            unsafe {
                fill_icon_groups_at(list, y); // its items are its own copies, without a selection afterwards
                super::select::set_selection(&keep, false);
            }
        } else if !viewmode::list() {
            unsafe { ui::thumb_spacing(list) }; // rows moved: fit their labels again
        }
    }
    if n > 0 { put(list, LVM_REDRAWITEMS, 0, n as isize - 1); }
    true
}

#[test]
fn lengths_that_arrive_late_sort_the_picture_views_too() {
    use windows_sys::Win32::UI::Controls::*;
    let _list_lock = wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let film = |name: &str, duration| Row { avail: 0, display_date: None, name: name.into(), dir: false, size: 1, time: 0, created: 0, duration: Some(duration), icon: -1, thumb: -2, hdr: false, grp: 0 };
    let order = || ST.with_borrow(|st| st.rows.iter().map(|r| r.name.rsplit('\\').next().unwrap().to_string()).collect::<Vec<_>>());
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
        for grouped in [false, true] {
            let style = WS_POPUP | LVS_ICON | if grouped { LVS_SHAREIMAGELISTS } else { LVS_OWNERDATA };
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), style, 0, 0, 800, 500, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null());
            assert!(!list.is_null());
            ST.with_borrow_mut(|st| {
                (st.list, st.thumbs, st.grouped_icons, st.dir) = (list, true, grouped, if grouped { HOME } else { r"C:\LengthSortTest" }.into()); // Home has headings in a test too
                if grouped { st.glist = list; } else { st.main_list = list; }
                st.rows = vec![film(r"C:\Films\a.mp4", 9), film(r"C:\Films\b.mp4", 1), film(r"C:\Films\c.mp4", 5)];
                st.groups = if grouped { home::group_titles() } else { vec![] };
            });
            if grouped { fill_icon_groups_at(list, None); } else { put(list, LVM_SETITEMCOUNT, 3, 0); }
            let mut chosen: LVITEMW = std::mem::zeroed();
            (chosen.state, chosen.stateMask) = (LVIS_SELECTED, LVIS_SELECTED);
            put(list, LVM_SETITEMSTATE, 0, &chosen as *const _ as isize);

            assert!(resort_by_column(list, 3) && resort_by_column(list, 4));
            assert_eq!(order(), ["a.mp4", "b.mp4", "c.mp4"], "size and availability are not listed there");
            assert!(resort_by_column(list, sort_extra::DURATION_COL));
            assert_eq!(order(), ["b.mp4", "c.mp4", "a.mp4"], "grouped: {grouped}");
            let selected = [0, 1, 2].map(|i| put(list, LVM_GETITEMSTATE, i, LVIS_SELECTED as isize) != 0);
            assert_eq!(selected, [false, false, true], "a.mp4 stays chosen, grouped: {grouped}");
            if grouped {
                let mut text = [0u16; 32];
                let mut item: LVITEMW = std::mem::zeroed();
                (item.pszText, item.cchTextMax) = (text.as_mut_ptr(), 32);
                put(list, LVM_GETITEMTEXTW, 0, &mut item as *mut _ as isize);
                assert!(wstr(text.as_ptr()).rsplit('\\').next().unwrap().starts_with('b'), "the list's own items moved as well");
            }
            ST.with_borrow_mut(|st| {
                (st.list, st.main_list, st.glist, st.thumbs, st.grouped_icons) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), false, false);
                st.rows.clear();
                st.groups.clear();
            });
            DestroyWindow(list);
        }
    }
}

/// Sorts the rows with the selection and the focus kept on the same items (by name), so the chosen rows stay chosen when
/// they move. The rows of folded groups take part too (they are in `hidden`). Returns the number of rows.
fn resort(list: HWND, col: usize, asc: bool) -> usize {
    let (sel, range) = ST.with_borrow(|st| {
        let mut sel = std::collections::HashSet::new();
        let mut i = -1isize;
        loop {
            i = put(st.list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
            let Some(r) = usize::try_from(i).ok().and_then(|i| st.rows.get(i)) else { break };
            if !r.hdr { sel.insert(r.name.clone()); }
        }
        (sel, RangeAnchor::capture(st))
    });
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.stateMask = LVIS_SELECTED | LVIS_FOCUSED; // the old indices hold other rows now
    put(list, LVM_SETITEMSTATE, usize::MAX, &item as *const _ as isize);
    let n = ST.with_borrow_mut(|st| sort_and_regroup(st, col, asc));
    let (focus_idx, mark_idx) = ST.with_borrow(|st| range.indices(&st.rows));
    let mut first = None;
    ST.with_borrow(|st| {
        for (i, r) in st.rows.iter().enumerate() {
            let is_focus = Some(i) == focus_idx;
            let state = (if !r.hdr && sel.contains(&r.name) { LVIS_SELECTED } else { 0 })
                | (if is_focus { LVIS_FOCUSED } else { 0 });
            if state == 0 { continue; }
            first.get_or_insert(i);
            item.stateMask = state;
            item.state = state;
            put(list, LVM_SETITEMSTATE, i, &item as *const _ as isize);
        }
    });
    put(list, LVM_SETSELECTIONMARK, 0, mark_idx.or(first).map_or(-1, |i| i as isize));
    n
}

/// Sorts what the list shows by a column, as a click on its header asks; search results stay too.
pub(crate) fn sort_column(h: HWND, list: HWND, c: usize, asc: bool) {
    SORT_COL.store(c, Relaxed);
    SORT_ASC.store(asc, Relaxed);
    if !desk() && !ui::searching() { folders::remember_sort(h, &cur_dir()); }
    let n = resort(list, c, asc);
    // Sort-arrow width is reserved up front in measure_columns, so clicking a column header never jumps column widths.
    unsafe { InvalidateRect(put(list, LVM_GETHEADER, 0, 0) as HWND, ptr::null(), 0) }; // the header repaints only the clicked column by itself
    // a new era would also stop a search still streaming in
    if !search_live() { pictures::renumber(); }
    if ST.with_borrow(|st| st.thumbs) && !viewmode::list() { unsafe { ui::thumb_spacing(list) }; } // rows moved: fit their labels again
    put(list, LVM_REDRAWITEMS, 0, n as isize - 1);
    if c == 3 && !desk() { calc_dir_folder_sizes(h, true, None); }
    if c == sort_extra::DURATION_COL && !desk() { sort_extra::ensure_durations(h); }
    if !desk() { unsafe { ui::status_dirty(h) }; } // it names the sort order
}

/// Explorer shows file sizes in KB; the bigger ones read better in MB / GB / TB.
pub(crate) fn size_text(b: u64) -> String {
    match b {
        0..0x10_0000 => format!("{} KB", b.div_ceil(1024)),
        0x10_0000..0x4000_0000 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        0x4000_0000..0x100_0000_0000 => format!("{:.2} GB", b as f64 / (1u64 << 30) as f64),
        _ => format!("{:.2} TB", b as f64 / (1u64 << 40) as f64),
    }
}

pub(crate) fn date_text(ft: u64) -> String {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    if ft == 0 { return String::new(); }
    unsafe {
        let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(ptr::null(), &u, &mut l) == 0 { return String::new(); }
        date_format::current().display(&l)
    }
}

/// Rows of `dir`, folders first. Desktop mode merges the public desktop (absolute names) and follows the same hidden-file settings.
/// None = `dir` itself is unreadable. The rows carry their group; headings are added by the caller.
pub(crate) fn rows_of(dir: &PathBuf) -> Option<Vec<Row>> { rows_sorted(dir, (SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed))) }

/// The same in the order `(col, asc)`; for a plain folder also away from the UI thread.
pub(super) fn rows_sorted(dir: &PathBuf, order: (usize, bool)) -> Option<Vec<Row>> {
    rows_sorted_res(dir, order).ok()
}

/// Like `rows_sorted`, keeping the OS error code when reading the target folder itself fails.
pub(super) fn rows_sorted_res(dir: &PathBuf, order: (usize, bool)) -> Result<Vec<Row>, Option<i32>> {
    read_sorted(dir, order, false)
}

/// Refresh a real directory only. A failed network enumeration may stop partway through the listing.
pub(super) fn rows_sorted_complete(dir: &PathBuf, order: (usize, bool)) -> Option<Vec<Row>> {
    read_sorted(dir, order, true).ok()
}

/// Converts portable (MTP) folder entries into sorted list rows.
pub(super) fn rows_from_portable(items: Vec<(String, bool, Option<u64>)>, (col, asc): (usize, bool)) -> Vec<Row> {
    let mut rows: Vec<Row> = items.into_iter().map(|(name, folder, size)| Row {
        avail: 0, display_date: None, name, dir: folder, size: size.unwrap_or(SIZE_UNKNOWN),
        time: 0, created: 0, duration: None, icon: -1, thumb: -2, hdr: false, grp: -1,
    }).collect();
    sort_rows(&mut rows, col, asc, None);
    rows
}

fn read_sorted(dir: &PathBuf, (col, asc): (usize, bool), complete: bool) -> Result<Vec<Row>, Option<i32>> {
    if this_pc(dir) { return Ok(ui::drive_rows()); }
    if is_home(dir) { return Ok(home::rows()); }
    if is_network(dir) {
        let mut rows: Vec<Row> = computers().ok_or(None)?.into_iter().map(|name| Row { avail: 0, display_date: None, name, dir: true, size: SIZE_UNKNOWN, time: 0, created: 0, duration: None, icon: -1, thumb: -2, hdr: false, grp: -1 }).collect();
        sort_rows(&mut rows, col, asc, None);
        return Ok(rows);
    }
    if let Some(server) = unc_server(dir) { // bare \\server: its shares, like Explorer's network computer
        let mut rows: Vec<Row> = shares_of_cached(&server).ok_or(None)?.into_iter().map(|name| Row { avail: 0, display_date: None, name, dir: true, size: SIZE_UNKNOWN, time: 0, created: 0, duration: None, icon: -1, thumb: -2, hdr: false, grp: -1 }).collect();
        sort_rows(&mut rows, col, asc, None);
        return Ok(rows);
    }
    let by = group_by(dir);
    if sh::is_portable(dir) {
        return Ok(rows_from_portable(sh::portable_rows(dir).ok_or(None)?, (col, asc)));
    }
    if !desk() && !complete
        && let Some((arc, inner)) = zipx::split_zip(dir) { // inside a .zip: its entries are the rows
            let mut rows: Vec<Row> = zipx::list_dir(&arc, &inner).map_err(|_| None)?.into_iter().map(|i| Row { avail: 0, display_date: None, name: i.name, dir: i.dir, size: if i.dir { SIZE_UNKNOWN } else { i.size }, time: i.time, created: 0, duration: None, icon: -1, thumb: -2, hdr: false, grp: -1 }).collect();
            sort_rows(&mut rows, col, asc, by);
            return Ok(rows);
        }
    let mut dirs = vec![dir.clone()];
    if desk() { dirs.extend(sh::desktop_dirs().into_iter().skip(1)); }
    // The desktop's system rows (user folder, This PC, Network, Recycle Bin, Control Panel) are pinned on top in a
    // fixed order, separate from the desktop's own rows; desk_sys gathers them from Windows' desktop-icon settings.
    let mut rows = vec![];
    availability::with_exposed_placeholders(|| -> Result<(), Option<i32>> {
        for (n, d) in dirs.iter().enumerate() {
            let rd = match exact::read_dir(d) {
                Ok(rd) => rd,
                Err(e) if n == 0 => return Err(e.raw_os_error()),
                Err(_) => continue,
            };
            for entry in rd {
                let e = match entry {
                    Ok(e) => e,
                    Err(e) if complete => return Err(e.raw_os_error()),
                    Err(_) => continue,
                };
                let m = e.metadata().ok();
                // a link's own marks count, not its target's: "Documents and Settings" is hidden, Users is not
                let shown = SHOW_HIDDEN.load(Relaxed);
                if m.as_ref().is_some_and(|m| concealed(m.file_attributes(), shown, SHOW_SYSTEM.load(Relaxed))) { continue; }
                let path = e.path();
                let (m, avail) = availability::resolve_entry(&path, m);
                let name = if n == 0 { exact::show_name(&e.file_name()) } else { exact::show_name(path.as_os_str()) };
                rows.push(row_with_avail(name, m.as_ref(), avail));
            }
        }
        Ok(())
    })?;
    if desk() { let fenced = fences::fenced_names(); rows.retain(|r| !fenced.contains(&r.name) && !Path::new(&r.name).file_name().is_some_and(|n| fenced.contains(&*n.to_string_lossy()))); } // a fence hides the names it holds (public-desktop rows carry their full path)
    if !desk() { folder_dates::apply(dir, &mut rows); }
    if !desk() { fill_known_sizes(dir, &mut rows); } // sizes found earlier this session: a tab opened again shows them at once
    if !desk() && col == sort_extra::DURATION_COL { sort_extra::fill_cached(dir, &mut rows); }
    sort_rows(&mut rows, col, asc, by);
    if desk() { rows.splice(0..0, special_desktop_rows()); } // the pinned system rows (desk_sys.rs), whatever the sort
    Ok(rows)
}

/// Loads `dir` into the file list and the active tab. Unreadable dir (access denied, gone) leaves the view unchanged.
/// Never call with ST borrowed: the list sends GETDISPINFO back into the window proc.
pub(crate) fn changed_at(dir: &Path) -> Option<std::time::SystemTime> {
    if unc_server(dir).is_some() { return None; } // bare \\server: not a file-system folder, do not wait on the network
    exact::metadata(dir).and_then(|m| m.modified()).ok()
}

fn row_eq(a: &Row, b: &Row) -> bool {
    a.name == b.name && a.dir == b.dir && a.size == b.size && a.time == b.time && a.created == b.created && a.duration == b.duration && a.avail == b.avail && a.display_date == b.display_date && a.grp == b.grp
}

#[cfg(test)]
pub(super) fn rows_differ(shown: &[&Row], fresh: &[Row]) -> bool {
    shown.len() != fresh.len() || shown.iter().zip(fresh).any(|(a, b)| !row_eq(a, b))
}

pub(super) fn rows_changed_from(dir: &PathBuf, fresh: &[Row]) -> bool {
    ST.with_borrow(|st| {
        if st.dir != *dir { return true; }
        let mut i = 0;
        for r in &st.rows {
            if r.hdr {
                if let Some(bucket) = usize::try_from(r.grp).ok().and_then(|g| st.hidden.get(g)) {
                    for h in bucket {
                        if fresh.get(i).is_none_or(|b| !row_eq(h, b)) { return true; }
                        i += 1;
                    }
                }
            } else {
                if fresh.get(i).is_none_or(|b| !row_eq(r, b)) { return true; }
                i += 1;
            }
        }
        i != fresh.len()
    })
}

/// Row `(name, time)` entries of the folders in `rows` whose full paths appear in `paths`.
pub(crate) fn folder_names_for(dir: &Path, rows: &[Row], paths: &[PathBuf]) -> Vec<(String, u64)> {
    if paths.is_empty() { return Vec::new(); }
    let wanted: std::collections::HashSet<_> = paths.iter().map(PathBuf::as_path).collect();
    rows.iter()
        .filter(|r| r.dir && !r.hdr && wanted.contains(crate::exact::row_path(dir, &r.name).as_path()))
        .map(|r| (r.name.clone(), r.time))
        .collect()
}

/// Starts folder-size walks for the current listing (`unknown_only`: skip folders with a known size).
pub(crate) fn calc_dir_folder_sizes(h: HWND, unknown_only: bool, max_dirs: Option<usize>) {
    let (dir, items) = ST.with_borrow(|st| {
        let items: Vec<(String, u64)> = st.rows.iter().chain(st.hidden.iter().flatten())
            .filter(|r| r.dir && !r.hdr && (!unknown_only || r.size == SIZE_UNKNOWN))
            .map(|r| (r.name.clone(), r.time))
            .collect();
        (st.dir.clone(), items)
    });
    if !items.is_empty() { folder_sizes(h, dir, items, max_dirs); }
}

pub(crate) fn maybe_auto_calc_folder_sizes(h: HWND, dir: &Path) {
    let thumbs = ST.with_borrow(|st| st.thumbs);
    let minimized = unsafe { IsIconic(h) != 0 };
    let journal = smart::enabled();
    let root = is_drive_root(dir);
    let indexed = root && !journal && everything_sizes_enabled()
        && super::poll::network_path(dir, ui::known_local_drive) == Some(false);
    let by_size = SORT_COL.load(Relaxed) == 3;
    if should_auto_calc_folder_sizes(
        journal || by_size || auto_sizes_marker().exists(),
        thumbs,
        minimized,
        ui::searching(),
        can_calc_folder_sizes(dir),
        root,
        indexed,
    ) {
        // The journal validates on demand. Never arm a recursive watcher on a drive root.
        if journal || root || by_size { calc_dir_folder_sizes(h, true, Some(AUTO_SIZE_MAX_DIRS)); }
        else { super::size_watch::start(h, dir); }
    }
}

/// True when the desktop listing differs from what is on screen. Folder notifications that change no visible item (for
/// example synced temporary files under Parallels Desktop) must not redraw the desktop in a loop (#1064).
pub(crate) fn desk_rows_changed() -> bool {
    let dir = cur_dir();
    let Some(fresh) = rows_of(&dir) else { return true };
    rows_changed_from(&dir, &fresh)
}

#[test]
fn a_link_to_a_folder_is_a_folder_also_when_its_target_is_gone() {
    use std::os::windows::process::CommandExt;
    let d = env::temp_dir().join(format!("rx-linkrows-{}", std::process::id()));
    let (shown, real, gone) = (d.join("shown"), d.join("real"), d.join("gone"));
    for dir in [&shown, &real, &gone] { fs::create_dir_all(dir).unwrap(); }
    fs::write(shown.join("a file"), "x").unwrap();
    for (name, to) in [("link", &real), ("broken", &gone)] {
        let ok = std::process::Command::new("cmd").creation_flags(0x0800_0000).args(["/c", "mklink", "/J"]).arg(shown.join(name)).arg(to).output().unwrap().status.success();
        assert!(ok, "mklink /J");
    }
    fs::remove_dir(&gone).unwrap();
    let rows = rows_sorted_res(&shown, (0, true)).map(|rows| rows.into_iter().map(|r| (r.name, r.dir, r.size)).collect::<Vec<_>>());
    let inside = ["link", "broken"].map(|name| rows_sorted_res(&shown.join(name), (0, true)).is_ok());
    for name in ["link", "broken"] { fs::remove_dir(shown.join(name)).unwrap(); } // the links first: never through them
    fs::remove_dir_all(&d).unwrap();
    assert_eq!(rows, Ok(vec![("broken".into(), true, SIZE_UNKNOWN), ("link".into(), true, SIZE_UNKNOWN), ("a file".into(), false, 1)]));
    assert_eq!(inside, [true, false], "opening the broken one fails, and that is told");
}
