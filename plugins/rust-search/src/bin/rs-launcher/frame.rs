//! DWM frame styling, Windows 10 rounded regions, per-monitor DPI updates, and anti-aliased GDI+ shapes.
use crate::*;

/// Companion popup corner radius in DIPs, matching Windows 11 `DWMWCP_ROUND`.
const POPUP_RADIUS_DIP: i32 = 8;

/// Corner ellipse diameter in physical pixels for the Windows 10 region fallback and matching GDI+ outline.
pub(crate) fn corner_diameter_px(radius_dip: i32, scale: f32) -> i32 {
    (radius_dip as f32 * 2.0 * scale).round().max(2.0) as i32
}

/// Updates region fallback state on a style change and reports whether `SetWindowRgn(h, NULL, 1)` must run.
pub(crate) fn plan_style_region_change(round_with_region: &mut bool, last_rgn: &mut Option<(i32, i32, i32)>, region: bool, square: bool) -> bool {
    *round_with_region = region;
    if region {
        false
    } else {
        last_rgn.take().is_some() || square
    }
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
pub(crate) unsafe fn sync_card_region(h: HWND, w: i32, hgt: i32) {
    let target = st(|s| (s.round_with_region && w > 0 && hgt > 0).then_some((w, hgt, corner_diameter_px(RADIUS, s.scale))));
    if st(|s| s.last_rgn == target) {
        return;
    }
    match target {
        Some((rw, rh, d)) => {
            let hrgn = CreateRoundRectRgn(0, 0, rw + 1, rh + 1, d, d);
            if hrgn.is_null() {
                st(|s| s.last_rgn = None);
                return;
            }
            if SetWindowRgn(h, hrgn, 1) == 0 {
                DeleteObject(hrgn as _);
                st(|s| s.last_rgn = None);
            } else {
                st(|s| s.last_rgn = target);
            }
        }
        None => {
            SetWindowRgn(h, null_mut(), 1);
            st(|s| s.last_rgn = None);
        }
    }
}

/// Sets dark title bar and DWM corner/border attributes, falling back to a rounded `SetWindowRgn` on Windows 10.
pub(crate) unsafe fn apply_popup_frame(h: HWND, scale: f32) {
    if scale <= 0.0 {
        return;
    }
    let (fallback, _) = apply_dwm_frame(h, c_border());
    if fallback {
        if IsIconic(h) != 0 {
            return; // minimized: keep any existing region intact; WM_SIZE(SIZE_RESTORED) re-applies on restore
        }
        let mut wr: RECT = zeroed();
        if GetWindowRect(h, &mut wr) != 0 {
            let (w, hgt) = (wr.right - wr.left, wr.bottom - wr.top);
            if w > 0 && hgt > 0 {
                let d = corner_diameter_px(POPUP_RADIUS_DIP, scale);
                let hrgn = CreateRoundRectRgn(0, 0, w + 1, hgt + 1, d, d);
                if !hrgn.is_null() && SetWindowRgn(h, hrgn, 1) == 0 {
                    DeleteObject(hrgn as _);
                }
            }
        }
    } else {
        let mut rgn_box: RECT = zeroed();
        if GetWindowRgnBox(h, &mut rgn_box) != 0 {
            SetWindowRgn(h, null_mut(), 1);
        }
    }
}

/// Resizes and repositions a fixed-size popup window on `WM_DPICHANGED`, returning the fitted scale factor.
pub(crate) unsafe fn apply_dpi_change(h: HWND, wp: WPARAM, lp: LPARAM, logical: (i32, i32)) -> f32 {
    let raw = winrust_common::dpi::scale_from_dpi((wp & 0xffff) as u32);
    let sug = (lp != 0).then(|| *(lp as *const RECT));
    let mon = match &sug {
        Some(r) => MonitorFromRect(r, MONITOR_DEFAULTTONEAREST),
        None => MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST),
    };
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let has_wa = !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0;
    // Intentionally fit and clamp to the target work area rather than blindly applying `sug` so fixed-size popups
    // never overflow smaller high-DPI monitors or oscillate across monitor boundaries.
    let sc = if has_wa { store_scroll::fit(raw, logical, &mi.rcWork) } else { raw };
    let (mut w, mut hgt) = ((logical.0 as f32 * sc) as i32, (logical.1 as f32 * sc) as i32);
    if has_wa {
        w = w.min(mi.rcWork.right - mi.rcWork.left);
        hgt = hgt.min(mi.rcWork.bottom - mi.rcWork.top);
    }
    if IsIconic(h) != 0 {
        let mut pl: WINDOWPLACEMENT = zeroed();
        pl.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(h, &mut pl) != 0 {
            pl.rcNormalPosition.right = pl.rcNormalPosition.left + w;
            pl.rcNormalPosition.bottom = pl.rcNormalPosition.top + hgt;
            SetWindowPlacement(h, &pl);
        }
        return sc;
    }
    let (mut x, mut y) = match sug {
        Some(r) => (r.left, r.top),
        None => {
            let mut wr: RECT = zeroed();
            GetWindowRect(h, &mut wr);
            (wr.left, wr.top)
        }
    };
    if has_wa {
        let wa = mi.rcWork;
        x = x.clamp(wa.left, (wa.right - w).max(wa.left));
        y = y.clamp(wa.top, (wa.bottom - hgt).max(wa.top));
    }
    SetWindowPos(h, null_mut(), x, y, w, hgt, SWP_NOZORDER | SWP_NOACTIVATE);
    sc
}

/// Reloads style broadcast state on the main search card.
pub(crate) unsafe fn on_style_change(h: HWND) {
    winrust_common::style::reload();
    SetWindowTextW(h, wide(launcher_title()).as_ptr());
    apply_style(h);
    InvalidateRect(h, null(), 0);
}

/// Updates main card scale, placement, fonts, and layout on `WM_DPICHANGED`.
pub(crate) unsafe fn on_card_dpi_change(h: HWND, wp: WPARAM) {
    let scale = winrust_common::dpi::scale_from_dpi((wp & 0xffff) as u32);
    if (scale - st(|s| s.scale)).abs() > 0.001 {
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let has_wa = !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0;
        st(|s| {
            s.scale = scale;
            if has_wa {
                (s.x, s.y) = s.card_position(mi.rcWork);
            }
            s.th = target_height(s);
        });
        apply_style(h);
        start_anim(h);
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
    fn style_region_transitions_clear_cache_across_square_and_dwm_switches() {
        let mut round_with_region = true;
        let mut last_rgn = Some((1870, 900, corner_diameter_px(RADIUS, 2.75)));

        // Win10 Rounded -> Square must clear last_rgn (never short-circuit) and request OS region clear.
        assert!(plan_style_region_change(&mut round_with_region, &mut last_rgn, false, true));
        assert!(!round_with_region);
        assert_eq!(last_rgn, None);

        // Square -> Win10 Rounded leaves last_rgn == None so the next sync applies the region even at identical size.
        assert!(!plan_style_region_change(&mut round_with_region, &mut last_rgn, true, false));
        assert!(round_with_region);
        assert_eq!(last_rgn, None);

        // When fallback turns off while !square, last_rgn still clears and requests an OS region clear.
        last_rgn = Some((1870, 900, corner_diameter_px(RADIUS, 2.75)));
        assert!(plan_style_region_change(&mut round_with_region, &mut last_rgn, false, false));
        assert!(!round_with_region);
        assert_eq!(last_rgn, None);

        // Already clear while !square emits no redundant SetWindowRgn call.
        assert!(!plan_style_region_change(&mut round_with_region, &mut last_rgn, false, false));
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
