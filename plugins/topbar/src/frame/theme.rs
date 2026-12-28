//! The bar's part of the wallpaper colours: the frame's colour, and Windows' light or dark switches to match.

use std::path::PathBuf;
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::wide;

fn env_file(var: &str, rest: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(|d| PathBuf::from(d).join(rest))
}

/// The frame takes the bar's background, as 0xRRGGBB.
pub fn saved_background() -> Option<u32> {
    let c = winrust_common::style::pal().bg;
    Some(((c & 0xFF) << 16) | (c & 0xFF00) | (c >> 16))
}

/// The stamp of the colours Windows was last switched to match.
const APPLIED: &str = "caelestia-applied.txt";
const BACKUP: &str = "caelestia-theme-backup.txt";
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Switches Windows when the colours changed, whichever program made them.
pub unsafe fn follow_wallpaper() {
    let Some(scheme) = winrust_common::style::wallpaper::refresh() else { return };
    let Some(applied) = env_file("LOCALAPPDATA", APPLIED) else { return };
    if std::fs::read_to_string(&applied).is_ok_and(|s| s == scheme.stamp) {
        return;
    }
    super::log("colours changed");
    back_up();
    set_windows_theme("AppsUseLightTheme", u32::from(scheme.light));
    set_windows_theme("SystemUsesLightTheme", u32::from(scheme.light));
    PostMessageW(HWND_BROADCAST, winrust_common::style::msg(), 0, 0);
    let _ = std::fs::write(applied, scheme.stamp);
}

unsafe fn read_dword(name: &str) -> u32 {
    let (mut value, mut size) = (1u32, 4u32);
    RegGetValueW(HKEY_CURRENT_USER, wide(PERSONALIZE).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut value as *mut u32 as *mut _, &mut size);
    value
}

unsafe fn set_windows_theme(name: &str, value: u32) {
    RegSetKeyValueW(HKEY_CURRENT_USER, wide(PERSONALIZE).as_ptr(), wide(name).as_ptr(), REG_DWORD, &value as *const u32 as *const _, 4);
    let what = wide("ImmersiveColorSet");
    let mut result = 0;
    SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, what.as_ptr() as isize, SMTO_ABORTIFHUNG, 200, &mut result);
}

/// Keeps what the user had before the first change. An existing backup is never overwritten.
unsafe fn back_up() {
    let Some(file) = env_file("LOCALAPPDATA", BACKUP) else { return };
    if !file.exists() {
        let _ = std::fs::write(file, format!("{} {}", read_dword("AppsUseLightTheme"), read_dword("SystemUsesLightTheme")));
    }
}

unsafe fn restore_windows_theme() {
    let Some(file) = env_file("LOCALAPPDATA", BACKUP) else { return };
    let Ok(text) = std::fs::read_to_string(&file) else { return };
    let mut old = text.split_whitespace().filter_map(|v| v.parse::<u32>().ok());
    if let (Some(apps), Some(system)) = (old.next(), old.next()) {
        set_windows_theme("AppsUseLightTheme", apps);
        set_windows_theme("SystemUsesLightTheme", system);
    }
    let _ = std::fs::remove_file(file);
}

/// The style was left, or the bar is being uninstalled.
pub(crate) fn restore() {
    unsafe { restore_windows_theme() };
    if let Some(applied) = env_file("LOCALAPPDATA", APPLIED) {
        let _ = std::fs::remove_file(applied); // switch Windows again when the style comes back
    }
}
