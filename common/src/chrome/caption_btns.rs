//! Pure caption button cluster layout and non-client hit-testing (`HT*`).
//!
//! Supports XP jewels (21×21 DIP), Win7 joined capsule (29/48×20 DIP, 5 DIP bottom radius),
//! Win8 flat buttons (26/45×20 DIP), and Win10/11 flat buttons (46×32 DIP), preserving
//! `HTMAXBUTTON` for Windows 11 Snap Layouts and `resize_hit_border_px` for top resize.

use crate::{
    style::{
        ChromeKind,
        color::{ExtendedPalette, Rgba8},
    },
    ui_metrics::{DpiSnap, PhysPoint, PhysRect, ScaledMetrics},
};

/// Win32 `WM_NCHITTEST` return codes used by pure hit-testing.
pub const HTNOWHERE: u32 = 0;
pub const HTCLIENT: u32 = 1;
pub const HTCAPTION: u32 = 2;
pub const HTMINBUTTON: u32 = 8;
pub const HTMAXBUTTON: u32 = 9;
pub const HTTOP: u32 = 12;
pub const HTTOPLEFT: u32 = 13;
pub const HTTOPRIGHT: u32 = 14;
pub const HTCLOSE: u32 = 20;

/// Standard window caption buttons.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CaptionButtonKind {
    Minimize,
    Maximize,
    Close,
}

impl CaptionButtonKind {
    /// Maps a Win32 `HT*` code to a `CaptionButtonKind`.
    pub const fn from_hit_test(ht: u32) -> Option<Self> {
        match ht {
            HTMINBUTTON => Some(Self::Minimize),
            HTMAXBUTTON => Some(Self::Maximize),
            HTCLOSE => Some(Self::Close),
            _ => None,
        }
    }

    /// Maps this button to its Win32 `HT*` code.
    pub const fn to_hit_test(self) -> u32 {
        match self {
            Self::Minimize => HTMINBUTTON,
            Self::Maximize => HTMAXBUTTON,
            Self::Close => HTCLOSE,
        }
    }
}

/// Era-accurate caption button geometry and close-button colour tokens.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CaptionClusterStyle {
    /// Windows XP Luna/Royale jewels: `21×21 DIP` with gap.
    XpJewels,
    /// Windows 7 Aero joined capsule: `29×20` / `48×20 DIP`, `5 DIP` bottom corner radius, close glow `#E68E75`.
    Win7Capsule,
    /// Windows 8 / 8.1 flat buttons: `26×20` / `45×20 DIP`, close `#C75050` / hover `#E04343`.
    Win8Flat,
    /// Windows 10 / 11 flat buttons: `46×32 DIP`, close hover `#E81123`.
    Win1011Flat,
}

/// Resolved close-button colour tokens for a caption cluster era.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CaptionButtonColors {
    pub close_default_bg: Rgba8,
    pub close_hover_bg: Rgba8,
    pub close_hover_glow: Rgba8,
}

impl CaptionClusterStyle {
    /// Derives a default cluster style from declarative `ChromeKind` (no `Style::*`).
    pub const fn from_chrome(chrome: ChromeKind) -> Self {
        match chrome {
            ChromeKind::Win98Bevel | ChromeKind::WinXpLuna => Self::XpJewels,
            ChromeKind::Win7Gloss => Self::Win7Capsule,
            ChromeKind::Modern | ChromeKind::Glass => Self::Win1011Flat,
        }
    }

    /// `(std_w_dip, close_w_dip, height_dip, gap_dip, bottom_radius_dip, top_inset_dip, right_inset_dip)`.
    pub const fn dip_spec(self) -> (u16, u16, u16, u16, u16, u16, u16) {
        match self {
            Self::XpJewels => (21, 21, 21, 2, 0, 2, 4),
            Self::Win7Capsule => (29, 48, 20, 0, 5, 0, 6),
            Self::Win8Flat => (26, 45, 20, 0, 0, 0, 0),
            Self::Win1011Flat => (46, 46, 32, 0, 0, 0, 0),
        }
    }

    /// Returns era-accurate close-button fill, hover, and glow colours.
    pub const fn close_colors(self, palette: &ExtendedPalette) -> CaptionButtonColors {
        match self {
            Self::XpJewels => CaptionButtonColors {
                close_default_bg: Rgba8::opaque(0xD9, 0x4E, 0x36),
                close_hover_bg: Rgba8::opaque(0xEA, 0x5E, 0x43),
                close_hover_glow: Rgba8::new(0xFF, 0x8F, 0x70, 160),
            },
            Self::Win7Capsule => CaptionButtonColors {
                close_default_bg: Rgba8::opaque(0xC7, 0x50, 0x50),
                close_hover_bg: Rgba8::opaque(0xE0, 0x43, 0x43),
                close_hover_glow: Rgba8::opaque(0xE6, 0x8E, 0x75),
            },
            Self::Win8Flat => CaptionButtonColors {
                close_default_bg: Rgba8::opaque(0xC7, 0x50, 0x50),
                close_hover_bg: Rgba8::opaque(0xE0, 0x43, 0x43),
                close_hover_glow: Rgba8::new(0xE0, 0x43, 0x43, 0),
            },
            Self::Win1011Flat => CaptionButtonColors {
                close_default_bg: palette.close_default_bg,
                close_hover_bg: Rgba8::opaque(0xE8, 0x11, 0x23),
                close_hover_glow: palette.close_hover_glow,
            },
        }
    }
}

/// Physical-pixel layout of the titlebar and its 3 caption buttons in screen coordinates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CaptionClusterLayout {
    pub style: CaptionClusterStyle,
    pub titlebar_rect: PhysRect,
    pub title_rect: PhysRect,
    pub minimize_rect: PhysRect,
    pub maximize_rect: PhysRect,
    pub close_rect: PhysRect,
    pub bottom_radius_px: i32,
}

impl CaptionClusterLayout {
    /// Computes physical-pixel caption button and title rects inside `win_rect` (screen coordinates).
    pub fn compute(
        win_rect: PhysRect,
        metrics: &ScaledMetrics,
        style: CaptionClusterStyle,
        maximized: bool,
    ) -> Self {
        let dpi = metrics.dpi;
        let (std_w_dip, close_w_dip, h_dip, gap_dip, bot_r_dip, top_in_dip, right_in_dip) = style.dip_spec();
        let std_w = DpiSnap::dip_to_px(std_w_dip as f32, dpi).max(1);
        let close_w = DpiSnap::dip_to_px(close_w_dip as f32, dpi).max(1);
        let btn_h = DpiSnap::dip_to_px(h_dip as f32, dpi).max(1);
        let gap = DpiSnap::dip_to_px(gap_dip as f32, dpi).max(0);
        let bottom_radius_px = DpiSnap::dip_to_px(bot_r_dip as f32, dpi).max(0);
        let top_inset = if maximized { 0 } else { DpiSnap::dip_to_px(top_in_dip as f32, dpi).max(0) };
        let right_inset = if maximized { 0 } else { DpiSnap::dip_to_px(right_in_dip as f32, dpi).max(0) };

        let titlebar_h = metrics.titlebar_compact_px.max(btn_h + top_inset);
        let titlebar_rect = PhysRect {
            left: win_rect.left,
            top: win_rect.top,
            right: win_rect.right,
            bottom: (win_rect.top + titlebar_h).min(win_rect.bottom),
        };

        let btn_top = win_rect.top + top_inset;
        let btn_bottom = (btn_top + btn_h).min(titlebar_rect.bottom);

        let close_right = (win_rect.right - right_inset).max(win_rect.left);
        let close_left = (close_right - close_w).max(win_rect.left);
        let close_rect = PhysRect { left: close_left, top: btn_top, right: close_right, bottom: btn_bottom };

        let max_right = (close_left - gap).max(win_rect.left);
        let max_left = (max_right - std_w).max(win_rect.left);
        let maximize_rect = PhysRect { left: max_left, top: btn_top, right: max_right, bottom: btn_bottom };

        let min_right = (max_left - gap).max(win_rect.left);
        let min_left = (min_right - std_w).max(win_rect.left);
        let minimize_rect = PhysRect { left: min_left, top: btn_top, right: min_right, bottom: btn_bottom };

        let title_pad = DpiSnap::dip_to_px(8.0, dpi).max(2);
        let title_rect = PhysRect {
            left: (win_rect.left + title_pad).min(min_left),
            top: titlebar_rect.top,
            right: (min_left - title_pad).max(win_rect.left),
            bottom: titlebar_rect.bottom,
        };

        Self { style, titlebar_rect, title_rect, minimize_rect, maximize_rect, close_rect, bottom_radius_px }
    }
}

/// Pure non-client hit-testing for Custom Chrome titlebars (`WM_NCHITTEST`).
///
/// Respects `metrics.resize_hit_border_px` along the top edge when not maximized, returns
/// `HTMINBUTTON` / `HTMAXBUTTON` (enabling Win11 Snap Layouts) / `HTCLOSE` on caption buttons,
/// and `HTCAPTION` elsewhere in the titlebar.
pub fn hit_test_caption(
    pt: PhysPoint,
    win_rect: PhysRect,
    metrics: &ScaledMetrics,
    layout: &CaptionClusterLayout,
    maximized: bool,
) -> u32 {
    if !win_rect.contains(pt) {
        return HTNOWHERE;
    }

    if !maximized {
        let resize = metrics.resize_hit_border_px.max(1);
        let top_band = win_rect.top + resize;
        if pt.y < top_band {
            if pt.x < win_rect.left + resize {
                return HTTOPLEFT;
            }
            if pt.x >= win_rect.right - resize {
                return HTTOPRIGHT;
            }
            return HTTOP;
        }
    }

    if layout.close_rect.contains(pt) {
        return HTCLOSE;
    }
    if layout.maximize_rect.contains(pt) {
        return HTMAXBUTTON;
    }
    if layout.minimize_rect.contains(pt) {
        return HTMINBUTTON;
    }
    if layout.titlebar_rect.contains(pt) {
        return HTCAPTION;
    }
    HTCLIENT
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::{BarSurfaceKind, CornerMode},
        ui_metrics::{GeometrySpec, WindowThemeState},
    };

    #[test]
    fn hit_test_all_caption_styles_across_dpis_and_negative_monitor_coords() {
        let geom = GeometrySpec::derive_from(CornerMode::Round, ChromeKind::Modern, BarSurfaceKind::Frosted);
        let styles = [
            (CaptionClusterStyle::XpJewels, 21, 21, 21, 0),
            (CaptionClusterStyle::Win7Capsule, 29, 48, 20, 5),
            (CaptionClusterStyle::Win8Flat, 26, 45, 20, 0),
            (CaptionClusterStyle::Win1011Flat, 46, 46, 32, 0),
        ];

        for dpi in [96u32, 120, 144, 192] {
            let metrics = ScaledMetrics::compute(&geom, WindowThemeState::new(true, false, dpi));
            for win_left in [100i32, -1920i32] {
                let win_rect = PhysRect { left: win_left, top: 0, right: win_left + 1200, bottom: 800 };
                for (style, std_w_dip, close_w_dip, h_dip, bot_r_dip) in styles {
                    let layout = CaptionClusterLayout::compute(win_rect, &metrics, style, false);
                    assert_eq!(layout.minimize_rect.width(), DpiSnap::dip_to_px(std_w_dip as f32, dpi));
                    assert_eq!(layout.maximize_rect.width(), DpiSnap::dip_to_px(std_w_dip as f32, dpi));
                    assert_eq!(layout.close_rect.width(), DpiSnap::dip_to_px(close_w_dip as f32, dpi));
                    assert_eq!(layout.close_rect.height(), DpiSnap::dip_to_px(h_dip as f32, dpi));
                    assert_eq!(layout.bottom_radius_px, DpiSnap::dip_to_px(bot_r_dip as f32, dpi));

                    // Top resize strip and corners when restored
                    let y_top = win_rect.top + 1;
                    assert_eq!(hit_test_caption(PhysPoint { x: win_rect.left + 1, y: y_top }, win_rect, &metrics, &layout, false), HTTOPLEFT);
                    assert_eq!(hit_test_caption(PhysPoint { x: win_rect.right - 2, y: y_top }, win_rect, &metrics, &layout, false), HTTOPRIGHT);
                    assert_eq!(hit_test_caption(PhysPoint { x: win_rect.left + 400, y: y_top }, win_rect, &metrics, &layout, false), HTTOP);

                    // Caption buttons below top resize strip (Snap Layouts needs HTMAXBUTTON)
                    let btn_y = layout.close_rect.bottom - 2;
                    let mid = |r: PhysRect| PhysPoint { x: (r.left + r.right) / 2, y: btn_y };
                    assert_eq!(hit_test_caption(mid(layout.minimize_rect), win_rect, &metrics, &layout, false), HTMINBUTTON);
                    assert_eq!(hit_test_caption(mid(layout.maximize_rect), win_rect, &metrics, &layout, false), HTMAXBUTTON);
                    assert_eq!(hit_test_caption(mid(layout.close_rect), win_rect, &metrics, &layout, false), HTCLOSE);

                    // Title area returns HTCAPTION
                    assert_eq!(
                        hit_test_caption(PhysPoint { x: layout.title_rect.left + 20, y: btn_y }, win_rect, &metrics, &layout, false),
                        HTCAPTION
                    );

                    // Maximized disables top resize strip so top-right corner hits HTCLOSE (Fitts's law)
                    let max_layout = CaptionClusterLayout::compute(win_rect, &metrics, style, true);
                    assert_eq!(
                        hit_test_caption(PhysPoint { x: win_rect.right - 1, y: win_rect.top }, win_rect, &metrics, &max_layout, true),
                        HTCLOSE
                    );
                }
            }
        }
    }
}
