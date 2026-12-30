//! Aero Peek module (24H2-safe, no SetCloak, no PrintWindow default).
//! Re-exports and click-through overlay style constants.

mod desktop_bg;
mod sheets;

pub use desktop_bg::{
    adjust_source_rect, resolve_desktop_bg_source, DesktopBgSource, VirtualDesktopOrigin,
};
pub use sheets::{filter_peek_sheets, WindowCandidate};

// Extended styles for a click-through, topmost, non-activating peek overlay sheet.
pub const PEEK_OVERLAY_EX_STYLE: u32 =
    0x00080000 // WS_EX_LAYERED
    | 0x00000020 // WS_EX_TRANSPARENT
    | 0x00000008 // WS_EX_TOPMOST
    | 0x00000080 // WS_EX_TOOLWINDOW
    | 0x08000000; // WS_EX_NOACTIVATE

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjust_source_rect_subtracts_origin() {
        // SM_XVIRTUALSCREEN = -1920, SM_YVIRTUALSCREEN = 0 (monitor to the right)
        let origin = VirtualDesktopOrigin { x: -1920, y: 0 };
        let mon_rect = (0, 0, 1920, 1080);
        assert_eq!(
            adjust_source_rect(mon_rect, origin),
            (1920, 0, 3840, 1080)
        );
    }

    #[test]
    fn adjust_source_rect_negative_origin() {
        let origin = VirtualDesktopOrigin { x: -1920, y: -1080 };
        let mon_rect = (-1920, -1080, 0, 0);
        assert_eq!(
            adjust_source_rect(mon_rect, origin),
            (0, 0, 1920, 1080)
        );
    }

    #[test]
    fn resolve_desktop_bg_source_dwm_live_thumbnail_when_size_positive() {
        let source = resolve_desktop_bg_source(Some((1920, 1080)), Some(0x00010002), false);
        assert!(matches!(
            source,
            DesktopBgSource::DwmLiveThumbnail { host_hwnd } if host_hwnd == 0x00010002
        ));
    }

    #[test]
    fn resolve_desktop_bg_source_fallback_when_progman_returns_zero_size() {
        // Progman returns 0x0 -> fall through to ram/solid
        let source = resolve_desktop_bg_source(Some((0, 0)), Some(0x00010002), true);
        assert_eq!(source, DesktopBgSource::WallpaperRamFallback);

        let source = resolve_desktop_bg_source(Some((0, 0)), None, false);
        assert_eq!(source, DesktopBgSource::SolidFallback);
    }

    #[test]
    fn resolve_desktop_bg_source_no_thumb_size_uses_ram_or_solid() {
        let source = resolve_desktop_bg_source(None, None, true);
        assert_eq!(source, DesktopBgSource::WallpaperRamFallback);

        let source = resolve_desktop_bg_source(None, None, false);
        assert_eq!(source, DesktopBgSource::SolidFallback);
    }

    #[test]
    fn filter_peek_sheets_excludes_cloaked_toolwindow_topbar_self_overlay_minimized() {
        let valid = WindowCandidate {
            hwnd: 1,
            cloaked: false,
            is_toolwindow: false,
            is_topbar_or_flyout: false,
            is_self_overlay: false,
            minimized: false,
            frame_bounds: (0, 0, 100, 100),
        };
        let cloaked = WindowCandidate { cloaked: true, ..valid.clone() };
        let tool = WindowCandidate { is_toolwindow: true, ..valid.clone() };
        let topbar = WindowCandidate { is_topbar_or_flyout: true, ..valid.clone() };
        let self_ov = WindowCandidate { is_self_overlay: true, ..valid.clone() };
        let min = WindowCandidate { minimized: true, ..valid };

        let sheets = filter_peek_sheets(&[cloaked, tool, topbar, self_ov, min, valid.clone()]);
        assert_eq!(sheets, vec![(0, 0, 100, 100)]);
    }
}
