//! Custom Chrome non-client frame contract (Red-Team M5):
//! - `WM_NCCALCSIZE` removes **only the top border** when restored (preserving native shadows and
//!   left/right/bottom resize borders via `DefWindowProcW`), and reserves 1 px on auto-hide taskbar
//!   edges when maximized using DPI-aware `GetSystemMetricsForDpi`.
//! - Intercepts `WM_NCLBUTTONDOWN`/`UP` on `HTMINBUTTON`/`HTMAXBUTTON`/`HTCLOSE` so Win11 Snap
//!   Layouts work without `DefWindowProcW` painting legacy caption buttons on top.
//! - Unconditionally bypasses Custom Chrome when `use_native_window_frame == true`.

use super::caption_btns::CaptionButtonKind;
use crate::chrome::parallax::ParallaxBudget;
use crate::ui_metrics::{GeometrySpec, PhysRect, WindowThemeState};
use windows_sys::Win32::{
    Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW,
        MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, RGN_OR, SetWindowRgn,
    },
    UI::{
        HiDpi::GetSystemMetricsForDpi,
        Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent},
        Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, SHAppBarMessage},
        WindowsAndMessaging::{
            DefWindowProcW, IsZoomed, NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER, SM_CXSIZEFRAME,
            SM_CYSIZEFRAME, SPI_GETDRAGFULLWINDOWS, SystemParametersInfoW, WM_ENTERSIZEMOVE,
            WM_EXITSIZEMOVE, WM_MOVE, WM_NCACTIVATE, WM_NCCALCSIZE,
        },
    },
};

/// Which screen edges of a monitor currently have an auto-hide taskbar.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct AutoHideEdges {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

/// Physical-pixel insets to apply to a maximized window's `WM_NCCALCSIZE` rect.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct MaximizedInsets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Per-window non-client caption button hover/press state.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct NcButtonTracking {
    pub hovered: Option<CaptionButtonKind>,
    pub pressed: Option<CaptionButtonKind>,
    pub tracking_leave: bool,
}

/// Returns `true` when Custom Chrome must be completely bypassed in favour of the native OS frame.
pub const fn should_bypass_custom_chrome(use_native_window_frame: bool) -> bool {
    use_native_window_frame
}

/// Windows 10 (`build < 22000`) lacks DWM rounded border framing, so Custom Chrome keeps a 1 px top border.
pub const fn win10_top_border_px(build: u32) -> i32 {
    if build > 0 && build < 22000 { 1 } else { 0 }
}

/// Pure maximized inset computation: `SM_C*SIZEFRAME + SM_CXPADDEDBORDER` per edge,
/// plus **1 px reserved** on any edge with an auto-hide taskbar so hover-reveal still triggers.
pub const fn compute_maximized_insets(
    size_frame_x: i32,
    size_frame_y: i32,
    padded_border: i32,
    autohide: AutoHideEdges,
) -> MaximizedInsets {
    let base_x = size_frame_x + padded_border;
    let base_y = size_frame_y + padded_border;
    MaximizedInsets {
        left: base_x + if autohide.left { 1 } else { 0 },
        top: base_y + if autohide.top { 1 } else { 0 },
        right: base_x + if autohide.right { 1 } else { 0 },
        bottom: base_y + if autohide.bottom { 1 } else { 0 },
    }
}

/// Applies Custom Chrome `WM_NCCALCSIZE` adjustments to `rect` in pure physical pixels.
///
/// When `maximized == true`, insets all 4 edges by `insets`.
/// When `maximized == false`, preserves `left`/`right`/`bottom` (owned by `DefWindowProcW`)
/// and only adds `top_border_px` (1 px on Win10, 0 on Win11) to `top`.
pub fn apply_nc_calc_size_rect(
    rect: &mut PhysRect,
    maximized: bool,
    insets: MaximizedInsets,
    top_border_px: i32,
) {
    if maximized {
        rect.left += insets.left;
        rect.top += insets.top;
        rect.right -= insets.right;
        rect.bottom -= insets.bottom;
    } else {
        rect.top += top_border_px.max(0);
    }
}

/// Intercepts `WM_NCLBUTTONDOWN` for caption buttons so `DefWindowProcW` never paints legacy buttons.
/// Returns `Some(0)` when handled, `None` when the caller should delegate to `DefWindowProcW`.
pub fn handle_nc_lbutton_down(
    hit: u32,
    tracking: &mut NcButtonTracking,
    use_native_window_frame: bool,
) -> Option<isize> {
    if should_bypass_custom_chrome(use_native_window_frame) {
        return None;
    }
    let kind = CaptionButtonKind::from_hit_test(hit)?;
    tracking.pressed = Some(kind);
    tracking.hovered = Some(kind);
    Some(0)
}

/// Intercepts `WM_NCLBUTTONUP` for caption buttons. Returns `Some(kind)` when a button click completes.
pub fn handle_nc_lbutton_up(
    hit: u32,
    tracking: &mut NcButtonTracking,
    use_native_window_frame: bool,
) -> Option<CaptionButtonKind> {
    if should_bypass_custom_chrome(use_native_window_frame) {
        return None;
    }
    let pressed = tracking.pressed.take()?;
    (CaptionButtonKind::from_hit_test(hit) == Some(pressed)).then_some(pressed)
}

/// Updates hover state on `WM_NCMOUSEMOVE`. Returns `true` if the hovered button changed.
pub fn handle_nc_mouse_move(
    hit: u32,
    tracking: &mut NcButtonTracking,
    use_native_window_frame: bool,
) -> bool {
    if should_bypass_custom_chrome(use_native_window_frame) {
        return false;
    }
    let next = CaptionButtonKind::from_hit_test(hit);
    let changed = tracking.hovered != next;
    tracking.hovered = next;
    changed
}

/// Clears hover/press state on `WM_NCMOUSELEAVE`. Returns `true` if visual state changed.
pub fn handle_nc_mouse_leave(tracking: &mut NcButtonTracking) -> bool {
    tracking.tracking_leave = false;
    let changed = tracking.hovered.is_some() || tracking.pressed.is_some();
    tracking.hovered = None;
    tracking.pressed = None;
    changed
}

/// Queries which edges of `hwnd`'s monitor host an auto-hide taskbar via `ABM_GETAUTOHIDEBAREX`.
pub fn query_autohide_edges_for_hwnd(hwnd: HWND) -> AutoHideEdges {
    if hwnd.is_null() {
        return AutoHideEdges::default();
    }
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if mon.is_null() {
            return AutoHideEdges::default();
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return AutoHideEdges::default();
        }
        let has_edge = |edge: u32| -> bool {
            let mut abd: APPBARDATA = std::mem::zeroed();
            abd.cbSize = size_of::<APPBARDATA>() as u32;
            abd.uEdge = edge;
            abd.rc = mi.rcMonitor;
            SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut abd) != 0
        };
        AutoHideEdges {
            left: has_edge(ABE_LEFT),
            top: has_edge(ABE_TOP),
            right: has_edge(ABE_RIGHT),
            bottom: has_edge(ABE_BOTTOM),
        }
    }
}

/// Computes maximized insets for `hwnd` at `dpi` strictly using `GetSystemMetricsForDpi`.
pub fn maximized_insets_for_hwnd(hwnd: HWND, dpi: u32) -> MaximizedInsets {
    let dpi = dpi.max(96);
    let (fx, fy, pad) = unsafe {
        (
            GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi),
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi),
            GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi),
        )
    };
    let autohide = query_autohide_edges_for_hwnd(hwnd);
    compute_maximized_insets(fx, fy, pad, autohide)
}

/// Handles `WM_NCCALCSIZE` for Custom Chrome, returning `None` when bypassed (`use_native_window_frame`).
pub fn handle_nc_calc_size(
    hwnd: HWND,
    wparam: WPARAM,
    lparam: LPARAM,
    dpi: u32,
    use_native_window_frame: bool,
) -> Option<LRESULT> {
    if should_bypass_custom_chrome(use_native_window_frame) || wparam == 0 || lparam == 0 {
        return None;
    }
    unsafe {
        let params = &mut *(lparam as *mut NCCALCSIZE_PARAMS);
        let orig_top = params.rgrc[0].top;
        let maximized = IsZoomed(hwnd) != 0;
        if maximized {
            let insets = maximized_insets_for_hwnd(hwnd, dpi);
            let mut pr = rect_to_phys(params.rgrc[0]);
            apply_nc_calc_size_rect(&mut pr, true, insets, 0);
            params.rgrc[0] = phys_to_rect(pr);
            return Some(0);
        }
        // Let DefWindowProc compute left, right, and bottom borders for native shadows & resize,
        // then remove only the top non-client caption band (keeping 1 px on Win10).
        let _ = DefWindowProcW(hwnd, WM_NCCALCSIZE, wparam, lparam);
        params.rgrc[0].top = orig_top + win10_top_border_px(crate::windows_build());
        Some(0)
    }
}

/// Registers `TrackMouseEvent(TME_NONCLIENT | TME_LEAVE)` once per hover entry.
pub fn track_nc_mouse_leave(hwnd: HWND, tracking: &mut NcButtonTracking) {
    if hwnd.is_null() || tracking.tracking_leave {
        return;
    }
    let mut tme = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_NONCLIENT | TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    if unsafe { TrackMouseEvent(&mut tme) } != 0 {
        tracking.tracking_leave = true;
    }
}

/// Handles `WM_NCACTIVATE`: updates `state.active` and delegates with `lparam = -1` under Custom Chrome.
pub fn handle_nc_activate(
    hwnd: HWND,
    wparam: WPARAM,
    state: &mut WindowThemeState,
    use_native_window_frame: bool,
) -> Option<LRESULT> {
    state.active = wparam != 0;
    if should_bypass_custom_chrome(use_native_window_frame) {
        return None;
    }
    Some(unsafe { DefWindowProcW(hwnd, WM_NCACTIVATE, wparam, -1) })
}

/// Returns `true` when `geom` defines asymmetric top-only rounded corners (e.g. Windows XP Luna
/// 8 px top / 0 px bottom) and the window is not maximized.
pub const fn needs_top_rounded_rgn(geom: &GeometrySpec, maximized: bool) -> bool {
    !maximized && geom.window_radius_top_dip > 0 && geom.window_radius_bottom_dip == 0
}

/// Applies a Win32 region that rounds **only the top two corners** by `top_radius_px`
/// (Windows XP Luna style), or clears the window region when `maximized` or `top_radius_px <= 0`.
pub fn apply_top_rounded_rgn(hwnd: isize, w: i32, h: i32, top_radius_px: i32, maximized: bool) {
    let hwnd = hwnd as HWND;
    if hwnd.is_null() {
        return;
    }
    if maximized || top_radius_px <= 0 {
        unsafe { let _ = SetWindowRgn(hwnd, std::ptr::null_mut(), 1); }
        return;
    }
    if w <= 0 || h <= 0 {
        return;
    }
    let r = top_radius_px.min(w / 2).min(h / 2).max(1);
    unsafe {
        let top_rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, r * 2, r * 2);
        if top_rgn.is_null() {
            return;
        }
        let bot_rgn = CreateRectRgn(0, r, w + 1, h + 1);
        if !bot_rgn.is_null() {
            let _ = CombineRgn(top_rgn, top_rgn, bot_rgn, RGN_OR);
            let _ = DeleteObject(bot_rgn as _);
        }
        if SetWindowRgn(hwnd, top_rgn, 1) == 0 {
            let _ = DeleteObject(top_rgn as _);
        }
    }
}

/// Consulta `SPI_GETDRAGFULLWINDOWS` para saber si el arrastre de ventanas muestra el contenido completo.
pub fn query_drag_full_windows() -> bool {
    unsafe {
        let mut enabled: BOOL = 0;
        SystemParametersInfoW(SPI_GETDRAGFULLWINDOWS, 0, &mut enabled as *mut BOOL as *mut _, 0) != 0
            && enabled != 0
    }
}

/// Notifica `WM_ENTERSIZEMOVE` al presupuesto de paralaje.
pub fn parallax_on_enter_size_move(budget: &mut ParallaxBudget) {
    budget.on_enter_size_move();
}

/// Notifica `WM_EXITSIZEMOVE` al presupuesto de paralaje.
pub fn parallax_on_exit_size_move(budget: &mut ParallaxBudget) {
    budget.on_exit_size_move();
}

/// Notifica `WM_MOVE` al presupuesto de paralaje. Devuelve `true` si está listo para presentar un nuevo frame.
pub fn parallax_on_move(budget: &mut ParallaxBudget, now_ms: u64) -> bool {
    budget.on_move(now_ms)
}

/// Registra el tiempo de un frame en el presupuesto de paralaje.
pub fn parallax_record_frame_ms(budget: &mut ParallaxBudget, frame_ms: f32) {
    budget.record_frame_ms(frame_ms);
}
const fn rect_to_phys(r: RECT) -> PhysRect {
    PhysRect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

const fn phys_to_rect(r: PhysRect) -> RECT {
    RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::caption_btns::{HTCAPTION, HTCLOSE, HTMAXBUTTON, HTMINBUTTON};

    #[test]
    fn maximized_insets_across_dpis_and_autohide_edges() {
        // Typical Win10/11 metrics at 100%, 125%, 150%, 200% DPI: (size_frame, padded_border)
        for (sf, pad) in [(4, 4), (5, 5), (6, 6), (8, 8)] {
            let base = compute_maximized_insets(sf, sf, pad, AutoHideEdges::default());
            assert_eq!(base, MaximizedInsets { left: sf + pad, top: sf + pad, right: sf + pad, bottom: sf + pad });

            let ah_bottom = compute_maximized_insets(sf, sf, pad, AutoHideEdges { bottom: true, ..Default::default() });
            assert_eq!(ah_bottom.bottom, base.bottom + 1);
            assert_eq!(ah_bottom.top, base.top);
            assert_eq!(ah_bottom.left, base.left);
            assert_eq!(ah_bottom.right, base.right);

            let ah_left = compute_maximized_insets(sf, sf, pad, AutoHideEdges { left: true, ..Default::default() });
            assert_eq!(ah_left.left, base.left + 1);
            assert_eq!(ah_left.bottom, base.bottom);
        }
    }

    #[test]
    fn win10_top_border_and_native_frame_bypass() {
        assert_eq!(win10_top_border_px(17763), 1);
        assert_eq!(win10_top_border_px(19045), 1);
        assert_eq!(win10_top_border_px(22000), 0);
        assert_eq!(win10_top_border_px(22621), 0);

        let mut r = PhysRect { left: 100, top: 100, right: 900, bottom: 700 };
        apply_nc_calc_size_rect(&mut r, false, MaximizedInsets::default(), win10_top_border_px(19045));
        assert_eq!(r, PhysRect { left: 100, top: 101, right: 900, bottom: 700 });

        let mut tr = NcButtonTracking::default();
        // Bypass when use_native_window_frame == true
        assert_eq!(handle_nc_lbutton_down(HTMAXBUTTON, &mut tr, true), None);
        assert_eq!(handle_nc_lbutton_up(HTMAXBUTTON, &mut tr, true), None);
        assert!(!handle_nc_mouse_move(HTCLOSE, &mut tr, true));

        // Active Custom Chrome intercepts HTMINBUTTON/HTMAXBUTTON/HTCLOSE
        assert_eq!(handle_nc_lbutton_down(HTCAPTION, &mut tr, false), None);
        assert_eq!(handle_nc_lbutton_down(HTMAXBUTTON, &mut tr, false), Some(0));
        assert_eq!(tr.pressed, Some(CaptionButtonKind::Maximize));
        assert_eq!(handle_nc_lbutton_up(HTMAXBUTTON, &mut tr, false), Some(CaptionButtonKind::Maximize));
        assert_eq!(tr.pressed, None);

        // Press on Close, drag off to Maximize, release: must NOT fire Close and must clear pressed.
        assert_eq!(handle_nc_lbutton_down(HTCLOSE, &mut tr, false), Some(0));
        assert_eq!(tr.pressed, Some(CaptionButtonKind::Close));
        assert_eq!(handle_nc_lbutton_up(HTMAXBUTTON, &mut tr, false), None);
        assert_eq!(tr.pressed, None);

        // Hover and leave transitions reset tracking cleanly.
        assert!(handle_nc_mouse_move(HTMINBUTTON, &mut tr, false));
        assert!(!handle_nc_mouse_move(HTMINBUTTON, &mut tr, false));
        assert!(handle_nc_mouse_leave(&mut tr));
        assert_eq!(tr.hovered, None);
        assert!(!handle_nc_mouse_leave(&mut tr));
    }

    #[test]
    fn asymmetric_top_rounded_rgn_triggers_only_for_unmaximized_top_only_radii() {
        let mut geom = GeometrySpec::derive_from(
            crate::style::CornerMode::Round,
            crate::style::ChromeKind::Modern,
            crate::style::BarSurfaceKind::Solid,
        );
        // Symmetric Win11 (8/8) does not need SetWindowRgn.
        assert!(!needs_top_rounded_rgn(&geom, false));
        assert!(!needs_top_rounded_rgn(&geom, true));

        // XP Luna asymmetric top-only (8/0) needs SetWindowRgn when restored, cleared when maximized.
        geom.window_radius_top_dip = 8;
        geom.window_radius_bottom_dip = 0;
        assert!(needs_top_rounded_rgn(&geom, false));
        assert!(!needs_top_rounded_rgn(&geom, true));

        // Square (0/0) never needs top-rounded region.
        geom.window_radius_top_dip = 0;
        assert!(!needs_top_rounded_rgn(&geom, false));

        // Null HWND is a safe no-op.
        apply_top_rounded_rgn(0, 800, 600, 8, false);
        apply_top_rounded_rgn(0, 800, 600, 0, true);
    }
}
