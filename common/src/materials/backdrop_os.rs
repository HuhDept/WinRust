//! OS backdrop selection and Win32 application across Windows 10 1809 through Windows 11 25H2.
//!
//! Strictly pure Win32 (`DwmSetWindowAttribute` / `SetWindowCompositionAttribute`):
//! no WinRT, no `Windows.UI.Composition`, no `DispatcherQueueController`, and no `HostBackdropBrush`.

use super::loader::load_backdrop_dlls;
use crate::style::color::ColorRef;
use crate::style::sys_ctx::MaterialTier;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::HWND;

/// Windows 11 21H2 initial build number.
pub const WIN11_21H2_BUILD: u32 = 22000;
/// Windows 11 22H2 build number (`DWMWA_SYSTEMBACKDROP_TYPE` supported).
pub const WIN11_22H2_BUILD: u32 = 22621;

/// `DWMWA_SYSTEMBACKDROP_TYPE` attribute ID (Windows 11 22H2+).
pub const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
/// `DWMSBT_NONE` (disables system backdrop).
pub const DWMSBT_NONE: u32 = 1;
/// `DWMSBT_MAINWINDOW` (standard Mica).
pub const DWMSBT_MAINWINDOW: u32 = 2;
/// `DWMSBT_TRANSIENTWINDOW` (Acrylic).
pub const DWMSBT_TRANSIENTWINDOW: u32 = 3;
/// `DWMSBT_TABBEDWINDOW` (Mica Alt).
pub const DWMSBT_TABBEDWINDOW: u32 = 4;

/// `WCA_ACCENT_POLICY` attribute ID for `SetWindowCompositionAttribute`.
pub const WCA_ACCENT_POLICY: u32 = 19;
/// `ACCENT_DISABLED`.
pub const ACCENT_DISABLED: u32 = 0;
/// `ACCENT_ENABLE_BLURBEHIND` (Win10 Aero blur without drag lag).
pub const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
/// `ACCENT_ENABLE_ACRYLICBLURBEHIND` (Win10 Acrylic blur).
pub const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

/// Default alpha byte for Win10 Acrylic tint when synthesized from a fallback background.
pub const DEFAULT_WIN10_ACRYLIC_ALPHA: u8 = 0xCC;
/// Explicit dark-blue Aero Glass tint for Windows 10 `ACCENT_ENABLE_ACRYLICBLURBEHIND`.
pub const WIN10_AERO_TINT: ColorRef = ColorRef::from_rgb(28, 52, 78);

/// Material backdrop requested by a resolved theme preset.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BackdropRequest {
    None,
    AeroGlass,
    Acrylic,
    Mica,
    MicaAlt,
}

/// Concrete OS-level backdrop action selected for a window.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OsBackdropAction {
    /// Remove OS backdrop attributes.
    Clear,
    /// Apply `DWMWA_SYSTEMBACKDROP_TYPE` with the given `DWMSBT_*` constant (Win11 22H2+).
    DwmSystemBackdrop(u32),
    /// Apply Win10 `ACCENT_ENABLE_BLURBEHIND` (lag-free window drag).
    Win10AccentBlurBehind,
    /// Apply Win10 `ACCENT_ENABLE_ACRYLICBLURBEHIND` with an `0xAABBGGRR` tint.
    Win10AccentAcrylic { abgr_tint: u32 },
    /// Render an opaque solid background (Tier 0/1, Win11 21H2 non-Mica, or Win10 Acrylic during sizemove).
    OpaqueFallback(ColorRef),
    /// Paint from the generational Mica wallpaper cache (`mica_v1.<gen>.bin`).
    MicaCacheOverlay,
}

/// Encodes a GDI `ColorRef` (`0x00BBGGRR`) plus `alpha` into Win32 `0xAABBGGRR` accent tint order.
#[inline]
pub const fn colorref_to_abgr(color: ColorRef, alpha: u8) -> u32 {
    ((alpha as u32) << 24) | (color.raw() & 0x00FF_FFFF)
}

/// Pure OS backdrop decision matrix covering Windows 10, Windows 11 21H2, and Windows 11 22H2+.
pub const fn select_os_backdrop(
    win_build: u32,
    request: BackdropRequest,
    tier: MaterialTier,
    in_sizemove: bool,
    custom_mica_tint: bool,
    fallback_bg: ColorRef,
) -> OsBackdropAction {
    if matches!(request, BackdropRequest::None) {
        return OsBackdropAction::Clear;
    }
    if matches!(tier, MaterialTier::Tier0HighContrast | MaterialTier::Tier1OpaqueGdi) {
        return OsBackdropAction::OpaqueFallback(fallback_bg);
    }

    if win_build >= WIN11_22H2_BUILD {
        match request {
            BackdropRequest::Mica if !custom_mica_tint => OsBackdropAction::DwmSystemBackdrop(DWMSBT_MAINWINDOW),
            BackdropRequest::MicaAlt if !custom_mica_tint => OsBackdropAction::DwmSystemBackdrop(DWMSBT_TABBEDWINDOW),
            BackdropRequest::Mica | BackdropRequest::MicaAlt => OsBackdropAction::MicaCacheOverlay,
            BackdropRequest::Acrylic | BackdropRequest::AeroGlass => {
                OsBackdropAction::DwmSystemBackdrop(DWMSBT_TRANSIENTWINDOW)
            }
            BackdropRequest::None => OsBackdropAction::Clear,
        }
    } else if win_build >= WIN11_21H2_BUILD {
        match request {
            BackdropRequest::Mica | BackdropRequest::MicaAlt => OsBackdropAction::MicaCacheOverlay,
            BackdropRequest::Acrylic | BackdropRequest::AeroGlass => OsBackdropAction::OpaqueFallback(fallback_bg),
            BackdropRequest::None => OsBackdropAction::Clear,
        }
    } else {
        match request {
            BackdropRequest::AeroGlass if in_sizemove => OsBackdropAction::OpaqueFallback(fallback_bg),
            BackdropRequest::AeroGlass => OsBackdropAction::Win10AccentAcrylic {
                abgr_tint: colorref_to_abgr(WIN10_AERO_TINT, DEFAULT_WIN10_ACRYLIC_ALPHA),
            },
            BackdropRequest::Acrylic if in_sizemove => OsBackdropAction::OpaqueFallback(fallback_bg),
            BackdropRequest::Acrylic => OsBackdropAction::Win10AccentAcrylic {
                abgr_tint: colorref_to_abgr(fallback_bg, DEFAULT_WIN10_ACRYLIC_ALPHA),
            },
            BackdropRequest::Mica | BackdropRequest::MicaAlt => OsBackdropAction::MicaCacheOverlay,
            BackdropRequest::None => OsBackdropAction::Clear,
        }
    }
}

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    data: *mut AccentPolicy,
    size: usize,
}

fn set_accent_policy(hwnd: HWND, state: u32, flags: u32, gradient_color: u32) -> bool {
    let Some(swca) = load_backdrop_dlls().set_window_composition_attribute else {
        return false;
    };
    let mut policy = AccentPolicy {
        state,
        flags,
        gradient_color,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        data: &raw mut policy,
        size: size_of::<AccentPolicy>(),
    };
    unsafe { swca(hwnd, (&raw mut data).cast::<c_void>()) != 0 }
}

fn set_dwm_system_backdrop(hwnd: HWND, backdrop_type: u32) -> bool {
    let Some(dwm_set) = load_backdrop_dlls().dwm_set_window_attribute else {
        return false;
    };
    let hr = unsafe {
        dwm_set(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&raw const backdrop_type).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    hr == 0
}

/// Applies `action` to `hwnd` using lazily loaded Win32 functions without panicking on `E_INVALIDARG`.
pub fn apply_os_backdrop(hwnd: isize, action: OsBackdropAction) -> bool {
    if hwnd == 0 {
        return false;
    }
    let hwnd = hwnd as HWND;
    match action {
        OsBackdropAction::Clear => {
            let dwm_ok = set_dwm_system_backdrop(hwnd, DWMSBT_NONE);
            let accent_ok = set_accent_policy(hwnd, ACCENT_DISABLED, 0, 0);
            dwm_ok || accent_ok
        }
        OsBackdropAction::DwmSystemBackdrop(kind) => set_dwm_system_backdrop(hwnd, kind),
        OsBackdropAction::Win10AccentBlurBehind => {
            // Clear any residual Win11 DWMSBT_* attribute so WCA_ACCENT_POLICY owns the blur behind
            // WS_EX_LAYERED / UpdateLayeredWindow surfaces across both Windows 10 and Windows 11.
            let _ = set_dwm_system_backdrop(hwnd, DWMSBT_NONE);
            set_accent_policy(hwnd, ACCENT_ENABLE_BLURBEHIND, 0, 0)
        }
        OsBackdropAction::Win10AccentAcrylic { abgr_tint } => {
            set_accent_policy(hwnd, ACCENT_ENABLE_ACRYLICBLURBEHIND, 2, abgr_tint)
        }
        OsBackdropAction::OpaqueFallback(_) | OsBackdropAction::MicaCacheOverlay => {
            let _ = set_dwm_system_backdrop(hwnd, DWMSBT_NONE);
            let _ = set_accent_policy(hwnd, ACCENT_DISABLED, 0, 0);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BG: ColorRef = ColorRef::from_rgb(0x20, 0x24, 0x2B);

    #[test]
    fn win10_backdrop_matrix_handles_aero_acrylic_sizemove_and_mica() {
        assert_eq!(
            select_os_backdrop(19045, BackdropRequest::AeroGlass, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::Win10AccentAcrylic {
                abgr_tint: colorref_to_abgr(WIN10_AERO_TINT, DEFAULT_WIN10_ACRYLIC_ALPHA)
            }
        );
        assert_eq!(
            select_os_backdrop(19045, BackdropRequest::AeroGlass, MaterialTier::Tier2GpuHw, true, false, BG),
            OsBackdropAction::OpaqueFallback(BG)
        );
        assert_eq!(
            select_os_backdrop(19045, BackdropRequest::Acrylic, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::Win10AccentAcrylic {
                abgr_tint: colorref_to_abgr(BG, DEFAULT_WIN10_ACRYLIC_ALPHA)
            }
        );
        assert_eq!(
            select_os_backdrop(19045, BackdropRequest::Acrylic, MaterialTier::Tier2GpuHw, true, false, BG),
            OsBackdropAction::OpaqueFallback(BG)
        );
        assert_eq!(
            select_os_backdrop(19045, BackdropRequest::Mica, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::MicaCacheOverlay
        );
    }

    #[test]
    fn win11_22h2_backdrop_matrix_routes_standard_and_custom_mica() {
        assert_eq!(
            select_os_backdrop(22621, BackdropRequest::Mica, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::DwmSystemBackdrop(DWMSBT_MAINWINDOW)
        );
        assert_eq!(
            select_os_backdrop(22621, BackdropRequest::MicaAlt, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::DwmSystemBackdrop(DWMSBT_TABBEDWINDOW)
        );
        assert_eq!(
            select_os_backdrop(22621, BackdropRequest::Mica, MaterialTier::Tier2GpuHw, false, true, BG),
            OsBackdropAction::MicaCacheOverlay
        );
        assert_eq!(
            select_os_backdrop(26100, BackdropRequest::Acrylic, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::DwmSystemBackdrop(DWMSBT_TRANSIENTWINDOW)
        );
        assert_eq!(
            select_os_backdrop(26100, BackdropRequest::AeroGlass, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::DwmSystemBackdrop(DWMSBT_TRANSIENTWINDOW)
        );
    }

    #[test]
    fn win11_21h2_avoids_undocumented_1029_and_falls_back_cleanly() {
        assert_eq!(
            select_os_backdrop(22000, BackdropRequest::Mica, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::MicaCacheOverlay
        );
        assert_eq!(
            select_os_backdrop(22000, BackdropRequest::Acrylic, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::OpaqueFallback(BG)
        );
        assert_eq!(
            select_os_backdrop(22000, BackdropRequest::AeroGlass, MaterialTier::Tier2GpuHw, false, false, BG),
            OsBackdropAction::OpaqueFallback(BG)
        );
    }

    #[test]
    fn tier0_and_tier1_always_resolve_to_opaque_fallback() {
        for tier in [MaterialTier::Tier0HighContrast, MaterialTier::Tier1OpaqueGdi] {
            for req in [
                BackdropRequest::AeroGlass,
                BackdropRequest::Acrylic,
                BackdropRequest::Mica,
                BackdropRequest::MicaAlt,
            ] {
                assert_eq!(
                    select_os_backdrop(26100, req, tier, false, false, BG),
                    OsBackdropAction::OpaqueFallback(BG)
                );
            }
        }
        assert_eq!(
            select_os_backdrop(26100, BackdropRequest::None, MaterialTier::Tier1OpaqueGdi, false, false, BG),
            OsBackdropAction::Clear
        );
    }
}
