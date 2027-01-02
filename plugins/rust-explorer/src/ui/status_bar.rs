//! Bottom status bar child window (`RxStatus`) hosting the always-ready centered search box,
//! scope chip, clear button, item counts, and right-hand sort indicator.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::sync::atomic::AtomicIsize;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use winrust_common::{backbuf::BackBuffer, edits::{CTRL_BACKSPACE, delete_word}};
use crate::finding::{scope_chip_label, search_hint};
use crate::wm::WM_UI;

const HOT_NONE: i32 = 0;
const HOT_PILL: i32 = 7300;
const HOT_SCOPE: i32 = 7301;
const HOT_CLEAR: i32 = 7302;

static STATUS_EDIT_OLD: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static STATUS_WND: Cell<isize> = const { Cell::new(0) };
    static STATUS_EDIT: Cell<isize> = const { Cell::new(0) };
    static STATUS_BRUSH: Cell<isize> = const { Cell::new(0) };
    static STATUS_HOT: Cell<i32> = const { Cell::new(HOT_NONE) };
    static KEEP_STATUS_FOCUS: Cell<bool> = const { Cell::new(false) };
    static LAST_SCOPE_R: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
    static LAST_CLEAR_R: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
    static LAST_PILL_R: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
}

pub(crate) fn status_window() -> HWND { STATUS_WND.get() as HWND }
pub(crate) fn status_edit() -> HWND { STATUS_EDIT.get() as HWND }

/// Consumes external-focus preservation when returning from Win+V / Ditto / IME into the bottom search box.
pub(crate) fn status_take_keep_focus() -> Option<HWND> {
    if !KEEP_STATUS_FOCUS.replace(false) { return None; }
    let se = status_edit();
    (!se.is_null() && search_bar_bottom() && unsafe { IsWindowVisible(se) != 0 }).then_some(se)
}

unsafe fn set_edit_text_silent(edit: HWND, text: &str) {
    if edit.is_null() { return; }
    let prev = status_search::SYNCING_SEARCH.replace(true);
    SetWindowTextW(edit, w(text).as_ptr());
    status_search::SYNCING_SEARCH.set(prev);
}

/// Creates the `RxStatus` child window and its embedded always-ready search `EDIT` control.
pub(crate) unsafe fn status_init(parent: HWND) {
    let inst = GetModuleHandleW(ptr::null());
    let sw = CreateWindowExW(0, w("RxStatus").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN, 0, 0, 0, 0, parent, 0 as _, inst, ptr::null());
    STATUS_WND.set(sw as isize);
    if sw.is_null() { return; }
    let style = WS_CHILD | (ES_AUTOHSCROLL | ES_NOHIDESEL) as u32 | if search_bar_bottom() { WS_VISIBLE } else { 0 };
    let se = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), style, 0, 0, 0, 0, sw, 0 as _, inst, ptr::null());
    STATUS_EDIT.set(se as isize);
    if !se.is_null() {
        let old = SetWindowLongPtrW(se, GWLP_WNDPROC, search_edit_proc as *const () as isize);
        STATUS_EDIT_OLD.store(old, Relaxed);
        let (body, _) = list_fonts();
        SendMessageW(se, WM_SETFONT, body as usize, 1);
        status_sync_folder(false);
    }
}

/// Re-applies font and background brush after a theme or DPI change.
pub(crate) unsafe fn status_restyle() {
    let old_br = STATUS_BRUSH.replace(0);
    if old_br != 0 { DeleteObject(old_br as HGDIOBJ); }
    let se = status_edit();
    if !se.is_null() {
        let (body, _) = list_fonts();
        SendMessageW(se, WM_SETFONT, body as usize, 1);
    }
    let sw = status_window();
    if !sw.is_null() {
        place_status_edit(sw);
        InvalidateRect(sw, ptr::null(), 0);
    }
}

/// Updates the bottom search box placeholder (`Search in <folder>`), optionally clearing query text on folder change.
pub(crate) unsafe fn status_sync_folder(clear_text: bool) {
    let se = status_edit();
    let sw = status_window();
    if se.is_null() || sw.is_null() { return; }
    if clear_text { set_edit_text_silent(se, ""); }
    let dir = crate::cur_dir();
    let hint = w(&search_hint(search_scope(), &dir));
    SendMessageW(se, 0x1501, 1, hint.as_ptr() as isize); // EM_SETCUEBANNER (shown even while focused and empty)
    place_status_edit(sw);
    InvalidateRect(sw, ptr::null(), 0);
}

/// Focuses the bottom search box and selects any existing query (Ctrl+F / F3 when bottom search is enabled).
pub(crate) unsafe fn status_focus_search() {
    KEEP_STATUS_FOCUS.set(false);
    let se = status_edit();
    let sw = status_window();
    if se.is_null() || sw.is_null() { return; }
    ShowWindow(se, SW_SHOW);
    SetFocus(se);
    SendMessageW(se, EM_SETSEL, 0, -1);
    InvalidateRect(sw, ptr::null(), 0);
}

/// Returns the trimmed query currently typed in the bottom search box.
pub(crate) unsafe fn status_typed_query() -> String {
    status_search::read_edit_text(status_edit()).trim().to_string()
}

unsafe fn status_chip_metrics(sw: HWND, dir: &Path) -> (String, i32) {
    let label = scope_chip_label(search_scope(), dir);
    let dc = GetDC(sw);
    if dc.is_null() { return (label, sc(80)); }
    let f = kept_font(12, 400, ui_face()) as HFONT;
    let of = SelectObject(dc, f);
    let mut tr = rc(0, 0, 0, 0);
    DrawTextW(dc, w(&label).as_ptr(), -1, &mut tr, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, of);
    ReleaseDC(sw, dc);
    (label, (tr.right + sc(18)).min(sc(148)))
}

unsafe fn show_clear_btn() -> bool {
    (searching() && !recent()) || !status_search::read_edit_text(status_edit()).is_empty()
}

pub(super) unsafe fn place_status_edit(sw: HWND) {
    let se = status_edit();
    if sw.is_null() || se.is_null() { return; }
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(sw, &mut cr);
    let dir = crate::cur_dir();
    let (_, chip_w) = status_chip_metrics(sw, &dir);
    let l = status_bar_layout(cr.right, cr.bottom, search_bar_bottom(), show_clear_btn(), chip_w);
    if l.edit.right > l.edit.left {
        MoveWindow(se, l.edit.left, l.edit.top, l.edit.right - l.edit.left, l.edit.bottom - l.edit.top, 1);
        if IsWindowVisible(se) == 0 { ShowWindow(se, SW_SHOW); }
    } else if IsWindowVisible(se) != 0 {
        ShowWindow(se, SW_HIDE);
    }
}

unsafe fn clear_bottom_search(root: HWND, focus_list: bool) {
    KillTimer(root, LIVE_SEARCH_TIMER);
    set_edit_text_silent(status_edit(), "");
    if searching() && !recent() { crate::reload_kept(root); }
    if focus_list {
        let list = ST.with_borrow(|st| st.list);
        if !list.is_null() { SetFocus(list); }
    }
    let sw = status_window();
    if !sw.is_null() {
        place_status_edit(sw);
        InvalidateRect(sw, ptr::null(), 0);
    }
}

unsafe extern "system" fn search_edit_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_SETFOCUS {
        KEEP_STATUS_FOCUS.set(false);
        let sw = GetParent(h);
        if !sw.is_null() { InvalidateRect(sw, ptr::null(), 0); }
    } else if m == WM_KILLFOCUS {
        let next = wp as HWND;
        let external = next.is_null() || {
            let own_root = GetAncestor(h, GA_ROOT);
            let next_root = GetAncestor(next, GA_ROOT);
            own_root.is_null() || next_root != own_root
        };
        KEEP_STATUS_FOCUS.set(external);
        let sw = GetParent(h);
        if !sw.is_null() { InvalidateRect(sw, ptr::null(), 0); }
    } else if matches!(wp, 13 | 27) && matches!(m, WM_KEYDOWN | WM_CHAR) {
        if m == WM_KEYDOWN {
            let root = GetAncestor(h, GA_ROOT);
            if wp == 13 {
                KillTimer(root, LIVE_SEARCH_TIMER);
                let q = status_search::read_edit_text(h);
                let q = q.trim();
                let list = ST.with_borrow(|st| st.list);
                if !q.is_empty() {
                    crate::search(root, q);
                    if !list.is_null() { SetFocus(list); }
                } else if searching() && !recent() {
                    crate::reload_kept(root);
                    if !list.is_null() { SetFocus(list); }
                }
            } else {
                clear_bottom_search(root, true);
            }
        }
        return 0;
    } else if m == WM_CHAR && wp == CTRL_BACKSPACE {
        delete_word(h);
        return 0;
    } else if m == WM_CHAR && (wp == 1 || wp == 6) {
        SendMessageW(h, EM_SETSEL, 0, -1);
        return 0;
    }
    let old = STATUS_EDIT_OLD.load(Relaxed);
    CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), h, m, wp, lp)
}

unsafe fn status_hit(x: i32, y: i32) -> i32 {
    let sr = LAST_SCOPE_R.get();
    if sr.right > sr.left && inside(&sr, x, y) { return HOT_SCOPE; }
    let cr = LAST_CLEAR_R.get();
    if cr.right > cr.left && inside(&cr, x, y) { return HOT_CLEAR; }
    let pr = LAST_PILL_R.get();
    if pr.right > pr.left && inside(&pr, x, y) { return HOT_PILL; }
    HOT_NONE
}

unsafe fn paint_rx_status(sw: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(sw, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(sw, &mut cr);
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, cr.right, cr.bottom));
    if dc.is_null() { EndPaint(sw, &ps); return; }

    frame_begin();
    fill_rect_solid(dc, &cr, pal().bg);
    winrust_common::style::backdrop(dc, cr, sc(100) as f32 / 100.0);
    fill(dc, rc(0, 0, cr.right, 1), pal().line, 0);

    let snap = ST.with(|c| {
        c.try_borrow().ok().map(|s| {
            let (mut n, mut bytes, mut i) = (0usize, 0u64, -1isize);
            loop {
                i = SendMessageW(s.list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
                let Some(r) = usize::try_from(i).ok().and_then(|i| s.rows.get(i)) else { break };
                if r.hdr { continue; }
                n += 1;
                if r.size != SIZE_UNKNOWN { bytes += r.size; }
            }
            let total = s.rows.iter().filter(|r| !r.hdr).count() + s.hidden.iter().map(Vec::len).sum::<usize>();
            (total, n, bytes, this_pc(&s.dir) && !searching(), s.dir.clone())
        })
    });
    let dir = snap.as_ref().map(|s| s.4.clone()).unwrap_or_default();
    let (chip_label, chip_w) = if search_bar_bottom() { status_chip_metrics(sw, &dir) } else { (String::new(), 0) };
    let l = status_bar_layout(cr.right, cr.bottom, search_bar_bottom(), search_bar_bottom() && show_clear_btn(), chip_w);
    LAST_PILL_R.set(l.pill);
    LAST_SCOPE_R.set(l.scope);
    LAST_CLEAR_R.set(l.clear);

    let hot = STATUS_HOT.get();
    let (f_txt, f_glyph, f_small) = (kept_font(12, 400, ui_face()) as HFONT, kept_font(14, 400, winrust_common::style::icon_face()) as HFONT, kept_font(11, 400, winrust_common::style::icon_face()) as HFONT);
    let of = SelectObject(dc, f_txt);
    SetBkMode(dc, TRANSPARENT as i32);

    if l.pill.right > l.pill.left {
        let se = status_edit();
        let focused = !se.is_null() && (GetFocus() == se || KEEP_STATUS_FOCUS.get());
        let active_ring = hv(HOT_PILL, focused || hot != HOT_NONE);
        let rad = sc(15).min((l.pill.bottom - l.pill.top) / 2);
        let border = if focused { pal().accent } else { mix(pal().line, pal().accent, active_ring * 0.65) };
        fill(dc, l.pill, border, rad);
        fill(dc, rc(l.pill.left + 1, l.pill.top + 1, l.pill.right - 1, l.pill.bottom - 1), pill(), (rad - 1).max(0));
        SelectObject(dc, f_glyph);
        text(dc, "\u{E721}", l.icon, if focused || (searching() && !recent()) { pal().accent } else { pal().dim }, DT_CENTER);
        if l.clear.right > l.clear.left {
            glow(dc, HOT_CLEAR, l.clear, pill(), pal().hover, sc(6), hot == HOT_CLEAR);
            SelectObject(dc, f_small);
            text(dc, "\u{E711}", l.clear, if hot == HOT_CLEAR { pal().text } else { pal().dim }, DT_CENTER);
        }
        if l.scope.right > l.scope.left {
            let chip_base = mix(pill(), pal().text, 0.08);
            fill(dc, l.scope, chip_base, sc(8));
            glow(dc, HOT_SCOPE, l.scope, chip_base, pal().hover, sc(8), hot == HOT_SCOPE);
            SelectObject(dc, f_txt);
            text(dc, &chip_label, l.scope, if hot == HOT_SCOPE { pal().text } else { pal().accent }, DT_CENTER);
        }
    }

    if let Some((n, sel, bytes, drives, _)) = snap {
        let (left, right) = super::status::status_texts(n, sel, bytes);
        SelectObject(dc, f_txt);
        text(dc, &left, l.left, pal().dim, DT_LEFT);
        if !drives && l.right.right > l.right.left {
            text(dc, &right, l.right, pal().dim, DT_RIGHT);
        }
    }
    SelectObject(dc, of);
    FRAME.with(|f| f.show(wdc, &cr));
    frame_end(sw);
    EndPaint(sw, &ps);
}

pub(crate) unsafe extern "system" fn status_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
    match m {
        WM_PAINT => paint_rx_status(h),
        WM_ERASEBKGND => return 1,
        WM_SIZE => { place_status_edit(h); InvalidateRect(h, ptr::null(), 0); }
        WM_TIMER if wp == 4 => { InvalidateRect(h, ptr::null(), 0); }
        WM_MOUSEMOVE => {
            let k = status_hit(x, y);
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            if STATUS_HOT.replace(k) != k { InvalidateRect(h, ptr::null(), 0); }
        }
        WM_MOUSELEAVE => { if STATUS_HOT.replace(HOT_NONE) != HOT_NONE { InvalidateRect(h, ptr::null(), 0); } }
        WM_LBUTTONDOWN => {
            let root = GetParent(h);
            match status_hit(x, y) {
                HOT_SCOPE => { press(HOT_SCOPE); InvalidateRect(h, ptr::null(), 0); PostMessageW(root, WM_UI, 25, 0); }
                HOT_CLEAR => { press(HOT_CLEAR); clear_bottom_search(root, false); }
                HOT_PILL => { let se = status_edit(); if !se.is_null() { SetFocus(se); } InvalidateRect(h, ptr::null(), 0); }
                _ => {}
            }
        }
        WM_COMMAND if (wp >> 16) == 0x0300 => on_search_text_changed(GetParent(h), lp as HWND),
        WM_COMMAND if (wp >> 16) == 0x0100 || (wp >> 16) == 0x0200 => { InvalidateRect(h, ptr::null(), 0); }
        WM_CTLCOLOREDIT => {
            let dc = wp as HDC;
            SetTextColor(dc, pal().text);
            SetBkColor(dc, pill());
            if STATUS_BRUSH.get() == 0 { STATUS_BRUSH.set(CreateSolidBrush(pill()) as isize); }
            return STATUS_BRUSH.get();
        }
        WM_DESTROY => {
            let old_br = STATUS_BRUSH.replace(0);
            if old_br != 0 { DeleteObject(old_br as HGDIOBJ); }
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}
