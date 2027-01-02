//! DWM frame styling, Windows 10 rounded regions, per-monitor DPI updates, and anti-aliased GDI+ shapes.
use crate::*;

/// Corner ellipse diameter in physical pixels for the Windows 10 region fallback and matching GDI+ outline.
pub(crate) fn corner_diameter_px(radius_dip: i32, scale: f32) -> i32 {
    (radius_dip as f32 * 2.0 * scale).round().max(2.0) as i32
}

/// Updates region fallback mode on a style change and reports whether `SetWindowRgn(h, NULL, 1)` must run.
/// Caller clears `last_rgn` only after `SetWindowRgn` succeeds so a failed OS clear stays retryable.
pub(crate) fn plan_style_region_change(round_with_region: &mut bool, last_rgn: Option<(i32, i32, i32)>, region: bool, square: bool) -> bool {
    *round_with_region = region;
    !region && (last_rgn.is_some() || square)
}

/// Applies dark title bar and DWM corner/border attributes, returning `(use_region_fallback, square)`.
pub(crate) unsafe fn apply_dwm_frame(h: HWND, border: Rgb) -> (bool, bool) {
    let square = style().square();
    let (round, border) = (if square { 1i32 } else { 2i32 }, rgb(border) as i32);
    winrust_common::style::set_dark_title_bar(h, !style().light());
    let hr = DwmSetWindowAttribute(h, 33, &round as *const _ as _, 4);
    DwmSetWindowAttribute(h, 34, &border as *const _ as _, 4);
    (use_region_fallback(hr, square), square)
}

/// Synchronizes the search card's Windows 10 rounded region with `(w, hgt, scale)` without leaking or poisoning `last_rgn`.
pub(crate) unsafe fn sync_card_region(h: HWND, w: i32, hgt: i32, redraw: bool) {
    let target = st(|s| (s.round_with_region && w > 0 && hgt > 0).then_some((w, hgt, corner_diameter_px(RADIUS, s.scale))));
    if st(|s| s.last_rgn == target) {
        return;
    }
    let b_redraw = i32::from(redraw);
    match target {
        Some((rw, rh, d)) => {
            let hrgn = CreateRoundRectRgn(0, 0, rw + 1, rh + 1, d, d);
            if hrgn.is_null() {
                return;
            }
            if SetWindowRgn(h, hrgn, b_redraw) == 0 {
                DeleteObject(hrgn as _);
            } else {
                st(|s| s.last_rgn = target);
            }
        }
        None => {
            if SetWindowRgn(h, null_mut(), b_redraw) != 0 {
                st(|s| s.last_rgn = None);
            }
        }
    }
}

/// Reloads style broadcast state on the main search card.
pub(crate) unsafe fn on_style_change(h: HWND) {
    winrust_common::style::reload();
    SetWindowTextW(h, wide(launcher_title()).as_ptr());
    apply_style(h);
    InvalidateRect(h, null(), 0);
}

/// Updates main card scale, placement, pagination, fonts, and IME geometry on `WM_DPICHANGED`.
pub(crate) unsafe fn on_card_dpi_change(h: HWND, wp: WPARAM, lp: LPARAM) {
    let scale = winrust_common::dpi::scale_from_dpi((wp & 0xffff) as u32);
    if (scale - st(|s| s.scale)).abs() <= 0.001 {
        return;
    }
    let mon = if lp != 0 {
        MonitorFromRect(lp as *const RECT, MONITOR_DEFAULTTONEAREST)
    } else {
        MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
    };
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let has_wa = !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0;
    let visible = IsWindowVisible(h) != 0 && st(|s| s.ta > 0.0);
    let (x, y, w, hgt) = st(|s| {
        s.scale = scale;
        if has_wa {
            (s.x, s.y) = s.card_position(mi.rcWork);
        }
        s.menu = None;
        drives::reconcile_sel(s);
        s.th = target_height(s);
        if visible {
            s.height = s.th;
        }
        (s.x, s.y + s.slide as i32, (W as f32 * s.scale) as i32, s.height.round() as i32)
    });
    if visible {
        SetWindowPos(h, null_mut(), x, y, w, hgt, SWP_NOACTIVATE | SWP_NOZORDER);
    }
    apply_style(h);
    if visible {
        ime_follow(h);
        InvalidateRect(h, null(), 0);
    }
}

/// Anti-aliased GDI+ context with `PixelOffsetModeHalf` so integer rects align to pixel boundaries.
pub(crate) unsafe fn with_aa_graphics(dc: HDC, f: impl FnOnce(*mut GpGraphics)) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        f(g);
        GdipDeleteGraphics(g);
    }
}

pub(crate) unsafe fn round_rect_radius(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb) {
    if g.is_null() || w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.5); // zero-size arcs drop the path; clamp against narrow pills
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    let d = r * 2.0;
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut b: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(c), &mut b);
    GdipFillPath(g, b as *mut GpBrush, path);
    GdipDeleteBrush(b as *mut GpBrush);
    GdipDeletePath(path);
}

pub(crate) unsafe fn round_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb) {
    round_rect_radius(g, x, y, w, h, if style().square() { 0.5 } else { r }, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_diameter_rounds_at_fractional_dpi_scales() {
        assert_eq!(corner_diameter_px(RADIUS, 1.0), 28);
        assert_eq!(corner_diameter_px(RADIUS, 1.25), 35);
        assert_eq!(corner_diameter_px(RADIUS, 1.5), 42);
        assert_eq!(corner_diameter_px(RADIUS, 1.75), 49);
        assert_eq!(corner_diameter_px(RADIUS, 2.0), 56);
        assert_eq!(corner_diameter_px(RADIUS, 2.75), 77);
        assert_eq!(corner_diameter_px(POPUP_RADIUS_DIP, 1.0), 16);
        assert_eq!(corner_diameter_px(POPUP_RADIUS_DIP, 2.75), 44);
        assert_eq!(corner_diameter_px(RADIUS, 0.0), 2);
    }

    #[test]
    fn style_region_transitions_keep_cache_retryable_until_clear_succeeds() {
        let mut round_with_region = true;
        let cached = Some((1870, 900, corner_diameter_px(RADIUS, 2.75)));

        // Win10 Rounded -> Square requests OS region clear; caller retains cached value if OS clear fails.
        assert!(plan_style_region_change(&mut round_with_region, cached, false, true));
        assert!(!round_with_region);
        // Retry with cached still present still requests clear even when !square.
        assert!(plan_style_region_change(&mut round_with_region, cached, false, false));

        // Once OS clear succeeds (last_rgn = None), Square -> Win10 Rounded asks sync to apply region.
        assert!(!plan_style_region_change(&mut round_with_region, None, true, false));
        assert!(round_with_region);

        // Already clear while !square emits no redundant SetWindowRgn call.
        assert!(!plan_style_region_change(&mut round_with_region, None, false, false));
    }

    #[test]
    fn painted_card_outline_aligns_to_all_four_edges() {
        static GDIP: std::sync::Once = std::sync::Once::new();
        struct DcGuard(HDC);
        impl Drop for DcGuard {
            fn drop(&mut self) { unsafe { DeleteDC(self.0); } }
        }
        struct BmpGuard { dc: HDC, old: HGDIOBJ, bmp: HBITMAP }
        impl Drop for BmpGuard {
            fn drop(&mut self) {
                unsafe {
                    SelectObject(self.dc, self.old);
                    DeleteObject(self.bmp as _);
                }
            }
        }
        let (w, hgt) = (120i32, 80i32);
        let (bg, outline): (Rgb, Rgb) = ((20, 24, 30), (210, 160, 90));
        unsafe {
            GDIP.call_once(|| {
                let (mut token, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
                inp.GdiplusVersion = 1;
                assert_eq!(GdiplusStartup(&mut token, &inp, null_mut()), 0);
            });
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let _dc = DcGuard(dc);
            let mut bi: BITMAPINFO = zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -hgt;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bmp.is_null() && !bits.is_null());
            let old = SelectObject(dc, bmp as _);
            let _bmp = BmpGuard { dc, old, bmp };
            fill(dc, 0, 0, w, hgt, bg);
            GdiFlush();
            let r = corner_diameter_px(RADIUS, 2.75) as f32 * 0.5;
            with_aa_graphics(dc, |g| {
                round_rect_radius(g, 0., 0., w as f32, hgt as f32, r, outline);
                round_rect_radius(g, 1., 1., (w - 2) as f32, (hgt - 2) as f32, (r - 1.).max(1.), bg);
            });
            GdiFlush();

            let px = |x: i32, y: i32| -> Rgb {
                let v = *(bits as *const u32).add((y * w + x) as usize);
                (((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8)
            };
            // Straight outer edges (non-arc midpoints) are full 1 px outline on all four sides.
            assert_eq!(px(60, 0), outline, "top edge");
            assert_eq!(px(60, hgt - 1), outline, "bottom edge");
            assert_eq!(px(0, 40), outline, "left edge");
            assert_eq!(px(w - 1, 40), outline, "right edge");
            // Inner neighbors stay card background (no 2 px half-alpha smear on top/left).
            assert_eq!(px(60, 1), bg, "top inner");
            assert_eq!(px(60, hgt - 2), bg, "bottom inner");
            assert_eq!(px(1, 40), bg, "left inner");
            assert_eq!(px(w - 2, 40), bg, "right inner");
            // Corner outside the arc stays background.
            assert_eq!(px(0, 0), bg);
        }
    }
}
