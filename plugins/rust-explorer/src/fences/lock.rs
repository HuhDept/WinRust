use super::*;

/// Client rectangle of the always-visible title-bar lock button on the right edge of a fence.
pub(crate) fn lock_button_rect(client_w: i32) -> RECT {
    let w = sc(22);
    let right = client_w - sc(TITLE_INSET);
    RECT { left: (right - w).max(0), top: sc(5), right, bottom: title_h() - sc(5) }
}

pub(crate) fn is_fence_locked(i: usize) -> bool {
    FENCES.lock().ok().is_some_and(|f| f.get(i).is_some_and(|f| f.locked))
}

pub(crate) unsafe fn toggle_fence_lock(h: HWND, i: usize) {
    if let Ok(mut f) = FENCES.lock()
        && let Some(f) = f.get_mut(i) { f.locked = !f.locked; }
    save();
    unsafe { InvalidateRect(h, ptr::null(), 0); }
}

pub(crate) unsafe fn start_fence_move(h: HWND, pt: POINT) {
    unsafe {
        let mut sp = pt; ClientToScreen(h, &mut sp);
        let mut origin = POINT { x: 0, y: 0 }; ClientToScreen(h, &mut origin);
        *TRACK.lock().unwrap_or_else(|e| e.into_inner()) = Some((h as isize, 0, sp.x, sp.y, origin.x, origin.y, 0));
        SetCapture(h);
    }
}

/// Left press on blank fence body: moves the fence when unlocked, or starts marquee selection when locked.
pub(crate) unsafe fn handle_blank_body_down(h: HWND, i: usize, pt: POINT, lp: LPARAM) {
    clear_selections();
    unsafe {
        if !is_fence_locked(i) {
            start_fence_move(h, pt);
            trace(&format!("fence{i} down background -> move start ({},{})", pt.x, pt.y));
        } else {
            let start = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            *MARQUEE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Marquee { fence: i, start, current: start });
            SetCapture(h);
            trace(&format!("fence{i} down background -> marquee start ({},{})", start.x, start.y));
        }
        InvalidateRect(h, ptr::null(), 0);
    }
}

/// Draws the lock glyph at the right end of the title bar when the tabs leave room for it.
pub(crate) unsafe fn paint_lock_button(surf: &mut Surface, body_a: u8, c: &Colors, f: &Fence, wd: i32, tab_right: i32) {
    unsafe {
        let lock_rc = lock_button_rect(wd);
        if lock_rc.left <= tab_right + sc(2) { return; }
        let (lw, lh) = ((lock_rc.right - lock_rc.left).max(1), (lock_rc.bottom - lock_rc.top).max(1));
        let Some(sc_) = Scratch::new(lw + sc(2), lh + sc(2)) else { return };
        let tr = RECT { left: sc(1), top: sc(1), right: lw + sc(1), bottom: lh + sc(1) };
        let glyph = if f.locked { "\u{E72E}" } else { "\u{E785}" };
        // The primary text colour (not dim) and the same opposite-shade halo as labels keep the control legible on
        // translucent fences over any wallpaper.
        let col = if f.locked { c.accent } else { c.text };
        if draw_mdl2_glyph_native(sc_.dc, glyph, tr, col) {
            let (sw, sh) = (lw + sc(2), lh + sc(2));
            let px = sc_.pixels();
            drop(sc_);
            let (sx, sy) = (lock_rc.left - sc(1), lock_rc.top - sc(1));
            if fence_text_shadow(body_a) {
                let shadow = text_shadow_pixels(&px, luminance(col) >= 0.5);
                let step = sc(1).max(1);
                for (dx, dy) in [(-step, -step), (0, -step), (step, -step), (-step, 0), (step, 0), (-step, step), (0, step), (step, step)] {
                    surf.over_premultiplied(&shadow, sw, sh, sx + dx, sy + dy);
                }
            }
            surf.over_premultiplied(&px, sw, sh, sx, sy);
        }
    }
}
