//! System tray icon, tray popup menu, and per-widget right-click popup menu.

use crate::gdi::wide;
use crate::grid::WidgetSize;
use crate::widget_win::WidgetEvent;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_TOGGLE_EDIT: u32 = WM_APP + 2;

pub enum TrayCmd { Edit, Align, Hide, Sync, Quit }

pub fn add_tray_icon(hwnd: HWND) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        let tip = wide("DeskGrid \u{2014} Desktop Widgets");
        let n = tip.len().min(nid.szTip.len());
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

pub fn remove_tray_icon(hwnd: HWND) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

pub fn show_tray_menu(hwnd: HWND) -> Option<TrayCmd> {
    unsafe {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() { return None; }
        append(hmenu, 1, "Edit Widgets\u{2026}");
        append(hmenu, 2, "Align All to Grid");
        append(hmenu, 3, "Show / Hide Widgets");
        append(hmenu, 4, "Sync with Oxid Now");
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        append(hmenu, 5, "Quit DeskGrid");
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(hmenu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, hwnd, null()) as usize;
        DestroyMenu(hmenu);
        match cmd {
            1 => Some(TrayCmd::Edit),
            2 => Some(TrayCmd::Align),
            3 => Some(TrayCmd::Hide),
            4 => Some(TrayCmd::Sync),
            5 => Some(TrayCmd::Quit),
            _ => None,
        }
    }
}

pub fn show_widget_menu(hwnd: HWND, id: &str) -> Option<WidgetEvent> {
    unsafe {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() { return None; }
        append(hmenu, 1, "Edit Widgets\u{2026}");
        append(hmenu, 2, "Align All to Grid");
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        append(hmenu, 10, "Small");
        append(hmenu, 11, "Medium");
        append(hmenu, 12, "Large");
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        append(hmenu, 20, "Remove Widget");
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(hmenu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, hwnd, null()) as usize;
        DestroyMenu(hmenu);
        match cmd {
            1 => Some(WidgetEvent::EnterEdit),
            2 => Some(WidgetEvent::AlignAll),
            10 => Some(WidgetEvent::SetSize(id.into(), WidgetSize::Small)),
            11 => Some(WidgetEvent::SetSize(id.into(), WidgetSize::Medium)),
            12 => Some(WidgetEvent::SetSize(id.into(), WidgetSize::Large)),
            20 => Some(WidgetEvent::Remove(id.into())),
            _ => None,
        }
    }
}

unsafe fn append(hmenu: HMENU, id: usize, label: &str) {
    let w = wide(label);
    unsafe { AppendMenuW(hmenu, MF_STRING, id, w.as_ptr()) };
}
