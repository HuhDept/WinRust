//! The windows Alt+Tab lists, with those of the other virtual desktops when Windows is set to show them.

use super::{*, exe::on_the_list};
use windows::Win32::{System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance}, UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager}};

/// The windows of Alt+Tab, front to back: those `collect` finds, and those of the other virtual desktops when Windows'
/// own setting (Settings, Multitasking) asks Alt+Tab for all desktops (#3738). Without the value: this desktop only.
pub(crate) unsafe fn alt_tab_windows() -> Vec<HWND> {
    unsafe extern "system" fn every(h: HWND, lp: LPARAM) -> i32 {
        (*(lp as *mut Vec<HWND>)).push(h);
        1
    }
    let all = i18n::reg::get_dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "VirtualDesktopAltTabFilter") == Some(0);
    // made anew each time: one kept over a restart of Explorer would ask the shell that is gone
    let desktops: Option<IVirtualDesktopManager> = if all { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER).ok() } else { None };
    let elsewhere = |h: HWND| desktops.as_ref().is_some_and(|d| d.IsWindowOnCurrentVirtualDesktop(windows::Win32::Foundation::HWND(h)).is_ok_and(|here| !here.as_bool()));
    let mut v: Vec<HWND> = Vec::new();
    EnumWindows(Some(every), &mut v as *mut _ as LPARAM);
    v.retain(|&h| on_the_list(h, elsewhere));
    v
}

/// Windows of every virtual desktop for Task View, each with the desktop it lives on (None when Windows
/// does not say). Cloaked windows of other desktops count here; windows of this process do not.
pub(crate) unsafe fn all_desktop_windows() -> Vec<(HWND, Option<[u8; 16]>)> {
    unsafe extern "system" fn every(h: HWND, lp: LPARAM) -> i32 {
        (*(lp as *mut Vec<HWND>)).push(h);
        1
    }
    let desktops: Option<IVirtualDesktopManager> = CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER).ok();
    let elsewhere = |h: HWND| desktops.as_ref().is_some_and(|d| d.IsWindowOnCurrentVirtualDesktop(windows::Win32::Foundation::HWND(h)).is_ok_and(|here| !here.as_bool()));
    let mut v: Vec<HWND> = Vec::new();
    EnumWindows(Some(every), &mut v as *mut _ as LPARAM);
    let mine = windows_sys::Win32::System::Threading::GetCurrentProcessId();
    let mut out = Vec::new();
    for h in v {
        let mut pid = 0u32;
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(h, &mut pid);
        if pid == mine || !on_the_list(h, elsewhere) {
            continue;
        }
        let id = desktops.as_ref().and_then(|d| d.GetWindowDesktopId(windows::Win32::Foundation::HWND(h)).ok()).map(guid_bytes);
        out.push((h, id));
    }
    out
}

fn guid_bytes(g: windows::core::GUID) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[0..4].copy_from_slice(&g.data1.to_le_bytes());
    b[4..6].copy_from_slice(&g.data2.to_le_bytes());
    b[6..8].copy_from_slice(&g.data3.to_le_bytes());
    b[8..16].copy_from_slice(&g.data4);
    b
}

/// A cloaked window is not on screen. The shell also cloaks the windows of the other desktops: those count when asked for.
pub(super) fn out_of_sight(cloaked: u32, elsewhere: impl FnOnce() -> bool) -> bool {
    const DWM_CLOAKED_SHELL: u32 = 2;
    cloaked != 0 && !(cloaked == DWM_CLOAKED_SHELL && elsewhere())
}

#[cfg(test)]
mod tests {
    use super::out_of_sight;

    #[test]
    fn only_the_shells_cloak_hides_a_window_of_another_desktop() {
        assert!(!out_of_sight(0, || unreachable!("a window on screen needs no question")));
        assert!(!out_of_sight(2, || true));
        assert!(out_of_sight(2, || false)); // a suspended Store app
        assert!(out_of_sight(1, || true)); // the app hides it itself
    }
}
