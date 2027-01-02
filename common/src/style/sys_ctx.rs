//! Global system theme environment (`SystemThemeContext`), material tier selection, and broadcast listener.
//!
//! Holds ONLY machine/session-global state (never per-window Active/Inactive or DPI scale).
//! Broadcast listener uses a hidden top-level `WS_OVERLAPPED` window (never `HWND_MESSAGE`)
//! so `WM_SETTINGCHANGE`, `WM_DWMCOLORIZATIONCOLORCHANGED`, `WM_THEMECHANGED`, `WM_POWERBROADCAST`,
//! and `WM_WTSSESSION_CHANGE` are reliably delivered by Windows.

use super::color::{ArgbU32, ColorRef};
use std::sync::{
    Mutex, Once, OnceLock,
    atomic::{AtomicU64, Ordering},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{
            Dwm::DwmGetColorizationColor,
            Gdi::{
                COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
                COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
            },
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Power::{GetSystemPowerStatus, RegisterPowerSettingNotification, SYSTEM_POWER_STATUS},
            RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DispatchMessageW,
            GetMessageW, GetSystemMetrics, InSendMessage, MSG, PostMessageW, RegisterClassW,
            SM_REMOTESESSION, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW, WM_APP,
            WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED,
        },
    },
};

const PERSONALIZE_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
/// `{E00958C0-C213-4ACE-AC77-FECCED2EEEA5}` (`GUID_POWER_SAVING_STATUS` from `wdm.h`).
const GUID_POWER_SAVING_STATUS: GUID = GUID {
    data1: 0xE009_58C0,
    data2: 0xC213,
    data3: 0x4ACE,
    data4: [0xAC, 0x77, 0xFE, 0xCC, 0xED, 0x2E, 0xEE, 0xA5],
};

/// Live Windows high-contrast system colours read from `GetSysColor`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SystemHighContrastPalette {
    pub window: ColorRef,
    pub window_text: ColorRef,
    pub highlight: ColorRef,
    pub highlight_text: ColorRef,
    pub gray_text: ColorRef,
    pub btn_face: ColorRef,
    pub btn_text: ColorRef,
    pub hotlight: ColorRef,
}

impl SystemHighContrastPalette {
    /// Reads live high-contrast palette colours from Win32 `GetSysColor`.
    pub fn read_live() -> Self {
        let sys = |idx| ColorRef::from_raw(unsafe { GetSysColor(idx) });
        Self {
            window: sys(COLOR_WINDOW),
            window_text: sys(COLOR_WINDOWTEXT),
            highlight: sys(COLOR_HIGHLIGHT),
            highlight_text: sys(COLOR_HIGHLIGHTTEXT),
            gray_text: sys(COLOR_GRAYTEXT),
            btn_face: sys(COLOR_BTNFACE),
            btn_text: sys(COLOR_BTNTEXT),
            hotlight: sys(COLOR_HOTLIGHT),
        }
    }
}

/// Effective rendering/material capability tier (no WARP fallback).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MaterialTier {
    /// High-contrast accessibility mode using live system colours only.
    Tier0HighContrast,
    /// Opaque GDI/software-friendly surfaces (RDP, battery saver, transparency off, or GPU fault).
    Tier1OpaqueGdi,
    /// Full hardware-accelerated GPU material pipeline.
    Tier2GpuHw,
}

/// Snapshot of global OS theme and power/session flags.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SystemThemeContext {
    pub high_contrast: bool,
    pub sys_hc_colors: Option<SystemHighContrastPalette>,
    pub enable_transparency: bool,
    pub battery_saver: bool,
    pub remote_session: bool,
    pub reduced_motion: bool,
    pub dwm_colorization: Option<ColorRef>,
    pub apps_use_light_theme: bool,
}

impl SystemThemeContext {
    /// Reads a fresh snapshot directly from Windows APIs (must never be called while holding a lock).
    pub fn read_live() -> Self {
        let high_contrast = super::menus::high_contrast();
        let sys_hc_colors = high_contrast.then(SystemHighContrastPalette::read_live);
        let enable_transparency = crate::reg::get_dword(PERSONALIZE_KEY, "EnableTransparency") != Some(0);
        let apps_use_light_theme = crate::reg::get_dword(PERSONALIZE_KEY, "AppsUseLightTheme") == Some(1);

        let mut pwr: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        let battery_saver = unsafe { GetSystemPowerStatus(&mut pwr) != 0 && (pwr.SystemStatusFlag & 1) != 0 };
        let remote_session = unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 };

        let mut anim: i32 = 1;
        let reduced_motion = unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut anim).cast(), 0) != 0 && anim == 0
        };

        let mut color_argb: u32 = 0;
        let mut opaque_blend: i32 = 0;
        let dwm_colorization = unsafe {
            if DwmGetColorizationColor(&mut color_argb, &mut opaque_blend) == 0 {
                Some(ArgbU32(color_argb).to_colorref_opaque())
            } else {
                None
            }
        };

        Self {
            high_contrast,
            sys_hc_colors,
            enable_transparency,
            battery_saver,
            remote_session,
            reduced_motion,
            dwm_colorization,
            apps_use_light_theme,
        }
    }
}

/// Pure tier resolution from global `SystemThemeContext`, optional user request, and GPU fault state.
pub fn effective_tier(
    ctx: &SystemThemeContext,
    requested: Option<MaterialTier>,
    gpu_faulted: bool,
    allow_hc_override: bool,
) -> MaterialTier {
    if ctx.high_contrast && !allow_hc_override {
        return MaterialTier::Tier0HighContrast;
    }
    if gpu_faulted {
        return match requested {
            Some(MaterialTier::Tier0HighContrast) => MaterialTier::Tier0HighContrast,
            _ => MaterialTier::Tier1OpaqueGdi,
        };
    }
    if let Some(req) = requested {
        return req;
    }
    if ctx.remote_session || ctx.battery_saver || !ctx.enable_transparency {
        return MaterialTier::Tier1OpaqueGdi;
    }
    MaterialTier::Tier2GpuHw
}

static SYS_CTX: OnceLock<Mutex<SystemThemeContext>> = OnceLock::new();
static SYS_CTX_GEN: AtomicU64 = AtomicU64::new(1);

fn slot() -> &'static Mutex<SystemThemeContext> {
    SYS_CTX.get_or_init(|| Mutex::new(SystemThemeContext::read_live()))
}

/// Returns the cached global `SystemThemeContext` snapshot.
pub fn system_theme_context() -> SystemThemeContext {
    *slot().lock().unwrap_or_else(|e| e.into_inner())
}

/// Monotonically increasing generation counter bumped whenever `SystemThemeContext` refreshes.
pub fn system_theme_generation() -> u64 {
    SYS_CTX_GEN.load(Ordering::Acquire)
}

/// Re-reads the live `SystemThemeContext` (outside any lock) and bumps the generation counter.
pub fn refresh_system_theme_context() {
    let fresh = SystemThemeContext::read_live();
    {
        let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
        *guard = fresh;
    }
    SYS_CTX_GEN.fetch_add(1, Ordering::Release);
}

/// Pure: whether a fresh snapshot changes a field the shell's look depends on — DWM colourisation, high
/// contrast and its colours, the tier inputs, the app light/dark theme and reduced motion.
pub fn affects_theme(old: &SystemThemeContext, new: &SystemThemeContext) -> bool {
    old.dwm_colorization != new.dwm_colorization
        || old.high_contrast != new.high_contrast
        || old.sys_hc_colors != new.sys_hc_colors
        || old.enable_transparency != new.enable_transparency
        || old.battery_saver != new.battery_saver
        || old.remote_session != new.remote_session
        || old.reduced_motion != new.reduced_motion
        || old.apps_use_light_theme != new.apps_use_light_theme
}

/// Re-reads the live snapshot and stores it only when a theme-relevant field changed; then bumps the
/// generation counter and broadcasts the style-change message to the other WinRust windows.
/// Returns whether anything changed. Never called with a lock held (the read happens first).
pub fn refresh_if_theme_changed() -> bool {
    let fresh = SystemThemeContext::read_live();
    let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
    if !affects_theme(&guard, &fresh) {
        return false;
    }
    *guard = fresh;
    drop(guard);
    SYS_CTX_GEN.fetch_add(1, Ordering::Release);
    super::broadcast();
    true
}

const WM_DEFERRED_THEME_REFRESH: u32 = WM_APP + 0x41;

unsafe extern "system" fn listener_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DEFERRED_THEME_REFRESH {
        refresh_if_theme_changed();
        return 0;
    }
    if super::notify::is_theme_change_msg(msg, wp, lp)
        || matches!(msg, WM_POWERBROADCAST | WM_WTSSESSION_CHANGE)
    {
        // Defer COM/registry/disk refresh when invoked inside an inter-thread SendMessage
        // to avoid RPC_E_CANTCALLOUT_ININPUTSYNCCALL (0x8001010D).
        if unsafe { InSendMessage() } != 0 {
            let _ = unsafe { PostMessageW(hwnd, WM_DEFERRED_THEME_REFRESH, 0, 0) };
        } else {
            refresh_if_theme_changed();
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Lazily spawns a hidden top-level (`WS_OVERLAPPED`, `0x0`, not `HWND_MESSAGE`) listener thread
/// that tracks OS theme, DWM colourisation, power saver, and RDP session broadcasts.
///
/// Opt-in for UI processes; never spawned automatically in unit tests.
pub fn ensure_system_theme_listener() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("winrust-sys-theme-listener".into())
            .spawn(|| unsafe {
                let class_name: Vec<u16> = "WinRustSysThemeListener\0".encode_utf16().collect();
                let hinst = GetModuleHandleW(std::ptr::null());
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(listener_wndproc),
                    hInstance: hinst,
                    lpszClassName: class_name.as_ptr(),
                    ..std::mem::zeroed()
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    std::ptr::null(),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    return;
                }
                super::notify::allow_theme_reload_uipi(hwnd);
                let _ = RegisterPowerSettingNotification(
                    hwnd,
                    &GUID_POWER_SAVING_STATUS,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                );
                let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
                let mut m: MSG = std::mem::zeroed();
                while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&m);
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normal_ctx() -> SystemThemeContext {
        SystemThemeContext {
            high_contrast: false,
            sys_hc_colors: None,
            enable_transparency: true,
            battery_saver: false,
            remote_session: false,
            reduced_motion: false,
            dwm_colorization: Some(ColorRef::from_rgb(0, 120, 212)),
            apps_use_light_theme: false,
        }
    }

    #[test]
    fn effective_tier_matrix() {
        let base = normal_ctx();
        assert_eq!(effective_tier(&base, None, false, false), MaterialTier::Tier2GpuHw);
        assert_eq!(effective_tier(&base, Some(MaterialTier::Tier1OpaqueGdi), false, false), MaterialTier::Tier1OpaqueGdi);

        // High contrast always wins unless allow_hc_override is explicitly true
        let hc = SystemThemeContext { high_contrast: true, ..base };
        assert_eq!(effective_tier(&hc, None, false, false), MaterialTier::Tier0HighContrast);
        assert_eq!(effective_tier(&hc, Some(MaterialTier::Tier2GpuHw), false, false), MaterialTier::Tier0HighContrast);
        assert_eq!(effective_tier(&hc, None, false, true), MaterialTier::Tier2GpuHw);

        // Degraded environment flags downgrade default to Tier1OpaqueGdi, but explicit user request overrides
        for degraded in [
            SystemThemeContext { remote_session: true, ..base },
            SystemThemeContext { battery_saver: true, ..base },
            SystemThemeContext { enable_transparency: false, ..base },
        ] {
            assert_eq!(effective_tier(&degraded, None, false, false), MaterialTier::Tier1OpaqueGdi);
            assert_eq!(effective_tier(&degraded, Some(MaterialTier::Tier2GpuHw), false, false), MaterialTier::Tier2GpuHw);
        }

        // GPU fault always prevents Tier2GpuHw
        assert_eq!(effective_tier(&base, None, true, false), MaterialTier::Tier1OpaqueGdi);
        assert_eq!(effective_tier(&base, Some(MaterialTier::Tier2GpuHw), true, false), MaterialTier::Tier1OpaqueGdi);
    }

    #[test]
    fn only_a_changed_snapshot_broadcasts() {
        let base = normal_ctx();
        assert!(!affects_theme(&base, &base));
        let hc = SystemHighContrastPalette {
            window: ColorRef::from_rgb(1, 1, 1),
            window_text: ColorRef::from_rgb(2, 2, 2),
            highlight: ColorRef::from_rgb(3, 3, 3),
            highlight_text: ColorRef::from_rgb(4, 4, 4),
            gray_text: ColorRef::from_rgb(5, 5, 5),
            btn_face: ColorRef::from_rgb(6, 6, 6),
            btn_text: ColorRef::from_rgb(7, 7, 7),
            hotlight: ColorRef::from_rgb(8, 8, 8),
        };
        for changed in [
            SystemThemeContext { dwm_colorization: Some(ColorRef::from_rgb(1, 2, 3)), ..base },
            SystemThemeContext { dwm_colorization: None, ..base },
            SystemThemeContext { high_contrast: true, ..base },
            SystemThemeContext { sys_hc_colors: Some(hc), ..base },
            SystemThemeContext { enable_transparency: false, ..base },
            SystemThemeContext { battery_saver: true, ..base },
            SystemThemeContext { remote_session: true, ..base },
            SystemThemeContext { reduced_motion: true, ..base },
            SystemThemeContext { apps_use_light_theme: true, ..base },
        ] {
            assert!(affects_theme(&base, &changed), "{changed:?}");
            assert!(affects_theme(&changed, &base), "{changed:?}");
        }
    }

    #[test]
    fn refresh_bumps_generation() {
        let g0 = system_theme_generation();
        let _ = system_theme_context();
        refresh_system_theme_context();
        assert!(system_theme_generation() > g0);
    }
}
