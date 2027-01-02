//! rust-explorer: date buckets, type groups, headings and folding of the grouped rows.

use super::{Group, group_by, sort_rows, type_text};
use crate::*;

#[derive(Clone, Copy)]
pub(crate) struct BucketCtx { pub(crate) today: i64, pub(crate) off: i64, pub(crate) week_start: i64, pub(crate) last_week_start: i64, pub(crate) month_start: i64, pub(crate) prev_month_start: i64, pub(crate) year_start: i64 }

thread_local! {
    // (today's local day number, local - UTC in ticks, and the local day numbers the headings start at)
    pub(crate) static BCTX: std::cell::Cell<BucketCtx> = const { std::cell::Cell::new(BucketCtx { today: 0, off: 0, week_start: 0, last_week_start: 0, month_start: 0, prev_month_start: 0, year_start: 0 }) };
}

/// The date headings of "Group by date", in bucket order: shown above the rows of each group.
fn bucket_name(i: usize) -> &'static str {
    [
        tr!("rust_explorer.today"),
        tr!("rust_explorer.yesterday"),
        tr!("rust_explorer.earlier_this_week"),
        tr!("rust_explorer.last_week"),
        tr!("rust_explorer.earlier_this_month"),
        tr!("rust_explorer.last_month"),
        tr!("rust_explorer.earlier_this_year"),
        tr!("rust_explorer.a_long_time_ago"),
    ][i]
}

/// Takes "now" and the time zone offset once, so bucket() is plain arithmetic while a folder is sorted and painted.
pub(crate) fn bucket_refresh() {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, Storage::FileSystem::FileTimeToLocalFileTime, System::Time::FileTimeToSystemTime};
    let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100) as i64) + 116_444_736_000_000_000;
    let (utc, mut local) = (FILETIME { dwLowDateTime: now as u32, dwHighDateTime: (now >> 32) as u32 }, FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 });
    let local_ticks = if unsafe { FileTimeToLocalFileTime(&utc, &mut local) } != 0 { (local.dwHighDateTime as i64) << 32 | local.dwLowDateTime as i64 } else { now };
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { FileTimeToSystemTime(&local, &mut st) };
    if st.wYear == 0 { unsafe { FileTimeToSystemTime(&utc, &mut st) }; }
    let (y, m, d) = (st.wYear as i64, st.wMonth as i64, st.wDay as i64);
    let today = local_ticks / DAY;
    // day 0 (1601-01-01) was a Monday; the locale decides which day starts the week
    let weekday = today.rem_euclid(7);
    let week_start = today - (weekday - first_day_of_week()).rem_euclid(7);
    let month_start = today - (d - 1).max(0);
    let (py, pm) = if m <= 1 { (y - 1, 12) } else { (y, m - 1) };
    BCTX.set(BucketCtx {
        today,
        off: local_ticks - now,
        week_start,
        last_week_start: week_start - 7,
        month_start,
        prev_month_start: ymd_day(py, pm, 1),
        year_start: ymd_day(y, 1, 1),
    });
}

/// Days from 1970-01-01 to y-m-d (Howard Hinnant's days_from_civil).
fn civil_days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The same in FILETIME day numbers (since 1601-01-01).
fn ymd_day(y: i64, m: i64, d: i64) -> i64 { civil_days(y, m, d) + 134_774 }

/// First day of the week in the user's locale: 0 = Monday ... 6 = Sunday.
fn first_day_of_week() -> i64 {
    let mut buf = [0u16; 16];
    let n = unsafe { windows_sys::Win32::Globalization::GetLocaleInfoW(0x0400, 0x0000_100C, buf.as_mut_ptr(), buf.len() as i32) };
    if n > 0 { (buf[0] as i64 - '0' as i64).clamp(0, 6) } else { 0 }
}

/// Which heading a local day number falls under: Today, Yesterday, Earlier this week, Last week, Earlier this month,
/// Last month, Earlier this year, A long time ago.
pub(crate) fn bucket_of_day(day: i64, c: &BucketCtx) -> i32 {
    if day >= c.today { 0 }
    else if day >= c.today - 1 { 1 }
    else if day >= c.week_start { 2 }
    else if day >= c.last_week_start { 3 }
    else if day >= c.month_start { 4 }
    else if day >= c.prev_month_start { 5 }
    else if day >= c.year_start { 6 }
    else { 7 }
}

/// Index into BUCKETS of a FILETIME (UTC ticks).
pub(crate) fn bucket(time: u64) -> i32 {
    let c = BCTX.get();
    bucket_of_day((time as i64 + c.off) / DAY, &c)
}

/// Numbers the rows' groups by type; rows of one type must follow each other.
pub(crate) fn number_types(rows: &mut [Row]) {
    let (mut n, mut last) = (-1, String::new());
    for r in rows {
        let t = type_text(&r.name, r.dir);
        if n < 0 || t != last { n += 1; last = t; }
        r.grp = n;
    }
}

/// The headings of `rows` (sorted by `by`), by group number: the date buckets, or the texts of the Type column.
pub(crate) fn group_titles(rows: &[Row], by: Option<Group>) -> Vec<String> {
    match by {
        None => vec![],
        Some(Group::Date) => (0..8).map(|b| bucket_name(b).to_string()).collect(),
        Some(Group::Type) => {
            let mut titles = Vec::new();
            for r in rows { if r.grp.max(0) as usize >= titles.len() { titles.push(type_text(&r.name, r.dir)); } }
            titles
        }
    }
}

/// Puts the heading rows (`titles`) before the first row of each group and moves the rows of folded groups into `hidden`.
/// The rows must already be sorted by group (`sort_rows(.., by)`). Without titles nothing changes.
pub(crate) fn insert_headers(rows: &mut Vec<Row>, titles: &[String], collapsed: &std::collections::BTreeSet<String>) -> Vec<Vec<Row>> {
    let mut hidden: Vec<Vec<Row>> = titles.iter().map(|_| Vec::new()).collect();
    if titles.is_empty() { return hidden; }
    bucket_refresh();
    let mut out = Vec::with_capacity(rows.len() + titles.len());
    let mut last = None;
    for mut r in rows.drain(..) {
        let b = (if r.grp >= 0 { r.grp } else { bucket(r.shown_time()) } as usize).min(titles.len() - 1);
        r.grp = b as i32;
        if last != Some(b) {
            last = Some(b);
            out.push(Row { avail: 0, display_date: None, name: format!("?{}", titles[b]), dir: false, size: 0, time: 0, created: 0, duration: None, icon: -1, thumb: -1, hdr: true, grp: b as i32 });
        }
        if collapsed.contains(&titles[b]) { hidden[b].push(r); } else { out.push(r); }
    }
    *rows = out;
    hidden
}

/// Moves the rows of group `b` (not its heading) out of `rows` in one pass; both keep their order.
/// One `Vec::remove` per row shifted the rest of the list each time: quadratic when a big group is folded.
fn take_group(rows: &mut Vec<Row>, b: usize) -> Vec<Row> {
    rows.extract_if(.., |r| !r.hdr && r.grp as usize == b).collect()
}

#[test]
fn take_group_moves_only_the_group_rows_and_keeps_both_orders() {
    let row = |name: &str, hdr, grp| Row { avail: 0, display_date: None, name: name.into(), dir: false, size: 0, time: 0, created: 0, duration: None, icon: -1, thumb: -2, hdr, grp };
    let mut rows = vec![row("Today", true, 0), row("a", false, 0), row("Old", true, 7), row("b", false, 7), row("c", false, 0), row("d", false, 7), row("e", false, -1)];
    let moved = take_group(&mut rows, 7);
    let names = |v: &[Row]| v.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&moved), ["b", "d"]);
    assert_eq!(names(&rows), ["Today", "a", "Old", "c", "e"]);
    assert!(take_group(&mut rows, 3).is_empty());
    assert_eq!(rows.len(), 5);
}

/// Folds or unfolds the group of heading row `b` (details view): the rows move between the list and `hidden`.
pub(crate) fn toggle_collapse(h: HWND, b: usize) {
    if ST.with_borrow(|st| b >= st.groups.len() || b >= st.hidden.len()) { return; }
    let (list, n) = ST.with_borrow_mut(|st| {
        if st.collapsed.insert(st.groups[b].clone()) {
            st.hidden[b] = take_group(&mut st.rows, b);
        } else {
            st.collapsed.remove(&st.groups[b]);
            if let Some(pos) = st.rows.iter().position(|r| r.hdr && r.grp as usize == b) {
                let hidden = std::mem::take(&mut st.hidden[b]);
                st.rows.splice(pos + 1..pos + 1, hidden);
            }
        }
        (st.list, st.rows.len())
    });
    unsafe {
        let mut none: LVITEMW = std::mem::zeroed();
        none.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, usize::MAX, &none as *const _ as isize);
        put(list, LVM_SETITEMCOUNT, n, 2); // LVSICF_NOSCROLL
        InvalidateRect(list, ptr::null(), 0);
        ui::status_dirty(h);
        details::refresh();
    }
}

/// Folds or unfolds a group in the grouped icon list: the list view's own group is collapsed or expanded, and
/// `State.collapsed` follows so the other view and a reload agree with it.
pub(crate) fn toggle_icon_group(list: HWND, b: usize) {
    if ST.with_borrow(|st| b >= st.groups.len()) { return; }
    let folded = ST.with_borrow_mut(|st| {
        let fold = st.collapsed.insert(st.groups[b].clone());
        if !fold { st.collapsed.remove(&st.groups[b]); }
        fold
    });
    unsafe {
        let _g = ui::layout_guard(list);
        let mut g: LVGROUP = std::mem::zeroed();
        g.cbSize = size_of::<LVGROUP>() as u32;
        g.mask = LVGF_STATE;
        g.iGroupId = b as i32 + 1;
        g.stateMask = LVGS_COLLAPSED;
        g.state = LVGS_COLLAPSIBLE | if folded { LVGS_COLLAPSED } else { 0 };
        put(list, LVM_SETGROUPINFO, b + 1, &g as *const _ as isize);
        let mut none: LVITEMW = std::mem::zeroed();
        none.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, usize::MAX, &none as *const _ as isize); // a heading click is not a file selection
        ui::invalidate_heading_cache();
        InvalidateRect(list, ptr::null(), 0);
        details::refresh();
    }
}

/// Selects all items belonging to group `b` in Details view (unfolding the group first if collapsed, like Windows
/// Explorer). With `additive` (Ctrl held), adds the group to the existing selection, or toggles the group off when
/// every item in it is already selected.
pub(crate) fn select_details_group(h: HWND, b: usize, additive: bool) {
    if ST.with_borrow(|st| b >= st.groups.len() || b >= st.hidden.len()) { return; }
    let (list, unfolded_count, indices) = ST.with_borrow_mut(|st| {
        let mut unfolded = None;
        if st.collapsed.remove(&st.groups[b]) {
            if let Some(pos) = st.rows.iter().position(|r| r.hdr && r.grp as usize == b) {
                let hidden = std::mem::take(&mut st.hidden[b]);
                st.rows.splice(pos + 1..pos + 1, hidden);
            }
            unfolded = Some(st.rows.len());
        }
        let indices: Vec<usize> = st.rows.iter().enumerate()
            .filter(|(_, r)| !r.hdr && r.grp == b as i32)
            .map(|(i, _)| i)
            .collect();
        (st.list, unfolded, indices)
    });
    if list.is_null() { return; }
    unsafe {
        SetFocus(list);
        if let Some(n) = unfolded_count {
            put(list, LVM_SETITEMCOUNT, n, 2); // LVSICF_NOSCROLL
        }
        apply_group_selection(list, &indices, additive);
        InvalidateRect(list, ptr::null(), 0);
        ui::status_dirty(h);
        details::refresh();
    }
}

/// Selects all items belonging to group `b` in Grouped Icon view (expanding it first if collapsed).
pub(crate) fn select_icon_group(h: HWND, list: HWND, b: usize, additive: bool) {
    if ST.with_borrow(|st| b >= st.groups.len()) { return; }
    let (was_folded, indices) = ST.with_borrow_mut(|st| {
        let was_folded = st.collapsed.remove(&st.groups[b]);
        let max_b = st.groups.len().saturating_sub(1);
        let indices: Vec<usize> = st.rows.iter().filter(|r| !r.hdr).enumerate()
            .filter(|(_, r)| (r.grp.max(0) as usize).min(max_b) == b)
            .map(|(i, _)| i)
            .collect();
        (was_folded, indices)
    });
    unsafe {
        SetFocus(list);
        if was_folded {
            let _g = ui::layout_guard(list);
            let mut g: LVGROUP = std::mem::zeroed();
            g.cbSize = size_of::<LVGROUP>() as u32;
            g.mask = LVGF_STATE;
            g.iGroupId = b as i32 + 1;
            g.stateMask = LVGS_COLLAPSED;
            g.state = LVGS_COLLAPSIBLE;
            put(list, LVM_SETGROUPINFO, b + 1, &g as *const _ as isize);
            ui::invalidate_heading_cache();
        }
        apply_group_selection(list, &indices, additive);
        InvalidateRect(list, ptr::null(), 0);
        ui::status_dirty(h);
        details::refresh();
    }
}

unsafe fn apply_group_selection(list: HWND, indices: &[usize], additive: bool) {
    let mut it: LVITEMW = unsafe { std::mem::zeroed() };
    if !additive {
        it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, usize::MAX, &it as *const _ as isize);
    }
    if indices.is_empty() { return; }
    let all_selected = additive && indices.iter().all(|&i| put(list, LVM_GETITEMSTATE, i, LVIS_SELECTED as isize) != 0);
    let want = if all_selected { 0 } else { LVIS_SELECTED };
    for (n, &i) in indices.iter().enumerate() {
        it.stateMask = LVIS_SELECTED | if n == 0 && want != 0 { LVIS_FOCUSED } else { 0 };
        it.state = want | if n == 0 && want != 0 { LVIS_FOCUSED } else { 0 };
        put(list, LVM_SETITEMSTATE, i, &it as *const _ as isize);
    }
    if want != 0 {
        put(list, LVM_SETSELECTIONMARK, 0, indices[0] as isize);
    }
}

/// Sorts the rows for a column click, keeping folded groups folded and the rows of folded groups in the sort.
pub(crate) fn sort_and_regroup(st: &mut State, col: usize, asc: bool) -> usize {
    for v in st.hidden.iter_mut() { st.rows.append(v); }
    st.rows.retain(|r| !r.hdr);
    if is_home(&st.dir) && !ui::searching() { // hits are a flat list, also over the Home page
        home::sort_rows_in_groups(&mut st.rows, col, asc);
        st.groups = home::group_titles();
    } else {
        let by = group_by(&st.dir);
        sort_rows(&mut st.rows, col, asc, by);
        st.groups = group_titles(&st.rows, by);
    }
    // as in `load_rows`: the grouped picture view draws its headings itself, and the List view has none
    let no_headers = st.grouped_icons || st.thumbs && viewmode::list();
    st.hidden = if no_headers { vec![] } else { insert_headers(&mut st.rows, &st.groups, &st.collapsed) };
    st.rows.iter_mut().filter(|r| r.thumb == -1).for_each(|r| r.thumb = -2); // asked for by its old number
    st.labels.clear();
    st.rows.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_of_a_search_from_home_are_sorted_without_its_headings() {
        let hit = |name: &str| Row { avail: 0, display_date: None, name: name.into(), dir: false, size: 1, time: 0, created: 0, duration: None, icon: -1, thumb: -2, hdr: false, grp: -1 };
        let sorted = |query: Option<&str>| {
            ui::set_search(query.map(String::from));
            ST.with_borrow_mut(|st| {
                st.dir = HOME.into();
                st.collapsed = [home::group_titles()[0].clone()].into(); // "Quick access" was folded on Home
                st.rows = vec![hit(r"C:\b.txt"), hit(r"C:\a.txt")];
                let n = sort_and_regroup(st, 0, true);
                (n, st.rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>())
            })
        };
        assert_eq!(sorted(Some("txt")), (2, vec![r"C:\a.txt".into(), r"C:\b.txt".into()]));
        assert_eq!(sorted(None).0, 1, "Home itself keeps its folded heading");
    }

    #[test]
    fn select_details_group_unfolds_selects_and_ctrl_toggles_group_items() {
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(ptr::null());
            let host = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_POPUP, 0, 0, 320, 240, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_CHILD | LVS_REPORT | LVS_OWNERDATA, 0, 0, 300, 220, host, ptr::null_mut(), inst, ptr::null());
            let mk = |name: &str, hdr, grp| Row { avail: 0, display_date: None, name: name.into(), dir: false, size: 1, time: 0, created: 0, duration: None, icon: -1, thumb: -2, hdr, grp };
            ST.with_borrow_mut(|st| {
                st.list = list;
                st.main_list = list;
                st.groups = vec!["Today".into(), "Yesterday".into()];
                st.collapsed = ["Today".into()].into();
                st.rows = vec![mk("?Today", true, 0), mk("?Yesterday", true, 1), mk("y.txt", false, 1)];
                st.hidden = vec![vec![mk("t1.txt", false, 0), mk("t2.txt", false, 0)], vec![]];
            });
            put(list, LVM_SETITEMCOUNT, 3, 0);
            let sel = || (0..ST.with_borrow(|s| s.rows.len())).filter(|&i| put(list, LVM_GETITEMSTATE, i, LVIS_SELECTED as isize) != 0).collect::<Vec<_>>();

            // Clicking Today's title unfolds Today and selects only t1.txt (row 1) and t2.txt (row 2).
            select_details_group(host, 0, false);
            assert!(ST.with_borrow(|st| !st.collapsed.contains("Today")));
            assert_eq!(sel(), vec![1, 2]);

            // Ctrl-clicking Yesterday adds y.txt (row 4) to the selection.
            select_details_group(host, 1, true);
            assert_eq!(sel(), vec![1, 2, 4]);

            // Ctrl-clicking Today again toggles Today's items off, leaving Yesterday selected.
            select_details_group(host, 0, true);
            assert_eq!(sel(), vec![4]);

            ST.with_borrow_mut(|st| { st.list = ptr::null_mut(); st.main_list = ptr::null_mut(); st.rows.clear(); st.groups.clear(); st.hidden.clear(); st.collapsed.clear(); });
            DestroyWindow(host);
        }
    }
}
