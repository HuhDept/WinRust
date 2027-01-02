use super::*;

/// Live rubber-band update while the fence holds capture. Replaces the selection with the items touched by the current
/// rectangle (or none while the rectangle has no area), and repaints the fence to move the outline and highlights.
pub(crate) unsafe fn update_marquee_move(h: HWND, i: usize, lp: LPARAM) -> bool {
    let pt = mouse_point(lp);
    let current = {
        let mut g = MARQUEE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(m) = g.as_mut() else { return false };
        if m.fence != i { return false; }
        m.current = pt;
        *m
    };
    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetClientRect(h, &mut rc) };
    if let Ok(mut fences) = FENCES.lock()
        && let Some(f) = fences.get_mut(i) {
            let hits = match f.sheets.get(f.active) {
                Some(sh) => marquee_hits(sh, rc.right, current.start, current.current),
                None => vec![],
            };
            let mut sel = f.sel.borrow_mut();
            sel.items = hits;
            sel.anchor = None;
        }
    // Repaint on every move: the outline follows the pointer even while it is between or outside item cells.
    unsafe { InvalidateRect(h, ptr::null(), 0) };
    true
}

/// The topmost fence under a screen point, or None on the bare desktop.
pub(crate) fn fence_under(screen: POINT) -> Option<usize> {
    let fences = FENCES.lock().ok()?;
    for (k, f) in fences.iter().enumerate().rev() {
        let hw = f.hwnd.get();
        if hw == 0 { continue; }
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetWindowRect(hw as *mut _, &mut rc); }
        if screen.x >= rc.left && screen.x < rc.right && screen.y >= rc.top && screen.y < rc.bottom { return Some(k); }
    }
    None
}

/// Where a dragged selection would land if released at `client` over this same fence, or None when the pointer is
/// outside it, over its title/blank without an item index, or over one of the dragged items (no-op).
pub(crate) fn item_reorder_target(i: usize, client: POINT, screen: POINT) -> Option<usize> {
    if fence_under(screen) != Some(i) { return None; }
    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetClientRect(FENCES.lock().ok()?.get(i)?.hwnd.get() as *mut _, &mut rc) };
    let fences = FENCES.lock().ok()?;
    let f = fences.get(i)?;
    let sh = f.sheets.get(f.active)?;
    if rc.right <= 0 || rc.bottom <= 0 { return None; }
    let target = item_drop_index(sh, rc.right, client, sh.items.len())?;
    let selected = f.sel.borrow();
    (!selected.items.is_empty() && !selected.items.contains(&target)).then_some(target)
}

/// Applies a manual drag inside the active sheet: moves the selected icons as a group to unselected destination
/// `target`, keeps those icons selected at their new indices, saves the order, and repaints. True when moved.
pub(crate) fn reorder_items_at(h: HWND, i: usize, target: usize) -> bool {
    let moved = FENCES.lock().ok().and_then(|mut fences| {
        let f = fences.get_mut(i)?;
        let active = f.active;
        let selected = f.sel.borrow().items.clone();
        let sh = f.sheets.get_mut(active)?;
        let new_sel = reorder_selected_items(&mut sh.items, &selected, target)?;
        sh.sort = None;
        let mut sel = f.sel.borrow_mut();
        sel.items = new_sel.clone();
        sel.anchor = new_sel.first().copied();
        Some((selected, new_sel))
    });
    let Some((old, new_sel)) = moved else { return false };
    save();
    unsafe { InvalidateRect(h, ptr::null(), 0); }
    trace(&format!("items fence{i} moved {old:?} -> {new_sel:?}"));
    true
}

/// The sheet tab under a screen point that can receive items dragged from `src_f`: any other sheet tab in the same
/// fence, or any sheet tab in another fence. Returns None when occluded by another window or over the active source tab.
pub(crate) fn item_tab_target(src_f: usize, screen: POINT) -> Option<(usize, usize)> {
    let k = fence_under(screen)?;
    let hit = unsafe { GetAncestor(WindowFromPoint(screen), GA_ROOT) };
    let (hwnd, active, widths, w) = FENCES.lock().ok().and_then(|v| {
        let f = v.get(k)?;
        let hw = f.hwnd.get();
        if hw == 0 { return None; }
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetClientRect(hw as *mut _, &mut rc) };
        let w = rc.right - rc.left;
        Some((hw, f.active, tab_widths(&f.sheets, w), w))
    })?;
    if hit.is_null() || hwnd != hit as isize || w <= 0 { return None; }
    let mut pt = screen;
    unsafe { ScreenToClient(hwnd as *mut _, &mut pt) };
    let sheet = tab_at(pt, &widths)?;
    (k != src_f || sheet != active).then_some((k, sheet))
}

/// A left-move while an item press is captured: until the system drag threshold it is still a click; after it the
/// whole selection can be dropped on an unselected cell of this sheet to change its order, on another sheet tab to
/// move/copy items there, or dragged to bare desktop to release membership. The target cell gets an accent preview;
/// dragged icons keep their dimmed selected highlight.
pub(crate) unsafe fn update_item_drag_move(h: HWND, i: usize, lp: LPARAM) -> bool {
    let pt = mouse_point(lp);
    let mut sp = pt;
    unsafe { ClientToScreen(h, &mut sp) };
    let (started, dragging) = {
        let mut g = ITEM_DRAG.lock().unwrap_or_else(|e| e.into_inner());
        let Some(d) = g.as_mut() else { return false };
        if d.fence != i { return false; }
        if !d.dragging {
            let (tx, ty) = unsafe { (GetSystemMetrics(SM_CXDRAG).max(sc(4)), GetSystemMetrics(SM_CYDRAG).max(sc(4))) };
            if !drag_passed(sp.x - d.start_x, sp.y - d.start_y, tx, ty) { return true; }
            d.dragging = true;
            (true, true)
        } else { (false, true) }
    };
    let target = if dragging { item_reorder_target(i, pt, sp) } else { None };
    let tab_target = if dragging { item_tab_target(i, sp) } else { None };
    let (changed, prev_tab) = {
        let mut g = ITEM_DRAG.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(d) = g.as_mut() {
            let prev = d.tab_target;
            if d.target != target || d.tab_target != tab_target {
                d.target = target;
                d.tab_target = tab_target;
                (true, prev)
            } else { (false, prev) }
        } else { (false, None) }
    };
    if started { trace(&format!("items fence{i} drag started")); }
    if started || changed {
        invalidate_fence(i);
        for (f, _) in [prev_tab, tab_target].into_iter().flatten() {
            if f != i { invalidate_fence(f); }
        }
    }
    if changed { trace(&format!("items fence{i} reorder target {target:?} tab {tab_target:?}")); }
    unsafe { SetCursor(LoadCursorW(ptr::null_mut(), IDC_SIZEALL)); }
    true
}

/// Whether the top window at this screen point belongs to the open desktop (its icon list or desktop chrome), as
/// opposed to another application covering the wallpaper.
pub(crate) fn over_open_desktop(point: POINT) -> bool {
    let hit = unsafe { WindowFromPoint(point) };
    if hit.is_null() { return false; }
    let list = ST.with_borrow(|st| st.list);
    if list.is_null() { return false; }
    unsafe {
        let root = GetAncestor(hit, GA_ROOT);
        let desktop = GetAncestor(list as HWND, GA_ROOT);
        !root.is_null() && root == desktop
    }
}

/// Repaint even when the destination rejects the drop, to clear the drag highlight.
pub(crate) fn finish_item_drag(h: HWND, i: usize, drop: POINT) {
    invalidate_fence(i);
    transfer::drop_items(h, i, drop);
}

/// Rubber-band outline and translucent accent fill, drawn above icons and labels.
pub(crate) fn paint_marquee(surf: &mut Surface, body_a: u8, c: &Colors, m: Marquee) {
    let r = RECT { left: m.start.x.min(m.current.x), top: m.start.y.min(m.current.y), right: m.start.x.max(m.current.x), bottom: m.start.y.max(m.current.y) };
    if r.right <= r.left || r.bottom <= r.top { return; }
    let edge = sc(1).max(1);
    surf.fill_round(r, desk_icons::argb((body_a / 5).max(28), c.accent), 0);
    let stroke = desk_icons::argb(255, c.accent);
    surf.fill_round(RECT { right: r.right, bottom: r.top + edge, ..r }, stroke, 0);
    surf.fill_round(RECT { top: r.bottom - edge, ..r }, stroke, 0);
    surf.fill_round(RECT { right: r.left + edge, ..r }, stroke, 0);
    surf.fill_round(RECT { left: r.right - edge, ..r }, stroke, 0);
}
