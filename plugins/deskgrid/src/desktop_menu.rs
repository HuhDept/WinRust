//! Per-user HKCU desktop right-click context menu ("Widgets") and auto-start registration.
//! Writes only under HKEY_CURRENT_USER — never requires elevation or UAC.

use crate::gdi::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::*;

const MENU_KEY: &str = r"Software\Classes\DesktopBackground\Shell\DeskGridWidgets";
const CMD_KEY: &str = r"Software\Classes\DesktopBackground\Shell\DeskGridWidgets\command";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VAL: &str = "DeskGrid";

pub fn exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn install_desktop_menu() {
    let exe = exe_path();
    if exe.is_empty() {
        return;
    }
    set_reg_sz(MENU_KEY, "", "Widgets");
    set_reg_sz(MENU_KEY, "MUIVerb", "Widgets");
    set_reg_sz(MENU_KEY, "Icon", &format!("{exe},0"));
    set_reg_sz(MENU_KEY, "Position", "Top");
    set_reg_sz(CMD_KEY, "", &format!("\"{exe}\" --edit"));
}

pub fn remove_desktop_menu() {
    let key = wide(MENU_KEY);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr());
    }
}

pub fn is_startup_enabled() -> bool {
    let key = wide(RUN_KEY);
    let val = wide(RUN_VAL);
    let mut size = 0u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut size,
        )
    };
    rc == 0 && size > 2
}

pub fn set_startup_enabled(enable: bool) {
    if enable {
        let exe = exe_path();
        if !exe.is_empty() {
            set_reg_sz(RUN_KEY, RUN_VAL, &format!("\"{exe}\""));
        }
    } else {
        let key = wide(RUN_KEY);
        let val = wide(RUN_VAL);
        let mut hkey: HKEY = null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) == 0 {
                let _ = RegDeleteValueW(hkey, val.as_ptr());
                RegCloseKey(hkey);
            }
        }
    }
}

fn set_reg_sz(subkey: &str, name: &str, value: &str) {
    let sk = wide(subkey);
    let mut hkey: HKEY = null_mut();
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sk.as_ptr(),
            0,
            null(),
            0,
            KEY_SET_VALUE,
            null(),
            &mut hkey,
            null_mut(),
        ) == 0
        {
            let vn = wide(name);
            let data = wide(value);
            let _ = RegSetValueExW(
                hkey,
                vn.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            );
            RegCloseKey(hkey);
        }
    }
}
