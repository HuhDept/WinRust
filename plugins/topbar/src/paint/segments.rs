//! Clip horizontal bars into content-sized islands; gaps also pass mouse input through.
use super::*;

thread_local! {
    static SHAPES: RefCell<HashMap<usize, u64>> = RefCell::new(HashMap::new());
}

pub(crate) fn reset(hwnd: HWND) { SHAPES.with_borrow_mut(|s| s.remove(&(hwnd as usize))); }

/// Restore the full window when a secondary bar leaves segmented mode.
pub(crate) unsafe fn clear(hwnd: HWND) {
    if SHAPES.with_borrow(|s| s.contains_key(&(hwnd as usize))) && SetWindowRgn(hwnd, null_mut(), 1) != 0 { reset(hwnd); }
}

/// Expand occupied intervals, then join islands whose padding would leave a tiny gap.
fn spans(mut slots: Vec<(i32, i32)>, width: i32, pad: i32, gap: i32) -> Vec<(i32, i32)> {
    slots.retain(|&(a, b)| a < b);
    slots.sort_unstable();
    let mut out: Vec<(i32, i32)> = Vec::new();
    for (a, b) in slots {
        let (a, b) = ((a - pad).max(0), (b + pad).min(width));
        if a >= b { continue; }
        if let Some(last) = out.last_mut().filter(|last| a <= last.1 + gap) {
            last.1 = last.1.max(b);
        } else { out.push((a, b)); }
    }
    out
}

/// Match the painter's constrained drag position, including the full width of labeled buttons.
fn drag_span(pointer: i32, grab: i32, left: i32, right: i32, slot: i32, width: i32) -> (i32, i32) {
    let x = (pointer - grab).clamp(left, (right - slot).max(left));
    (x, x + width)
}

unsafe fn region_of(spans: &[(i32, i32)], height: i32, radius: i32) -> windows_sys::Win32::Graphics::Gdi::HRGN {
    let region = CreateRectRgn(0, 0, 0, 0);
    if region.is_null() { return region; }
    for &(a, b) in spans {
        let part = CreateRoundRectRgn(a, 0, b + 1, height + 1, radius, radius);
        if part.is_null() { DeleteObject(region); return null_mut(); }
        let ok = CombineRgn(region, region, part, RGN_OR) != 0;
        DeleteObject(part);
        if !ok { DeleteObject(region); return null_mut(); }
    }
    region
}

pub(super) unsafe fn apply(hwnd: HWND, cr: RECT) {
    if opt(Opt::Segments) == 0 || vert() || mac_dock() { clear(hwnd); return; }
    let l = layout(cr.right);
    let left = crate::buttons::tray_side::enabled();
    let mut slots = vec![if left { (0, l.apps.1.max(l.wid.1)) } else { (l.apps.0.min(l.wid.0), cr.right) }];
    if left && soda_music::width(cr.right) > 0 { slots.push((cr.right - soda_music::width(cr.right), cr.right)); }
    if gear_on_bar() { slots.push((l.gear_x, l.gear_x + sc(GEAR_X.1))); }
    for &key in lead_keys() {
        if let Some(x) = l.lead_pos(key) { slots.push((x, x + l.bw)); }
    }
    for i in 0..primary_n() as i32 {
        slots.push((l.btn_pos(i), l.btn_pos(i) + l.btn_width(i)));
    }
    // Keep gliding buttons and a dragged button inside the islands until they settle.
    BTNS.with_borrow(|btns| SLIDE.with_borrow(|v| {
        for (i, btn) in btns.iter().take(primary_n()).enumerate().skip(1) {
            if let Some(key) = key_for_button(btn)
                && let Some((_, x)) = v.iter().find(|(k, _)| *k == key) {
                slots.push((x.round() as i32, x.round() as i32 + l.btn_width(i as i32)));
            }
        }
    }));
    BUTTON_DRAG.with_borrow(|d| {
        if let Some(d) = d.as_ref().filter(|d| d.moved) {
            let width = BTNS.with_borrow(|btns| btns.iter().take(primary_n()).enumerate()
                .find(|(_, btn)| key_for_button(btn).as_ref() == Some(&d.button))
                .map_or(l.bw, |(i, _)| l.btn_width(i as i32)));
            slots.push(drag_span(d.cur_x, d.grab, l.x0, crate::buttons::tray_side::row_limit(&l, cr.right), l.bw, width));
        }
    });
    apply_to(hwnd, cr, slots);
}

/// Occupied client intervals, supplied by each bar's own layout at its monitor's DPI.
pub(crate) unsafe fn apply_to(hwnd: HWND, cr: RECT, slots: Vec<(i32, i32)>) {
    let spans = spans(slots, cr.right, sc(3), sc(8));
    let radius = sc(16).min(cr.bottom);
    let key = key_of((cr.right, cr.bottom, radius, &spans));
    if SHAPES.with_borrow(|s| s.get(&(hwnd as usize)) == Some(&key)) { return; }
    let region = region_of(&spans, cr.bottom, radius);
    if region.is_null() { return; }
    // BeginPaint's DC was clipped to the old region. Invalidate newly exposed pixels as well.
    if SetWindowRgn(hwnd, region, 1) != 0 {
        SHAPES.with_borrow_mut(|s| s.insert(hwnd as usize, key));
    } else { DeleteObject(region); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::{DeleteObject, GetWindowRgn, PtInRegion};

    #[test]
    fn separate_groups_keep_real_gaps() {
        assert_eq!(spans(vec![(500, 600), (10, 50), (54, 94), (900, 1000)], 1000, 3, 8),
            vec![(7, 97), (497, 603), (897, 1000)]);
    }

    #[test]
    fn crowded_groups_merge_and_stay_on_screen() {
        assert_eq!(spans(vec![(-5, 50), (60, 200), (205, 310)], 300, 3, 8), vec![(0, 300)]);
        assert!(spans(vec![(10, 10), (400, 450)], 300, 3, 8).is_empty());
    }

    #[test]
    fn dragged_labels_keep_their_width_at_both_limits() {
        assert_eq!(drag_span(-100, 10, 20, 500, 40, 180), (20, 200));
        assert_eq!(drag_span(800, 10, 20, 500, 40, 180), (460, 640));
        assert_eq!(drag_span(300, 10, 20, 500, 40, 180), (290, 470));
    }

    #[test]
    fn windows_region_keeps_content_and_excludes_gaps_at_each_scale() {
        for scale in [1, 2, 3] {
            unsafe {
                let region = region_of(&[(10 * scale, 100 * scale), (200 * scale, 300 * scale)], 48 * scale, 16 * scale);
                assert!(!region.is_null());
                let inside = |x, y| PtInRegion(region, x * scale, y * scale) != 0;
                let checks = [inside(50, 24), inside(250, 24), !inside(150, 24), !inside(0, 24), !inside(10, 0)];
                DeleteObject(region);
                assert!(checks.into_iter().all(|ok| ok));
            }
        }
    }

    #[test]
    fn monitor_regions_update_and_clear_independently() {
        struct Window(HWND);
        impl Drop for Window {
            fn drop(&mut self) { unsafe { reset(self.0); DestroyWindow(self.0); } }
        }
        struct Scale(f32);
        impl Drop for Scale { fn drop(&mut self) { SCALE.set(self.0); } }
        unsafe fn window(w: i32, h: i32) -> Window {
            let window = Window(CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, w, h,
                null_mut(), null_mut(), GetModuleHandleW(null()), null()));
            assert!(!window.0.is_null());
            window
        }
        unsafe fn inside(hwnd: HWND, x: i32, y: i32) -> bool {
            let region = CreateRectRgn(0, 0, 0, 0);
            assert!(!region.is_null());
            let kind = GetWindowRgn(hwnd, region);
            let yes = PtInRegion(region, x, y) != 0;
            DeleteObject(region);
            assert_ne!(kind, 0);
            yes
        }
        unsafe {
            // Hidden ordinary windows exercise real clipping without creating taskbars or touching work areas.
            let _scale = Scale(SCALE.get());
            let (a, b) = (window(1000, 48), window(1500, 72));
            let ca = RECT { right: 1000, bottom: 48, ..zeroed() };
            let cb = RECT { right: 1500, bottom: 72, ..zeroed() };
            SCALE.set(1.0);
            apply_to(a.0, ca, vec![(10, 100), (800, 1000)]);
            SCALE.set(1.5);
            apply_to(b.0, cb, vec![(150, 300), (1200, 1500)]);
            assert!(inside(a.0, 50, 24) && !inside(a.0, 500, 24));
            assert!(inside(b.0, 200, 36) && !inside(b.0, 750, 36));
            SCALE.set(1.0);
            apply_to(a.0, ca, vec![(300, 500)]);
            assert!(!inside(a.0, 50, 24) && inside(a.0, 400, 24));
            assert!(inside(b.0, 200, 36) && !inside(b.0, 750, 36));
            clear(a.0);
            assert!(!SHAPES.with_borrow(|s| s.contains_key(&(a.0 as usize))));
            assert!(inside(b.0, 200, 36));
            let region = CreateRectRgn(0, 0, 0, 0);
            assert!(!region.is_null());
            let kind = GetWindowRgn(a.0, region);
            DeleteObject(region);
            assert_eq!(kind, 0, "disabling segments restores the full window");
            clear(b.0);
        }
    }
}
