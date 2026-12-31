//! Era-themed UI primitives for the file manager: a navigation bar, toolbar, status bar and layout
//! switcher that adapt to a classic Windows era (XP Luna, Win7 Aero, Win10/11 flat, ...). All painters
//! are owner-draw pure GDI with zero child HWNDs and zero disk I/O on list selection changes.

#![allow(unsafe_op_in_unsafe_fn)]
// Era painter entry points stay available for the chrome that is not painted yet.
#![allow(dead_code)]

use super::*;
use winrust_common::ui_metrics::GeometrySpec;
use windows_sys::Win32::Foundation::RECT;

mod xp_tasks;
mod win7_cmd;
mod ribbon;
pub(crate) mod status_era;

#[allow(unused_imports)]
pub use xp_tasks::{XpTaskCard, CachedRowDetails, XP_NAV_BAR_W};
#[allow(unused_imports)]
pub use win7_cmd::{Win7CommandBar, Win7Command, win7_command_bar_h};
#[allow(unused_imports)]
pub use ribbon::{ExplorerRibbon, RibbonCommand, RIBBON_COLLAPSED_DIP, RIBBON_EXPANDED_DIP};
pub(crate) use status_era::{era_status_h, paint_status_era, EraStatusKind, EraStatusSnapshot};

/// Which chrome look the navigation area wears.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ExplorerEraNav {
    #[default]
    Modern,
    XpTasksPane,
    Win7AeroNav,
}

/// Which chrome look the toolbar wears.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ExplorerEraToolbar {
    #[default]
    Win11Minimal,
    XpClassicBar,
    Win7CommandBar,
    Win810Ribbon,
}

/// Which chrome look the status bar wears.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ExplorerEraStatus {
    #[default]
    Win11Minimal,
    XpSunken,
    Win7Details,
    Win10Flat,
}

/// Complete era layout for one explorer window: the four chrome strips plus their metrics.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExplorerEraLayout {
    pub nav: ExplorerEraNav,
    pub toolbar: ExplorerEraToolbar,
    pub status: ExplorerEraStatus,
    /// Height of the top chrome strip (tabs + address + toolbar) in device pixels at this DPI.
    pub chrome_h: i32,
    /// Height of the status strip at the bottom.
    pub status_h: i32,
    /// Width of the XP tasks pane when `ExplorerEraNav::XpTasksPane` is active.
    pub xp_tasks_w: i32,
    /// Width of the win7 command bar band.
    pub win7_cmd_w: i32,
    /// Control corner radius in device pixels from the theme geometry axis.
    pub control_radius_px: i32,
}

/// Maps the explorer status chrome enum onto the status-bar painter kind.
pub(crate) fn status_kind_of(status: ExplorerEraStatus) -> EraStatusKind {
    match status {
        ExplorerEraStatus::XpSunken => EraStatusKind::XpSunken,
        ExplorerEraStatus::Win7Details => EraStatusKind::Win7Details,
        ExplorerEraStatus::Win10Flat => EraStatusKind::Win10Flat,
        ExplorerEraStatus::Win11Minimal => EraStatusKind::Win11Minimal,
    }
}

/// Resolves the chrome dimensions for an era layout at the window's current DPI.
pub fn compute_era_layout(cw: i32, nav: ExplorerEraNav, toolbar: ExplorerEraToolbar, status: ExplorerEraStatus, geometry: GeometrySpec, scale: f32) -> ExplorerEraLayout {
    let px = |v: i32| (v as f32 * scale).round() as i32;
    // The ribbon and Win7 command bar are not painted by the explorer chrome, so the strip is never inflated for them.
    let chrome_h = px(CHROME_H);
    let status_h = px(era_status_h(status_kind_of(status)));
    let xp_tasks_w = if matches!(nav, ExplorerEraNav::XpTasksPane) { px(XP_NAV_BAR_W) } else { 0 };
    let win7_cmd_w = match toolbar {
        ExplorerEraToolbar::Win7CommandBar => win7_command_bar_h(cw),
        _ => 0,
    };
    ExplorerEraLayout { nav, toolbar, status, chrome_h, status_h, xp_tasks_w, win7_cmd_w, control_radius_px: px(geometry.control_radius_dip as i32) }
}

/// Palette tokens for a list view themed as "Explorer" or "DarkMode_Explorer", or the high-contrast
/// system look when the theme string is empty.
#[derive(Clone, Copy, Debug, Default)]
pub struct ListViewThemeColors {
    pub window: u32,
    pub window_text: u32,
    pub highlight: u32,
    pub highlight_text: u32,
    pub face: u32,
    pub face_text: u32,
    pub border: u32,
    pub hover: u32,
}

/// Resolves the list-view theme colors for the given theme name. `""` (or unknown) means high
/// contrast / system colors, so nothing custom is painted.
pub fn listview_theme_colors(name: &str) -> ListViewThemeColors {
    let sys = |i: i32| -> u32 { unsafe { GetSysColor(i) } };
    match name {
        "Explorer" => ListViewThemeColors {
            window: pal().bg,
            window_text: pal().text,
            highlight: pal().accent,
            highlight_text: 0xFFFFFF,
            face: pal().bg,
            face_text: pal().text,
            border: pal().line,
            hover: mix(pal().bg, pal().accent, 0.10),
        },
        "DarkMode_Explorer" => ListViewThemeColors {
            window: mix(pal().bg, 0, 0.18),
            window_text: pal().text,
            highlight: pal().accent,
            highlight_text: 0xFFFFFF,
            face: mix(pal().bg, 0, 0.12),
            face_text: pal().text,
            border: pal().line,
            hover: mix(pal().bg, pal().accent, 0.15),
        },
        _ => ListViewThemeColors {
            window: sys(COLOR_WINDOW),
            window_text: sys(COLOR_WINDOWTEXT),
            highlight: sys(COLOR_HIGHLIGHT),
            highlight_text: sys(COLOR_HIGHLIGHTTEXT),
            face: sys(COLOR_3DFACE),
            face_text: sys(COLOR_3DFACE),
            border: sys(COLOR_3DSHADOW),
            hover: sys(COLOR_HIGHLIGHT),
        },
    }
}

/// Context carried by the era painters: clip rect, DPI scale and whether animations are on.
#[derive(Clone, Copy)]
pub struct EraPaintCtx<'a> {
    pub dc: HDC,
    pub clip: RECT,
    pub scale: f32,
    pub animated: bool,
    pub hover: &'a Cell<f32>,
}

impl<'a> EraPaintCtx<'a> {
    pub fn sc(&self, v: i32) -> i32 { (v as f32 * self.scale).round() as i32 }
    pub fn rc(&self, l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }
    pub fn inside(&self, r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }
}

/// Filled rounded rect helper shared by era painters.
pub unsafe fn era_fill_round(dc: HDC, r: RECT, c: u32, rad: i32) {
    fill(dc, r, c, rad);
}

/// Text helper shared by era painters.
pub unsafe fn era_text(dc: HDC, s: &str, r: RECT, c: u32, flags: u32) {
    text(dc, s, r, c, flags);
}

/// Current hover/press animation target for a single chrome element, keyed by a stable id.
pub(crate) fn era_hover(key: i32, on: bool) -> f32 { hv(key, on) }
pub(crate) fn era_press(key: i32) { press(key); }

#[cfg(test)]
mod tests {
    use super::*;

    fn modern_geometry() -> GeometrySpec {
        GeometrySpec::derive_from(winrust_common::style::CornerMode::Round, winrust_common::style::ChromeKind::Modern, winrust_common::style::BarSurfaceKind::Frosted)
    }

    #[test]
    fn compute_era_layout_sizes_strips_by_toolbar() {
        let g = modern_geometry();
        let ribbon = compute_era_layout(1000, ExplorerEraNav::Modern, ExplorerEraToolbar::Win810Ribbon, ExplorerEraStatus::Win11Minimal, g, 1.0);
        assert_eq!(ribbon.chrome_h, CHROME_H); // the ribbon is not painted, so it never inflates the strip
        assert_eq!(ribbon.xp_tasks_w, 0);
        assert_eq!(ribbon.control_radius_px, 4);
        let xp = compute_era_layout(1000, ExplorerEraNav::XpTasksPane, ExplorerEraToolbar::XpClassicBar, ExplorerEraStatus::XpSunken, g, 1.0);
        assert_eq!(xp.xp_tasks_w, XP_NAV_BAR_W);
        assert_eq!(xp.chrome_h, CHROME_H);
        assert_eq!(xp.status_h, 22);
        let win7 = compute_era_layout(1000, ExplorerEraNav::Win7AeroNav, ExplorerEraToolbar::Win7CommandBar, ExplorerEraStatus::Win7Details, g, 1.0);
        assert_eq!(win7.status_h, 26);
        assert!(win7.win7_cmd_w > 0);
        let scaled = compute_era_layout(1000, ExplorerEraNav::Modern, ExplorerEraToolbar::Win11Minimal, ExplorerEraStatus::Win10Flat, GeometrySpec { control_radius_dip: 3, ..g }, 2.0);
        assert_eq!(scaled.chrome_h, CHROME_H * 2);
        assert_eq!(scaled.status_h, 48);
        assert_eq!(scaled.control_radius_px, 6);
    }

    #[test]
    fn listview_theme_colors_unknown_is_system() {
        let c = listview_theme_colors("");
        assert_eq!(c.window, unsafe { GetSysColor(COLOR_WINDOW) });
        assert_eq!(c.highlight, unsafe { GetSysColor(COLOR_HIGHLIGHT) });
    }

    #[test]
    fn listview_theme_colors_explorer_uses_palette() {
        let c = listview_theme_colors("Explorer");
        assert_eq!(c.window, pal().bg);
        assert_eq!(c.highlight, pal().accent);
    }
}
