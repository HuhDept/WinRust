//! Search bar placement preference (bottom status bar vs top address bar), pure status-bar geometry,
//! and debounced live current-folder search orchestration.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::sync::atomic::AtomicU8;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use crate::finding::{SearchScope, effective_scope};

/// Main-window timer ID for debounced auto-search in Current Folder scope (disjoint from all other timers).
pub(crate) const LIVE_SEARCH_TIMER: usize = 40;
/// Pause duration before live current-folder search starts automatically after the last keystroke.
pub(crate) const LIVE_SEARCH_DELAY_MS: u32 = 900;
/// Status bar height (DIP) when the bottom search bar is active.
pub(crate) const STATUS_SEARCH_H: i32 = 38;

/// Cached search-bar placement: 0 = unread, 1 = bottom status bar (default), 2 = top address bar.
static SEARCH_POS: AtomicU8 = AtomicU8::new(0);

thread_local! {
    pub(super) static SYNCING_SEARCH: Cell<bool> = const { Cell::new(false) };
}

fn search_top_marker() -> PathBuf {
    crate::mixed_marker().with_file_name("search-top")
}

/// True when the search box lives in the center of the bottom status bar (default).
/// False when the user chose "Top address bar" in the folder menu.
pub(crate) fn search_bar_bottom() -> bool {
    match SEARCH_POS.load(Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let bottom = if cfg!(test) { true } else { !search_top_marker().exists() };
            SEARCH_POS.store(if bottom { 1 } else { 2 }, Relaxed);
            bottom
        }
    }
}

#[cfg(test)]
pub(crate) fn set_search_bottom_for_test(bottom: bool) -> bool {
    let prev = search_bar_bottom();
    SEARCH_POS.store(if bottom { 1 } else { 2 }, Relaxed);
    prev
}

/// Effective status bar height in logical DIP.
pub(crate) fn status_h() -> i32 {
    if search_bar_bottom() { STATUS_SEARCH_H } else { STATUS_H }
}

/// Switches search box placement between Bottom status bar and Top address bar, persists it, and relayouts immediately.
pub(crate) unsafe fn set_search_bar_bottom(h: HWND, bottom: bool) {
    let marker = search_top_marker();
    if bottom {
        let _ = fs::remove_file(&marker);
    } else {
        if let Some(d) = marker.parent() { let _ = fs::create_dir_all(d); }
        let _ = fs::write(&marker, "1");
    }
    SEARCH_POS.store(if bottom { 1 } else { 2 }, Relaxed);
    if bottom {
        set_asking(false);
        crate::edits::close_if_inactive();
    } else {
        status_cancel_live_search(h);
    }
    let se = status_edit();
    if !se.is_null() {
        ShowWindow(se, if bottom { SW_SHOW } else { SW_HIDE });
        if !bottom && GetFocus() == se {
            let list = ST.with_borrow(|st| st.list);
            if !list.is_null() { SetFocus(list); }
        }
    }
    status_sync_folder(false);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    layout_children(cr.right, cr.bottom);
    let tab = ST.with_borrow(|st| st.tab);
    if !tab.is_null() {
        place_edit(tab);
        InvalidateRect(tab, ptr::null(), 0);
    }
    status_dirty(h);
}

#[derive(Clone, Copy)]
pub(crate) struct StatusLayout {
    pub(crate) left: RECT,
    pub(crate) pill: RECT,
    pub(crate) icon: RECT,
    pub(crate) edit: RECT,
    pub(crate) clear: RECT,
    pub(crate) scope: RECT,
    pub(crate) right: RECT,
}

/// Pure geometry calculation for `RxStatus` across all window widths and DPIs.
/// Guarantees left item count, center search pill, and right sort indicator stay strictly disjoint.
pub(crate) fn status_bar_layout(cw: i32, ch: i32, bottom_search: bool, show_clear: bool, chip_w: i32) -> StatusLayout {
    let empty = rc(0, 0, 0, 0);
    let pad = sc(14).min((cw / 4).max(0));
    if !bottom_search || cw < sc(400) || ch <= sc(20) {
        let mid = cw / 2;
        return StatusLayout {
            left: rc(pad, 1, mid.max(pad), ch),
            pill: empty, icon: empty, edit: empty, clear: empty, scope: empty,
            right: rc(mid, 1, (cw - pad).max(mid), ch),
        };
    }
    let gap = sc(12);
    let right_w = sc(124).min(cw / 4);
    let mut left_w = (cw * 24 / 100).clamp(sc(130), sc(270));
    let mut zone_l = pad + left_w + gap;
    let zone_r = (cw - pad - right_w - gap).max(zone_l);
    if zone_r - zone_l < sc(200) {
        left_w = sc(96).min((cw - pad * 2 - right_w - gap * 2 - sc(180)).max(sc(60)));
        zone_l = pad + left_w + gap;
    }
    let avail = (zone_r - zone_l).max(0);
    if avail < sc(160) {
        let mid = cw / 2;
        return StatusLayout {
            left: rc(pad, 1, mid.max(pad), ch),
            pill: empty, icon: empty, edit: empty, clear: empty, scope: empty,
            right: rc(mid, 1, (cw - pad).max(mid), ch),
        };
    }
    let pill_w = avail.clamp(sc(220), sc(680)).min(avail);
    let pill_l = (cw / 2 - pill_w / 2).clamp(zone_l, (zone_r - pill_w).max(zone_l));
    let pill_r = pill_l + pill_w;
    let py = sc(4).min(((ch - sc(24)) / 2).max(2));
    let pill = rc(pill_l, py.max(2), pill_r, (ch - py).max(py + 2));

    let icon = rc(pill.left + sc(8), pill.top, (pill.left + sc(30)).min(pill.right), pill.bottom);
    let scope = if chip_w > 0 && pill_w >= chip_w + sc(108) {
        rc(pill.right - sc(4) - chip_w, pill.top + sc(3), pill.right - sc(4), pill.bottom - sc(3))
    } else {
        empty
    };
    let right_inner = if scope.right > scope.left { scope.left - sc(4) } else { pill.right - sc(6) };
    let clear = if show_clear && right_inner - icon.right >= sc(68) {
        rc(right_inner - sc(22), pill.top + sc(3), right_inner, pill.bottom - sc(3))
    } else {
        empty
    };
    let edit_l = icon.right + sc(2);
    let edit_r = if clear.right > clear.left { clear.left - sc(2) } else { right_inner - sc(2) }.max(edit_l);
    let eh = sc(20).min((pill.bottom - pill.top - sc(4)).max(12));
    let edit_t = (pill.top + pill.bottom - eh) / 2;
    let edit = rc(edit_l, edit_t, edit_r, edit_t + eh);

    StatusLayout {
        left: rc(pad, 1, (pill.left - gap).max(pad), ch),
        pill, icon, edit, clear, scope,
        right: rc((pill.right + gap).min(cw - pad), 1, (cw - pad).max(0), ch),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveSearchAction {
    ExitSearch,
    CancelTimer,
    Schedule,
}

/// Decides what debounced live search should do when search text changes.
/// Automatically triggers only for Current Folder scope (`SearchScope::Folder`); clearing text exits active search.
pub(crate) fn decide_live_search(
    typed: &str,
    scope: SearchScope,
    dir: &Path,
    currently_searching: bool,
    currently_recent: bool,
    active_query: Option<&str>,
) -> LiveSearchAction {
    let q = typed.trim();
    if q.is_empty() {
        return if currently_searching && !currently_recent {
            LiveSearchAction::ExitSearch
        } else {
            LiveSearchAction::CancelTimer
        };
    }
    if effective_scope(scope, dir) != SearchScope::Folder {
        return LiveSearchAction::CancelTimer;
    }
    if currently_searching && !currently_recent && active_query == Some(q) {
        return LiveSearchAction::CancelTimer;
    }
    LiveSearchAction::Schedule
}

pub(crate) unsafe fn status_cancel_live_search(root: HWND) {
    if !root.is_null() { KillTimer(root, LIVE_SEARCH_TIMER); }
}

pub(super) unsafe fn read_edit_text(edit: HWND) -> String {
    if edit.is_null() { return String::new(); }
    let len = GetWindowTextLengthW(edit).max(0) as usize;
    if len == 0 { return String::new(); }
    let mut buf = vec![0u16; len + 1];
    let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Shared `EN_CHANGE` handler for both the bottom search box and the top address/search box (when `asking()`).
pub(crate) unsafe fn on_search_text_changed(root: HWND, edit: HWND) {
    if SYNCING_SEARCH.get() || root.is_null() || edit.is_null() { return; }
    let typed = read_edit_text(edit);
    let dir = crate::cur_dir();
    match decide_live_search(&typed, search_scope(), &dir, searching(), recent(), search_query().as_deref()) {
        LiveSearchAction::ExitSearch => {
            KillTimer(root, LIVE_SEARCH_TIMER);
            crate::reload_kept(root);
        }
        LiveSearchAction::CancelTimer => {
            KillTimer(root, LIVE_SEARCH_TIMER);
        }
        LiveSearchAction::Schedule => {
            SetTimer(root, LIVE_SEARCH_TIMER, LIVE_SEARCH_DELAY_MS, None);
        }
    }
    if edit == status_edit() {
        let sw = status_window();
        if !sw.is_null() {
            place_status_edit(sw);
            InvalidateRect(sw, ptr::null(), 0);
        }
    }
}

/// Called when `LIVE_SEARCH_TIMER` fires on the main window: runs current-folder search without stealing focus.
pub(crate) unsafe fn status_on_live_timer(root: HWND) {
    KillTimer(root, LIVE_SEARCH_TIMER);
    let edit = if search_bar_bottom() {
        status_edit()
    } else if asking() {
        ST.with_borrow(|st| st.edit)
    } else {
        ptr::null_mut()
    };
    if edit.is_null() { return; }
    let typed = read_edit_text(edit);
    let dir = crate::cur_dir();
    if decide_live_search(&typed, search_scope(), &dir, searching(), recent(), search_query().as_deref()) == LiveSearchAction::Schedule {
        crate::search(root, typed.trim());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_bar_layout_keeps_left_pill_and_right_disjoint_across_widths_and_dpi() {
        for dpi in [96, 144, 192, 288] {
            set_dpi(dpi);
            for w_dip in [300, 420, 640, 760, 1000, 1280, 1920] {
                let (cw, ch) = (sc(w_dip), sc(STATUS_SEARCH_H));
                let l = status_bar_layout(cw, ch, true, true, sc(84));
                assert!(l.left.left >= 0 && l.left.right <= cw);
                assert!(l.right.left >= 0 && l.right.right <= cw);
                if l.pill.right > l.pill.left {
                    assert!(l.left.right <= l.pill.left, "dpi={dpi} w={w_dip}: left overlaps pill");
                    assert!(l.pill.right <= l.right.left, "dpi={dpi} w={w_dip}: pill overlaps right");
                    assert!(l.pill.top >= 2 && l.pill.bottom < ch);
                    assert!(l.icon.right <= l.edit.left && l.edit.right <= l.pill.right);
                    if l.clear.right > l.clear.left { assert!(l.edit.right <= l.clear.left); }
                    if l.scope.right > l.scope.left { assert!(l.clear.right <= l.scope.left && l.scope.right <= l.pill.right); }
                }
            }
            let wide = status_bar_layout(sc(1280), sc(STATUS_SEARCH_H), true, true, sc(84));
            assert!(wide.pill.right - wide.pill.left >= sc(500));
            let top = status_bar_layout(sc(1280), sc(STATUS_H), false, true, sc(84));
            assert_eq!(top.pill.right, 0);
        }
        set_dpi(96);
    }

    #[test]
    fn live_search_only_auto_triggers_in_current_folder_and_exits_when_cleared() {
        let dir = Path::new(r"D:\Work\Reports");
        assert_eq!(decide_live_search("abc", SearchScope::Folder, dir, false, false, None), LiveSearchAction::Schedule);
        assert_eq!(decide_live_search(" abc ", SearchScope::Folder, dir, true, false, Some("abc")), LiveSearchAction::CancelTimer);
        assert_eq!(decide_live_search("   ", SearchScope::Folder, dir, true, false, Some("abc")), LiveSearchAction::ExitSearch);
        assert_eq!(decide_live_search("", SearchScope::Folder, dir, false, false, None), LiveSearchAction::CancelTimer);
        assert_eq!(decide_live_search("", SearchScope::Folder, dir, true, true, Some(RECENT)), LiveSearchAction::CancelTimer);
        assert_eq!(decide_live_search("abc", SearchScope::Drive, dir, false, false, None), LiveSearchAction::CancelTimer);
        assert_eq!(decide_live_search("abc", SearchScope::All, dir, false, false, None), LiveSearchAction::CancelTimer);
        assert_eq!(decide_live_search("abc", SearchScope::Folder, Path::new(r"D:\"), false, false, None), LiveSearchAction::CancelTimer);
        assert_eq!(decide_live_search("abc", SearchScope::Folder, Path::new(THIS_PC), false, false, None), LiveSearchAction::CancelTimer);
    }
}
