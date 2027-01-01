//! Desktop background source resolution for Aero Peek (24H2-safe).
//! No `SetCloak`, no `PrintWindow` as default.

/// Origin of the virtual desktop screen coordinates.
/// Used for `rcSource` of DWM Thumbnail when monitors have negative coordinates
/// (e.g. a monitor to the left/above the primary).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualDesktopOrigin {
    pub x: i32,
    pub y: i32,
}

/// Adjusts a monitor rectangle by subtracting the virtual desktop origin,
/// suitable for `rcSource` of DWM Thumbnail.
pub fn adjust_source_rect(
    mon_rect: (i32, i32, i32, i32),
    origin: VirtualDesktopOrigin,
) -> (i32, i32, i32, i32) {
    let (left, top, right, bottom) = mon_rect;
    (
        left - origin.x,
        top - origin.y,
        right - origin.x,
        bottom - origin.y,
    )
}

/// Source of the desktop background shown behind Aero Peek glass sheets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopBgSource {
    /// Live DWM thumbnail of Progman/WorkerW (Raised Desktop compatible, 24H2/25H2).
    DwmLiveThumbnail { host_hwnd: isize },
    /// Wallpaper kept in RAM (0 I/O on hover).
    WallpaperRamFallback,
    /// Solid color fallback.
    SolidFallback,
}

/// Resolves the desktop background source.
/// Level 1: DWM live thumbnail of Progman/WorkerW only if `thumb_size > (0, 0)`.
/// Level 2: WallpaperRamFallback (RAM, 0 I/O).
/// Level 3: SolidFallback.
pub fn resolve_desktop_bg_source(
    thumb_size: Option<(i32, i32)>,
    host_hwnd: Option<isize>,
    has_ram_wallpaper: bool,
) -> DesktopBgSource {
    if let Some((w, h)) = thumb_size {
        if w > 0 && h > 0 {
            if let Some(hwnd) = host_hwnd {
                return DesktopBgSource::DwmLiveThumbnail { host_hwnd: hwnd };
            }
        }
    }
    if has_ram_wallpaper {
        return DesktopBgSource::WallpaperRamFallback;
    }
    DesktopBgSource::SolidFallback
}
