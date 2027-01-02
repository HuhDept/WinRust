use crate::native::*;
use std::path::PathBuf;
use std::process::Command;

#[link(name = "user32")]
unsafe extern "system" {
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, item: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: Handle,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: Handle,
        rect: *const Rect,
    ) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn GetCursorPos(pt: *mut Point) -> i32;
}

fn find_rust_settings() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for rel in ["rust-settings.exe", "../rust-settings/rust-settings.exe"] {
            let candidate = dir.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let installed = winrust_common::install::component_exe_paths("rust-settings");
    installed.into_iter().find(|p| p.is_file())
}

pub fn open() {
    let spawned = if let Some(exe) = find_rust_settings() {
        Command::new(exe).arg("voice-input").spawn().is_ok()
    } else {
        Command::new("rust-settings.exe").arg("voice-input").spawn().is_ok()
    };
    if !spawned {
        let msg = t!(
            "Откройте Настройки WinRust → Звук → Голосовой ввод, чтобы выбрать и скачать язык.",
            "Open WinRust Settings -> Sound -> Voice Input to choose and download a language.",
            tw: "請開啟 WinRust 設定 → 音效 → 語音輸入，以選取並下載語言。",
            zh: "请打开 WinRust 设置 → 声音 → 语音输入，以选择并下载语言。"
        );
        let title = t!("Voice Input", "Voice Input", tw: "語音輸入", zh: "语音输入");
        unsafe {
            MessageBoxW(0, wide(msg).as_ptr(), wide(title).as_ptr(), 0x40);
        }
    }
}

pub fn show_menu(hwnd: Handle) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu == 0 {
            open();
            return;
        }
        let settings_label = t!("Настройки", "Settings", tw: "設定", zh: "设置");
        let exit_label = t!("Выход", "Exit", tw: "結束", zh: "退出");
        AppendMenuW(menu, 0, 1, wide(settings_label).as_ptr());
        AppendMenuW(menu, 0, 2, wide(exit_label).as_ptr());
        let mut pt = Point::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, 0x0100 | 0x0002, pt.x, pt.y, 0, hwnd, std::ptr::null());
        DestroyMenu(menu);
        match cmd {
            1 => open(),
            2 => crate::app::shutdown(),
            _ => (),
        }
    }
}
