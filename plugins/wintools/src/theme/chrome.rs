//! Custom Chrome, Chrome Lite, OS backdrop, and per-window DPI metrics cache for `wintools`.
//! Driven purely by `ResolvedTheme` capabilities with zero `Style::*` coupling.

use crate::gui::*;
use std::{cell::RefCell, collections::HashMap, ptr::{null, null_mut}};
use windows_sys::Win32::{Graphics::Gdi::*, UI::HiDpi::GetDpiForWindow};
use winrust_common::{
    chrome::{
        caption_btns::{CaptionButtonColors, CaptionButtonKind, CaptionClusterLayout, CaptionClusterStyle, HTCLIENT, HTNOWHERE, hit_test_caption},
        lite::{apply_chrome_lite, apply_chrome_lite_attrs, chrome_lite_attrs},
        nc_frame::{NcButtonTracking, handle_nc_activate, handle_nc_calc_size, handle_nc_lbutton_down, handle_nc_lbutton_up, handle_nc_mouse_leave, handle_nc_mouse_move, should_bypass_custom_chrome, track_nc_mouse_leave},
    },
    materials::{
        backdrop_os::{BackdropRequest, apply_os_backdrop, select_os_backdrop},
        render_passes::{LunaGradientParams, LunaVariant, sample_vertical_srgb},
    },
    style::{self, ChromeGlyph, ChromeKind, CornerMode, GlyphPrimitive, ResolvedTheme, build_chrome_glyph, color::{ColorRef, Rgba8}, effective_tier, era_variants::EraVariant, system_theme_context},
    ui_metrics::{DpiSnap, PhysPoint, PhysRect, WindowMetricsCache, WindowThemeState},
};

/// Pure resolved chrome specification for a `wintools` window (testable without Win32).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WintoolsChromeSpec {
    pub use_chrome_lite: bool,
    pub cluster_style: CaptionClusterStyle,
    pub active: bool,
    pub titlebar_bg: Rgba8,
    pub titlebar_fg: Rgba8,
    pub surface_bg: Rgba8,
    pub border_color: Rgba8,
    pub close_colors: CaptionButtonColors,
    pub backdrop_request: BackdropRequest,
}

pub(crate) const fn should_use_chrome_lite(r: &ResolvedTheme, is_secondary: bool) -> bool {
    should_bypass_custom_chrome(r.use_native_window_frame) || is_secondary
}

pub(crate) fn cluster_style_for(r: &ResolvedTheme) -> CaptionClusterStyle {
    match r.window_chrome {
        ChromeKind::Win98Bevel | ChromeKind::WinXpLuna => CaptionClusterStyle::XpJewels,
        ChromeKind::Win7Gloss => CaptionClusterStyle::Win7Capsule,
        ChromeKind::Modern if r.corners == CornerMode::Square && r.geometry.caption_btn_std_dip.0 == 26 => CaptionClusterStyle::Win8Flat,
        ChromeKind::Modern | ChromeKind::Glass => CaptionClusterStyle::Win1011Flat,
    }
}

pub(crate) fn backdrop_request_for(r: &ResolvedTheme) -> BackdropRequest {
    match r.window_chrome {
        ChromeKind::Win7Gloss if !matches!(r.era_variant, Some(EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic)) => BackdropRequest::AeroGlass,
        ChromeKind::Glass => BackdropRequest::Acrylic,
        ChromeKind::Modern if r.corners == CornerMode::Round && r.geometry.caption_btn_std_dip.0 == 46 => BackdropRequest::Mica,
        _ => BackdropRequest::None,
    }
}

pub(crate) fn resolve_chrome_spec(r: &ResolvedTheme, state: WindowThemeState, is_secondary: bool) -> WintoolsChromeSpec {
    let cluster_style = cluster_style_for(r);
    let p = &r.extended_palette;
    let (mut titlebar_bg, titlebar_fg) = if state.active { (p.titlebar_active_bg, p.titlebar_active_fg) } else { (p.titlebar_inactive_bg, p.titlebar_inactive_fg) };
    if cluster_style == CaptionClusterStyle::Win8Flat && !state.active
        && let Some(c) = style::read_accent_color_inactive()
    {
        titlebar_bg = c.to_rgba8();
    }
    WintoolsChromeSpec {
        use_chrome_lite: should_use_chrome_lite(r, is_secondary),
        cluster_style, active: state.active, titlebar_bg, titlebar_fg,
        surface_bg: if is_secondary { p.dialog_surface } else { p.window_client },
        border_color: p.stroke_default, close_colors: cluster_style.close_colors(p),
        backdrop_request: backdrop_request_for(r),
    }
}

struct WinChrome {
    state: WindowThemeState,
    tracking: NcButtonTracking,
    metrics: WindowMetricsCache,
    is_secondary: bool,
    in_sizemove: bool,
    theme_gen: u64,
}

thread_local! { static WINDOWS: RefCell<HashMap<isize, WinChrome>> = RefCell::new(HashMap::new()); }

fn detect_secondary(hwnd: HWND) -> bool {
    unsafe { !GetWindow(hwnd, GW_OWNER).is_null() || (GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_MAXIMIZEBOX) == 0 || !GetMenu(hwnd).is_null() }
}

fn ensure_entry(hwnd: HWND) {
    WINDOWS.with_borrow_mut(|m| {
        m.entry(hwnd as isize).or_insert_with(|| WinChrome {
            state: WindowThemeState::new(true, unsafe { IsZoomed(hwnd) != 0 }, unsafe { GetDpiForWindow(hwnd) }.max(96)),
            tracking: NcButtonTracking::default(), metrics: WindowMetricsCache::new(),
            is_secondary: detect_secondary(hwnd), in_sizemove: false, theme_gen: 1,
        });
    });
}

/// Returns the era surface background COLORREF (`dialog_surface` for secondary dialogs, `window_client` for main windows).
pub(super) fn surface_color(hwnd: HWND) -> u32 {
    let r = style::resolved();
    let secondary = WINDOWS.with_borrow(|m| m.get(&(hwnd as isize)).map(|e| e.is_secondary)).unwrap_or_else(|| detect_secondary(hwnd));
    (if secondary { r.extended_palette.dialog_surface } else { r.extended_palette.window_client }).to_colorref().raw()
}

/// Applies Chrome Lite / Custom Chrome DWM attributes and OS backdrop for `hwnd`.
pub(super) fn apply_frame(hwnd: HWND) {
    ensure_entry(hwnd);
    let r = style::resolved();
    let (state, secondary, in_sizemove) = WINDOWS.with_borrow_mut(|m| {
        let e = m.get_mut(&(hwnd as isize)).expect("entry");
        e.theme_gen = e.theme_gen.wrapping_add(1);
        e.metrics.invalidate();
        (e.state, e.is_secondary, e.in_sizemove)
    });
    let spec = resolve_chrome_spec(&r, state, secondary);
    let has_strip = unsafe { !GetPropW(hwnd, w("wr-strip").as_ptr()).is_null() };
    if has_strip || spec.use_chrome_lite {
        let mut attrs = chrome_lite_attrs(&r);
        attrs.caption_color = if has_strip { ColorRef::from_raw(super::strip()) } else { spec.titlebar_bg.to_colorref() };
        attrs.text_color = spec.titlebar_fg.to_colorref();
        apply_chrome_lite_attrs(hwnd as isize, &attrs);
    } else {
        apply_chrome_lite(hwnd as isize, &r);
        let allow_hc_override = style::user_overrides().a11y_media.as_ref().and_then(|a| a.hc_override_system).unwrap_or(false);
        let tier = effective_tier(&system_theme_context(), r.material_tier, false, allow_hc_override);
        let act = select_os_backdrop(winrust_common::windows_build(), spec.backdrop_request, tier, in_sizemove, false, spec.surface_bg.to_colorref());
        let _ = apply_os_backdrop(hwnd as isize, act);
    }
}

fn paint_glyph_gdi(dc: HDC, r: PhysRect, glyph: ChromeGlyph, dpi: u32, fg: u32) {
    let scale = DpiSnap::scale_from_dpi(dpi.max(96));
    let prims = build_chrome_glyph(glyph, r.width().max(2) as f32 / scale, r.height().max(2) as f32 / scale, scale);
    unsafe {
        let br = CreateSolidBrush(fg);
        for p in prims {
            match p {
                GlyphPrimitive::Line { x0, y0, x1, y1, stroke_px } => {
                    let pen = CreatePen(PS_SOLID, stroke_px.round().max(1.0) as i32, fg);
                    let old = SelectObject(dc, pen as _);
                    MoveToEx(dc, r.left + x0.round() as i32, r.top + y0.round() as i32, null_mut());
                    LineTo(dc, r.left + x1.round() as i32, r.top + y1.round() as i32);
                    SelectObject(dc, old); DeleteObject(pen as _);
                }
                GlyphPrimitive::RectStroke { x, y, w, h, stroke_px } => {
                    let pen = CreatePen(PS_SOLID, stroke_px.round().max(1.0) as i32, fg);
                    let (old_p, old_b) = (SelectObject(dc, pen as _), SelectObject(dc, GetStockObject(NULL_BRUSH)));
                    Rectangle(dc, r.left + x.round() as i32, r.top + y.round() as i32, r.left + (x + w).round() as i32, r.top + (y + h).round() as i32);
                    SelectObject(dc, old_b); SelectObject(dc, old_p); DeleteObject(pen as _);
                }
                GlyphPrimitive::RectFill { x, y, w, h } => {
                    FillRect(dc, &RECT { left: r.left + x.round() as i32, top: r.top + y.round() as i32, right: r.left + (x + w).round() as i32, bottom: r.top + (y + h).round() as i32 }, br);
                }
            }
        }
        DeleteObject(br as _);
    }
}

/// Paints the Custom Chrome titlebar band and caption buttons onto `dc` for non-Chrome-Lite main windows.
pub(super) fn paint_caption(hwnd: HWND, dc: HDC, cw: i32) {
    let r = style::resolved();
    let Some((state, tr, layout, spec)) = WINDOWS.with_borrow_mut(|m| {
        let e = m.get_mut(&(hwnd as isize))?;
        let spec = resolve_chrome_spec(&r, e.state, e.is_secondary);
        if spec.use_chrome_lite { return None; }
        let metrics = *e.metrics.get_or_compute(&r.geometry, e.state, e.theme_gen);
        let layout = CaptionClusterLayout::compute(PhysRect { left: 0, top: 0, right: cw.max(1), bottom: metrics.titlebar_compact_px.max(32) }, &metrics, spec.cluster_style, e.state.maximized);
        Some((e.state, e.tracking, layout, spec))
    }) else { return };
    let tb = RECT { left: layout.titlebar_rect.left, top: layout.titlebar_rect.top, right: layout.titlebar_rect.right, bottom: layout.titlebar_rect.bottom };
    if spec.cluster_style == CaptionClusterStyle::XpJewels && spec.active {
        let (luna, h) = (LunaGradientParams::for_variant(LunaVariant::Blue), (tb.bottom - tb.top).max(1));
        for y in 0..h {
            let c = sample_vertical_srgb(luna.stops, y as f32 / (h - 1).max(1) as f32);
            super::fill(dc, &RECT { left: tb.left, top: tb.top + y, right: tb.right, bottom: tb.top + y + 1 }, c.to_colorref().raw());
        }
    } else { super::fill(dc, &tb, spec.titlebar_bg.to_colorref().raw()); }
    for (kind, pr, glyph) in [
        (CaptionButtonKind::Minimize, layout.minimize_rect, ChromeGlyph::Minimize),
        (CaptionButtonKind::Maximize, layout.maximize_rect, if state.maximized { ChromeGlyph::Restore } else { ChromeGlyph::Maximize }),
        (CaptionButtonKind::Close, layout.close_rect, ChromeGlyph::Close),
    ] {
        let (hot, rc) = (tr.hovered == Some(kind), RECT { left: pr.left, top: pr.top, right: pr.right, bottom: pr.bottom });
        if kind == CaptionButtonKind::Close && (hot || matches!(spec.cluster_style, CaptionClusterStyle::XpJewels | CaptionClusterStyle::Win7Capsule | CaptionClusterStyle::Win8Flat)) {
            super::fill(dc, &rc, if hot { spec.close_colors.close_hover_bg } else { spec.close_colors.close_default_bg }.to_colorref().raw());
        } else if hot { super::fill(dc, &rc, crate::anim::mix(spec.titlebar_bg.to_colorref().raw(), spec.titlebar_fg.to_colorref().raw(), 0.14)); }
        paint_glyph_gdi(dc, pr, glyph, state.dpi, if kind == CaptionButtonKind::Close && hot { style::rgb(255, 255, 255) } else { spec.titlebar_fg.to_colorref().raw() });
    }
}

/// Handles non-client chrome messages and `WM_DPICHANGED` for subclassed `wintools` windows.
pub(super) unsafe fn handle_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if msg == WM_NCDESTROY { WINDOWS.with_borrow_mut(|m| { m.remove(&(hwnd as isize)); }); return None; }
    ensure_entry(hwnd);
    let r = style::resolved();
    match msg {
        WM_DPICHANGED => {
            let dpi = ((wp & 0xFFFF) as u32).max(96);
            WINDOWS.with_borrow_mut(|m| { if let Some(e) = m.get_mut(&(hwnd as isize)) { e.state.dpi = dpi; let _ = e.metrics.get_or_compute(&r.geometry, e.state, e.theme_gen); } });
            None
        }
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
            WINDOWS.with_borrow_mut(|m| { if let Some(e) = m.get_mut(&(hwnd as isize)) { e.in_sizemove = msg == WM_ENTERSIZEMOVE; } });
            apply_frame(hwnd);
            None
        }
        WM_SIZE => { WINDOWS.with_borrow_mut(|m| { if let Some(e) = m.get_mut(&(hwnd as isize)) { e.state.maximized = unsafe { IsZoomed(hwnd) != 0 }; } }); None }
        WM_NCACTIVATE => {
            let (res, lite) = WINDOWS.with_borrow_mut(|m| {
                let e = m.get_mut(&(hwnd as isize)).expect("entry");
                let l = should_use_chrome_lite(&r, e.is_secondary);
                (handle_nc_activate(hwnd, wp, &mut e.state, l), l)
            });
            if lite { apply_frame(hwnd); } else { unsafe { RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_FRAME) }; }
            res
        }
        WM_NCCALCSIZE => WINDOWS.with_borrow(|m| { let e = m.get(&(hwnd as isize))?; handle_nc_calc_size(hwnd, wp, lp, e.state.dpi, should_use_chrome_lite(&r, e.is_secondary)) }),
        WM_NCHITTEST => WINDOWS.with_borrow_mut(|m| {
            let e = m.get_mut(&(hwnd as isize))?;
            if should_use_chrome_lite(&r, e.is_secondary) { return None; }
            let mut wr = RECT::default();
            if unsafe { GetWindowRect(hwnd, &mut wr) } == 0 { return None; }
            let win_rect = PhysRect { left: wr.left, top: wr.top, right: wr.right, bottom: wr.bottom };
            let metrics = *e.metrics.get_or_compute(&r.geometry, e.state, e.theme_gen);
            let layout = CaptionClusterLayout::compute(win_rect, &metrics, cluster_style_for(&r), e.state.maximized);
            let ht = hit_test_caption(PhysPoint { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 }, win_rect, &metrics, &layout, e.state.maximized);
            (!matches!(ht, HTCLIENT | HTNOWHERE)).then_some(ht as LRESULT)
        }),
        WM_NCMOUSEMOVE => WINDOWS.with_borrow_mut(|m| {
            let e = m.get_mut(&(hwnd as isize))?;
            let lite = should_use_chrome_lite(&r, e.is_secondary);
            if handle_nc_mouse_move(wp as u32, &mut e.tracking, lite) { unsafe { InvalidateRect(hwnd, null(), 0) }; }
            if !lite { track_nc_mouse_leave(hwnd, &mut e.tracking); }
            (!lite && CaptionButtonKind::from_hit_test(wp as u32).is_some()).then_some(0)
        }),
        WM_NCMOUSELEAVE => { WINDOWS.with_borrow_mut(|m| { if let Some(e) = m.get_mut(&(hwnd as isize)) && handle_nc_mouse_leave(&mut e.tracking) { unsafe { InvalidateRect(hwnd, null(), 0) }; } }); None }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => WINDOWS.with_borrow_mut(|m| {
            let e = m.get_mut(&(hwnd as isize))?;
            let res = handle_nc_lbutton_down(wp as u32, &mut e.tracking, should_use_chrome_lite(&r, e.is_secondary));
            if res.is_some() { unsafe { InvalidateRect(hwnd, null(), 0) }; }
            res
        }),
        WM_NCLBUTTONUP => WINDOWS.with_borrow_mut(|m| {
            let e = m.get_mut(&(hwnd as isize))?;
            let lite = should_use_chrome_lite(&r, e.is_secondary);
            if let Some(clicked) = handle_nc_lbutton_up(wp as u32, &mut e.tracking, lite) {
                let cmd = match clicked { CaptionButtonKind::Minimize => SC_MINIMIZE, CaptionButtonKind::Maximize if unsafe { IsZoomed(hwnd) != 0 } => SC_RESTORE, CaptionButtonKind::Maximize => SC_MAXIMIZE, CaptionButtonKind::Close => SC_CLOSE };
                unsafe { InvalidateRect(hwnd, null(), 0); PostMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0); }
                return Some(0);
            }
            (!lite && CaptionButtonKind::from_hit_test(wp as u32).is_some()).then_some(0)
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::{Style, UserOverrides, resolve};

    fn resolved_for(style: Style, native_frame: bool) -> ResolvedTheme {
        let empty = UserOverrides::default();
        resolve(style, &empty, &UserOverrides { use_native_window_frame: native_frame.then_some(true), ..Default::default() }, true)
    }

    #[test]
    fn resolves_wintools_chrome_across_classic_eras_secondary_dialogs_and_dpi() {
        let (act, inact) = (WindowThemeState::new(true, false, 96), WindowThemeState::new(false, false, 96));

        let xp = resolved_for(Style::WinXpClassic, false);
        let (xp_main, xp_inact, xp_dlg) = (resolve_chrome_spec(&xp, act, false), resolve_chrome_spec(&xp, inact, false), resolve_chrome_spec(&xp, act, true));
        assert!(!xp_main.use_chrome_lite && xp_dlg.use_chrome_lite);
        assert_eq!(xp_main.cluster_style, CaptionClusterStyle::XpJewels);
        assert_ne!(xp_main.titlebar_bg, xp_inact.titlebar_bg);
        assert_eq!(xp_dlg.surface_bg, xp.extended_palette.dialog_surface);

        let w7 = resolve_chrome_spec(&resolved_for(Style::Win7Classic, false), act, false);
        assert_eq!(w7.cluster_style, CaptionClusterStyle::Win7Capsule);
        assert_eq!(w7.backdrop_request, BackdropRequest::AeroGlass);
        assert_eq!(w7.close_colors.close_hover_glow, Rgba8::opaque(0xE6, 0x8E, 0x75));

        let w81 = resolve_chrome_spec(&resolved_for(Style::Win81Classic, false), act, false);
        assert_eq!(w81.cluster_style, CaptionClusterStyle::Win8Flat);
        assert_eq!(w81.titlebar_bg, Rgba8::opaque(0x70, 0xAE, 0xE8));
        assert_eq!(w81.titlebar_fg, Rgba8::opaque(0x10, 0x18, 0x22));
        assert_eq!(w81.close_colors.close_default_bg, Rgba8::opaque(0xC7, 0x50, 0x50));

        let w10 = resolve_chrome_spec(&resolved_for(Style::Win10Classic, false), act, false);
        let w11_r = resolved_for(Style::Win11Classic, false);
        let w11 = resolve_chrome_spec(&w11_r, act, false);
        assert_eq!((w10.cluster_style, w11.cluster_style), (CaptionClusterStyle::Win1011Flat, CaptionClusterStyle::Win1011Flat));
        assert_eq!(w10.close_colors.close_hover_bg, Rgba8::opaque(0xE8, 0x11, 0x23));
        assert_eq!(w11.backdrop_request, BackdropRequest::Mica);

        assert!(resolve_chrome_spec(&resolved_for(Style::Win7Classic, true), act, false).use_chrome_lite);

        let mut cache = WindowMetricsCache::new();
        let m96 = *cache.get_or_compute(&w11_r.geometry, WindowThemeState::new(true, false, 96), 1);
        let m144 = *cache.get_or_compute(&w11_r.geometry, WindowThemeState::new(true, false, 144), 1);
        assert_eq!(cache.recompute_count(), 2);
        assert!(m144.titlebar_compact_px > m96.titlebar_compact_px);
    }
}
