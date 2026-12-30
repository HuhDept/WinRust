//! Win32 lazy-pooled cascading popup windows for Windows XP "All Programs" (`MAX_CASCADE_DEPTH = 5`).
//!
//! Popups are `WS_POPUP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST` with
//! `hwndParent = start_root_hwnd`, shown via `SW_SHOWNOACTIVATE` and returning `MA_NOACTIVATE`
//! on `WM_MOUSEACTIVATE` so the root Start panel never loses keyboard focus.

use super::*;
use super::safe_triangle::{
    CascadeKeyAction, CascadeLevelState, CascadeState, MAX_CASCADE_DEPTH, RootClickAction,
    RootHoverAction, SafeTriangle, all_programs_hover_delay_ms, place_cascade_popup,
};
use crate::mac::draw_icon;
use winrust_common::ui_metrics::{PhysPoint, PhysRect};

const CASCADE_CLASS: &str = "topbar_xp_cascade";
const ITEM_H_DIP: i32 = 24;
const POPUP_W_DIP: i32 = 216;
const PAD_DIP: i32 = 4;

#[derive(Clone, Copy)]
enum PendingTimer {
    None,
    Open(RECT),
    Close,
}

thread_local! {
    static POOL: RefCell<[HWND; MAX_CASCADE_DEPTH]> = const { RefCell::new([null_mut(); MAX_CASCADE_DEPTH]) };
    static STATE: RefCell<CascadeState> = RefCell::new(CascadeState::new());
    static LEVEL_ITEMS: RefCell<Vec<Vec<CascadeNode>>> = const { RefCell::new(Vec::new()) };
    static ROOT_HW: Cell<HWND> = const { Cell::new(null_mut()) };
    static PENDING_TIMER: Cell<PendingTimer> = const { Cell::new(PendingTimer::None) };
}

pub(crate) fn init_cascade(hi: HINSTANCE) {
    unsafe {
        let class = wide(CASCADE_CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(cascade_proc), hInstance: hi,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..zeroed()
        };
        RegisterClassW(&wc);
    }
}

pub(crate) fn is_open() -> bool { STATE.with_borrow(|s| s.is_open()) }

/// Returns `true` if `hw` belongs to the cascade popup pool (prevents root `WA_INACTIVE` dismissal).
pub(crate) fn owns_hwnd(hw: HWND) -> bool {
    !hw.is_null() && POOL.with_borrow(|p| p.contains(&hw))
}

pub(crate) unsafe fn point_in_cascade(pt: POINT) -> bool {
    POOL.with_borrow(|p| p.iter().any(|&hw| crate::fly::wnd::point_in_window(hw, pt)))
}

unsafe fn cancel_timer(root: HWND) {
    PENDING_TIMER.set(PendingTimer::None);
    if !root.is_null() && IsWindow(root) != 0 {
        KillTimer(root, XP_CASCADE_TIMER);
    }
}

unsafe fn cursor_in_cascade() -> bool {
    let ctx = windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(-4isize as _);
    let mut pt: POINT = zeroed();
    let ok = GetCursorPos(&mut pt) != 0;
    windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(ctx);
    ok && point_in_cascade(pt)
}

pub(crate) unsafe fn hide_all() {
    cancel_timer(ROOT_HW.get());
    STATE.with_borrow_mut(|s| s.clear());
    LEVEL_ITEMS.with_borrow_mut(|v| v.clear());
    POOL.with_borrow(|p| for &hw in p { if !hw.is_null() && IsWindow(hw) != 0 { ShowWindow(hw, SW_HIDE); } });
}

/// Opens level 0 ("All Programs") anchored directly to the "All Programs" button rect in `root`
/// (overlapping the right column just like Windows XP) strictly from in-memory `APPS`.
pub(crate) unsafe fn open_all_programs(root: HWND, anchor_client: RECT) {
    if root.is_null() { return; }
    cancel_timer(root);
    ROOT_HW.set(root);
    let nodes = build_all_programs_tree(lock_apps().as_slice());
    let (mut tl, mut br) = (POINT { x: anchor_client.left, y: anchor_client.top }, POINT { x: anchor_client.right, y: anchor_client.bottom });
    ClientToScreen(root, &mut tl);
    ClientToScreen(root, &mut br);
    let anchor = PhysRect { left: tl.x, top: tl.y, right: br.x, bottom: br.y };
    open_level_nodes(root, 0, 0, anchor, nodes, false);
    if let Some(lvl0) = STATE.with_borrow(|st| st.levels().first().copied()) {
        let mut cur: POINT = zeroed();
        let apex = if GetCursorPos(&mut cur) != 0 {
            PhysPoint { x: cur.x, y: cur.y }
        } else {
            PhysPoint { x: (anchor.left + anchor.right) / 2, y: (anchor.top + anchor.bottom) / 2 }
        };
        let delay = all_programs_hover_delay_ms(i18n::style::resolved_bar().motion.hover_delay_ms);
        let tri = SafeTriangle::from_submenu(apex, lvl0.rect, lvl0.open_left, now_ms(), delay);
        STATE.with_borrow_mut(|st| st.set_root_triangle(Some(tri)));
    }
}

/// Toggles the XP "All Programs" cascade on primary click.
pub(crate) unsafe fn toggle_all_programs(root: HWND, anchor_client: RECT) {
    cancel_timer(root);
    match STATE.with_borrow(|st| st.on_root_click(true)) {
        RootClickAction::Open => open_all_programs(root, anchor_client),
        RootClickAction::Close => hide_all(),
        RootClickAction::None => {}
    }
}

/// Handles pointer motion over the root XP Start window: delayed hover-open on "All Programs"
/// and automatic close (respecting the root safe triangle) when moving to other Start items.
pub(crate) unsafe fn on_root_move(
    root: HWND,
    over_all_programs: bool,
    all_programs_rc: Option<RECT>,
    entered_all_programs: bool,
    screen_pt: PhysPoint,
) {
    let action = STATE.with_borrow(|st| st.on_root_move(over_all_programs, entered_all_programs, screen_pt, now_ms()));
    match action {
        RootHoverAction::None => {}
        RootHoverAction::ScheduleOpen => {
            if let Some(rc) = all_programs_rc {
                let delay = all_programs_hover_delay_ms(i18n::style::resolved_bar().motion.hover_delay_ms);
                PENDING_TIMER.set(PendingTimer::Open(rc));
                SetTimer(root, XP_CASCADE_TIMER, delay, None);
            }
        }
        RootHoverAction::CancelPending => cancel_timer(root),
        RootHoverAction::CloseNow => {
            hide_all();
            InvalidateRect(root, null(), 0);
        }
        RootHoverAction::ScheduleClose { delay_ms } => {
            if !matches!(PENDING_TIMER.get(), PendingTimer::Close) {
                PENDING_TIMER.set(PendingTimer::Close);
                SetTimer(root, XP_CASCADE_TIMER, delay_ms.max(16), None);
            }
        }
    }
}

/// Cancels a pending hover-open when the pointer leaves the root XP Start window.
pub(crate) unsafe fn on_root_leave(root: HWND) {
    if matches!(PENDING_TIMER.get(), PendingTimer::Open(_)) {
        cancel_timer(root);
    }
}

/// Handles `XP_CASCADE_TIMER` firing on the root XP Start window.
pub(crate) unsafe fn on_root_timer(root: HWND, over_all_programs: bool) {
    let pending = PENDING_TIMER.replace(PendingTimer::None);
    if !root.is_null() && IsWindow(root) != 0 {
        KillTimer(root, XP_CASCADE_TIMER);
    }
    match pending {
        PendingTimer::Open(rc) if over_all_programs && !is_open() => {
            open_all_programs(root, rc);
            InvalidateRect(root, null(), 0);
        }
        PendingTimer::Close if !over_all_programs && is_open() && !cursor_in_cascade() => {
            hide_all();
            InvalidateRect(root, null(), 0);
        }
        _ => {}
    }
}

pub(crate) unsafe fn on_root_key(vk: u16) -> bool {
    if !is_open() { return false; }
    let (depth, count, is_folder) = STATE.with_borrow(|st| {
        let d = st.depth().saturating_sub(1);
        let hov = st.levels().get(d).and_then(|l| l.hovered);
        LEVEL_ITEMS.with_borrow(|li| {
            let items = li.get(d).map(Vec::as_slice).unwrap_or(&[]);
            (d, items.len(), hov.and_then(|i| items.get(i)).is_some_and(|n| matches!(n, CascadeNode::Folder { .. })))
        })
    });
    match STATE.with_borrow_mut(|st| st.handle_key(vk, count, is_folder)) {
        CascadeKeyAction::None => false,
        CascadeKeyAction::SelectionChanged(_) => { repaint_level(depth); true }
        CascadeKeyAction::ClosedLevel { remaining_depth } => {
            hide_from(remaining_depth);
            if remaining_depth == 0 { invalidate(); }
            true
        }
        CascadeKeyAction::OpenSubmenu(sel) => { open_child_from_level(depth, sel); true }
        CascadeKeyAction::ActivateItem(sel) => { activate_item(depth, sel); true }
    }
}

unsafe fn ensure_popup(root: HWND, depth: usize) -> HWND {
    let existing = POOL.with_borrow(|p| p[depth]);
    if !existing.is_null() && IsWindow(existing) != 0 { return existing; }
    let hw = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
        wide(CASCADE_CLASS).as_ptr(), null(), WS_POPUP, 0, 0, 1, 1,
        root, null_mut(), GetModuleHandleW(null()), null(),
    );
    POOL.with_borrow_mut(|p| p[depth] = hw);
    hw
}

unsafe fn hide_from(depth: usize) {
    POOL.with_borrow(|p| for &hw in p.iter().skip(depth) { if !hw.is_null() && IsWindow(hw) != 0 { ShowWindow(hw, SW_HIDE); } });
    LEVEL_ITEMS.with_borrow_mut(|li| li.truncate(depth));
}

unsafe fn work_area_for(root: HWND) -> PhysRect {
    let hmon = MonitorFromWindow(root, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if !hmon.is_null() && GetMonitorInfoW(hmon, &mut mi) != 0 {
        PhysRect { left: mi.rcWork.left, top: mi.rcWork.top, right: mi.rcWork.right, bottom: mi.rcWork.bottom }
    } else {
        PhysRect { left: 0, top: 0, right: 1920, bottom: 1040 }
    }
}

/// Pure anti-flicker predicate: repaint or re-layout a cascade level only when hover or depth changes.
pub(crate) const fn should_repaint_cascade(prev_hover: Option<usize>, next_hover: Option<usize>, prev_depth: usize, next_depth: usize) -> bool {
    let hover_changed = match (prev_hover, next_hover) { (None, None) => false, (Some(a), Some(b)) => a != b, _ => true };
    hover_changed || prev_depth != next_depth
}

unsafe fn open_level_nodes(root: HWND, depth: usize, parent_idx: usize, anchor: PhysRect, nodes: Vec<CascadeNode>, open_left: bool) {
    if depth >= MAX_CASCADE_DEPTH || nodes.is_empty() { return; }
    let (item_h, pad) = (sc(ITEM_H_DIP).max(18), sc(PAD_DIP));
    let (rect, needs_scroll) = place_cascade_popup(anchor, (sc(POPUP_W_DIP), nodes.len() as i32 * item_h + pad * 2), work_area_for(root), open_left);
    let hw = ensure_popup(root, depth);
    if hw.is_null() { return; }
    if STATE.with_borrow(|st| st.levels().get(depth).is_some_and(|l| l.parent_item_idx == parent_idx && l.rect == rect)) && IsWindowVisible(hw) != 0 { return; }
    let level = CascadeLevelState { parent_item_idx: parent_idx, hovered: Some(0), scroll_offset: 0, rect, needs_scroll, open_left: rect.right <= anchor.left + 4 };
    if !STATE.with_borrow_mut(|st| st.open_level(depth, level)) { return; }
    hide_from(depth + 1);
    LEVEL_ITEMS.with_borrow_mut(|li| { li.truncate(depth); li.push(nodes); });
    SetWindowPos(hw, HWND_TOPMOST, rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(hw, null(), 0);
}

unsafe fn open_child_from_level(depth: usize, idx: usize) {
    let Some(children) = LEVEL_ITEMS.with_borrow(|li| match li.get(depth)?.get(idx)? {
        CascadeNode::Folder { children, .. } => Some(children.clone()),
        CascadeNode::App { .. } => None,
    }) else { return };
    let Some(lvl) = STATE.with_borrow(|st| st.levels().get(depth).copied()) else { return };
    let (item_h, pad) = (sc(ITEM_H_DIP).max(18), sc(PAD_DIP));
    let row_y = lvl.rect.top + pad + idx.saturating_sub(lvl.scroll_offset) as i32 * item_h;
    open_level_nodes(ROOT_HW.get(), depth + 1, idx, PhysRect { left: lvl.rect.left, top: row_y, right: lvl.rect.right, bottom: row_y + item_h }, children, lvl.open_left);
}

unsafe fn activate_item(depth: usize, idx: usize) {
    if let Some(path) = LEVEL_ITEMS.with_borrow(|li| match li.get(depth)?.get(idx)? {
        CascadeNode::App { path, .. } => Some(path.clone()),
        CascadeNode::Folder { .. } => None,
    }) {
        hide_all();
        launch_path(&path);
    }
}

unsafe fn repaint_level(depth: usize) {
    let hw = POOL.with_borrow(|p| p.get(depth).copied().unwrap_or(null_mut()));
    if !hw.is_null() && IsWindow(hw) != 0 { InvalidateRect(hw, null(), 0); }
}

fn depth_of(hw: HWND) -> Option<usize> { POOL.with_borrow(|p| p.iter().position(|&h| h == hw)) }

unsafe extern "system" fn cascade_proc(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => { if let Some(d) = depth_of(hw) { paint_cascade_level(hw, d); } 0 }
        WM_MOUSEMOVE => { if let Some(d) = depth_of(hw) { on_cascade_move(hw, d, lp); } 0 }
        WM_MOUSELEAVE => {
            if let Some(d) = depth_of(hw) && STATE.with_borrow_mut(|st| st.level_mut(d).is_some_and(|l| l.hovered.take().is_some())) { repaint_level(d); }
            0
        }
        WM_LBUTTONUP => {
            if let Some(d) = depth_of(hw) && let Some(sel) = STATE.with_borrow(|st| st.levels().get(d).and_then(|l| l.hovered)) { activate_item(d, sel); }
            0
        }
        WM_MOUSEWHEEL => {
            if let Some(d) = depth_of(hw) {
                let (delta, total, item_h) = ((wp >> 16) as i16, LEVEL_ITEMS.with_borrow(|li| li.get(d).map_or(0, Vec::len)), sc(ITEM_H_DIP).max(18));
                let changed = STATE.with_borrow_mut(|st| {
                    let Some(l) = st.level_mut(d) else { return false };
                    if !l.needs_scroll { return false; }
                    let vis = ((l.rect.height() - sc(PAD_DIP) * 2) / item_h).max(1) as usize;
                    let next = if delta > 0 { l.scroll_offset.saturating_sub(3) } else { (l.scroll_offset + 3).min(total.saturating_sub(vis)) };
                    if next == l.scroll_offset { return false; }
                    l.scroll_offset = next;
                    true
                });
                if changed { repaint_level(d); }
            }
            0
        }
        _ => DefWindowProcW(hw, msg, wp, lp),
    }
}

unsafe fn on_cascade_move(hw: HWND, depth: usize, lp: LPARAM) {
    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hw, dwHoverTime: 0 };
    TrackMouseEvent(&mut track);
    // Once inside the cascade popup, cancel any pending root close timer and clear the root safe triangle
    // so moving back to another item on the root Start menu closes the cascade immediately.
    cancel_timer(ROOT_HW.get());
    STATE.with_borrow_mut(|st| st.set_root_triangle(None));
    let y = ((lp >> 16) & 0xFFFF) as u16 as i16 as i32;
    let mut pt = POINT { x: (lp & 0xFFFF) as u16 as i16 as i32, y };
    ClientToScreen(hw, &mut pt);
    let (phys, now) = (PhysPoint { x: pt.x, y: pt.y }, now_ms());
    if STATE.with_borrow(|st| st.depth() > depth + 1 && st.should_delay_sibling(phys, now)) { return; }
    let (item_h, pad) = (sc(ITEM_H_DIP).max(18), sc(PAD_DIP));
    let (scroll, prev_hover, prev_depth) = STATE.with_borrow(|st| { let l = st.levels().get(depth); (l.map_or(0, |x| x.scroll_offset), l.and_then(|x| x.hovered), st.depth()) });
    let total = LEVEL_ITEMS.with_borrow(|li| li.get(depth).map_or(0, Vec::len));
    let idx = ((y - pad) / item_h).max(0) as usize + scroll;
    let next_hover = (idx < total).then_some(idx);
    let is_folder = next_hover.is_some_and(|i| LEVEL_ITEMS.with_borrow(|li| li.get(depth).and_then(|v| v.get(i)).is_some_and(|n| matches!(n, CascadeNode::Folder { .. }))));
    let next_depth = if is_folder { prev_depth.max(depth + 2) } else { (depth + 1).min(prev_depth) };
    if !should_repaint_cascade(prev_hover, next_hover, prev_depth, next_depth) { return; }
    STATE.with_borrow_mut(|st| { if let Some(l) = st.level_mut(depth) { l.hovered = next_hover; } });
    repaint_level(depth);
    if let Some(i) = next_hover && is_folder {
        open_child_from_level(depth, i);
        if let Some(child_lvl) = STATE.with_borrow(|st| st.levels().get(depth + 1).copied()) {
            let tri = SafeTriangle::from_policy(phys, child_lvl.rect, child_lvl.open_left, now, &i18n::style::resolved_bar().motion);
            STATE.with_borrow_mut(|st| st.set_triangle(Some(tri)));
        }
    } else if prev_depth > depth + 1 {
        STATE.with_borrow_mut(|st| st.close_from(depth + 1));
        hide_from(depth + 1);
    }
}

unsafe fn paint_cascade_level(hw: HWND, depth: usize) {
    let (mut ps, mut cr): (PAINTSTRUCT, RECT) = (zeroed(), zeroed());
    let wdc = BeginPaint(hw, &mut ps);
    GetClientRect(hw, &mut cr);
    let (w, h) = (cr.right - cr.left, cr.bottom - cr.top);
    if w <= 0 || h <= 0 { EndPaint(hw, &ps); return; }
    let (mem_dc, bmp) = (CreateCompatibleDC(wdc), CreateCompatibleBitmap(wdc, w, h));
    if !mem_dc.is_null() && !bmp.is_null() {
        let old_bmp = SelectObject(mem_dc, bmp);
        paint_cascade_contents(mem_dc, cr, depth);
        BitBlt(wdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
    }
    if !bmp.is_null() { DeleteObject(bmp); }
    if !mem_dc.is_null() { DeleteDC(mem_dc); }
    EndPaint(hw, &ps);
}

unsafe fn paint_cascade_contents(dc: HDC, cr: RECT, depth: usize) {
    let r = i18n::style::resolved_bar();
    let ext = &r.extended_palette;
    let bg = if r.light { rgb(255, 255, 255) } else { ext.window_client.to_colorref().raw() };
    let fg = if r.light { rgb(0x1E, 0x1E, 0x1E) } else { ext.text_primary.to_colorref().raw() };
    let sel_bg = if r.light { rgb(0x31, 0x6A, 0xC5) } else { ext.accent_ramp.base.to_colorref().raw() };
    fill(dc, cr, ext.stroke_default.to_colorref().raw(), 0);
    fill(dc, inset(cr, 1), bg, 0);

    let (hovered, scroll) = STATE.with_borrow(|st| st.levels().get(depth).map_or((None, 0), |l| (l.hovered, l.scroll_offset)));
    let (item_h, pad, px) = (sc(ITEM_H_DIP).max(18), sc(PAD_DIP), sc(16));
    SetBkMode(dc, TRANSPARENT as i32);
    let f = CreateFontW(-sc(12), 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    let of = SelectObject(dc, f);
    LEVEL_ITEMS.with_borrow(|li| {
        let Some(items) = li.get(depth) else { return };
        for (vis_i, (idx, node)) in items.iter().enumerate().skip(scroll).enumerate() {
            let top = pad + vis_i as i32 * item_h;
            if top + item_h > cr.bottom - pad { break; }
            let rc = RECT { left: pad, top, right: cr.right - pad, bottom: top + item_h };
            let hi = hovered == Some(idx);
            if hi { fill(dc, rc, sel_bg, 0); }
            let tc = if hi { rgb(255, 255, 255) } else { fg };
            match node {
                CascadeNode::Folder { name, .. } => {
                    crate::fly::draw::classic_links::paint_link_icon(dc, RECT { left: rc.left + sc(4), top: rc.top, right: rc.left + sc(22), bottom: rc.bottom }, 0, tc);
                    text(dc, name, RECT { left: rc.left + sc(24), top: rc.top, right: rc.right - sc(18), bottom: rc.bottom }, tc, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
                    crate::fly::draw::classic_links::paint_right_triangle(dc, RECT { left: rc.right - sc(16), top: rc.top, right: rc.right - sc(4), bottom: rc.bottom }, tc);
                }
                CascadeNode::App { name, path } => {
                    draw_icon(dc, cached_icon(&wide(path), px), (rc.left + sc(4)) as f32, (rc.top + (item_h - px) / 2) as f32, px as f32, 0.0);
                    text(dc, name, RECT { left: rc.left + sc(24), top: rc.top, right: rc.right - sc(6), bottom: rc.bottom }, tc, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
                }
            }
        }
    });
    SelectObject(dc, of);
    DeleteObject(f);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_programs_popup_anchors_to_button_right_edge() {
        let btn = PhysRect { left: 10, top: 790, right: 208, bottom: 822 };
        let (popup, _) = place_cascade_popup(btn, (216, 200), PhysRect { left: 0, top: 0, right: 1920, bottom: 1040 }, false);
        assert_eq!(popup.left, btn.right - 2, "cascade popup must open right beside the All Programs button like Windows XP");
    }

    #[test]
    fn should_repaint_cascade_only_when_hover_or_depth_changes() {
        assert!(!should_repaint_cascade(None, None, 1, 1));
        assert!(!should_repaint_cascade(Some(3), Some(3), 2, 2));
        assert!(should_repaint_cascade(Some(3), Some(4), 2, 2));
        assert!(should_repaint_cascade(None, Some(0), 1, 1));
        assert!(should_repaint_cascade(Some(0), None, 1, 1));
        assert!(should_repaint_cascade(Some(2), Some(2), 1, 2));
        assert!(should_repaint_cascade(Some(2), Some(2), 2, 1));
    }
}
