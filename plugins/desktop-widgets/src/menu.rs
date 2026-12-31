//! Right-click menu of a widget: kind-specific actions, media transport, size, refresh, hide and Edit Widgets.

use std::path::PathBuf;
use std::ptr::null;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::t;
use winrust_common::widgets::{Cfg, Kind, State, SIZES};
use crate::providers::{apps, cleanup, focus, github, media, notes, screentime, weather};
use crate::window;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn item(menu: HMENU, label: &str, id: u32) {
    let w = wide(label);
    unsafe { AppendMenuW(menu, MF_STRING, id as usize, w.as_ptr()) };
}

unsafe fn kind_items(menu: HMENU, kind: Kind) {
    unsafe {
        match kind {
            Kind::Focus => {
                item(menu, t!("Сбросить таймер", "Reset timer", tw: "重設計時器"), 110);
                item(menu, t!("Сменить режим", "Switch mode", tw: "切換模式"), 111);
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            Kind::Notes => {
                item(menu, t!("Редактировать заметки…", "Edit notes…", tw: "編輯筆記…"), 120);
                item(menu, t!("Убрать выполненные", "Clear completed", tw: "清除已完成"), 121);
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            Kind::Apps => {
                item(menu, t!("Добавить приложение…", "Add app…", tw: "新增應用程式…"), 130);
                let snap = apps::snapshot();
                if !snap.entries.is_empty() {
                    let sub = CreatePopupMenu();
                    for (i, e) in snap.entries.iter().enumerate() {
                        let w = wide(&e.name);
                        AppendMenuW(sub, MF_STRING, 300 + i, w.as_ptr());
                    }
                    let label = wide(t!("Удалить приложение", "Remove app", tw: "移除應用程式"));
                    AppendMenuW(menu, MF_POPUP, sub as usize, label.as_ptr());
                }
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            Kind::ScreenTime => {
                item(menu, t!("Сбросить сегодня", "Reset today", tw: "重設今日"), 140);
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            Kind::Cleanup => {
                item(menu, t!("Проверить временные файлы", "Scan temp files", tw: "掃描暫存檔"), 150);
                item(menu, t!("Очистить временные файлы…", "Clean temp files…", tw: "清理暫存檔…"), 151);
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            _ => {}
        }
    }
}

/// Opens the context menu at the cursor; must run on the UI thread.
pub fn show(hwnd: HWND, kind: Kind) {
    unsafe {
        let cfg = crate::app::cfg();
        let st = *cfg.get(kind);
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        kind_items(menu, kind);
        if kind == Kind::Media {
            let snap = media::snapshot();
            if snap.active {
                let play = if snap.playing { t!("Пауза", "Pause", tw: "暫停") } else { t!("Воспроизвести", "Play", tw: "播放") };
                item(menu, play, 101);
                item(menu, t!("Предыдущий", "Previous", tw: "上一首"), 102);
                item(menu, t!("Следующий", "Next", tw: "下一首"), 103);
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
        }
        let sizes = CreatePopupMenu();
        for (i, sz) in SIZES.iter().enumerate() {
            let w = wide(sz.title());
            let flags = MF_STRING | if *sz == st.size { MF_CHECKED } else { 0 };
            AppendMenuW(sizes, flags, 200 + i, w.as_ptr());
        }
        let size_label = wide(t!("Размер", "Size", tw: "大小"));
        AppendMenuW(menu, MF_POPUP, sizes as usize, size_label.as_ptr());
        item(menu, t!("Обновить", "Refresh", tw: "重新整理"), 1);
        item(menu, t!("Скрыть", "Hide", tw: "隱藏"), 2);
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        item(menu, t!("Настроить виджеты…", "Edit Widgets…", tw: "編輯小工具…"), 3);
        let prev = GetForegroundWindow();
        SetForegroundWindow(hwnd);
        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        let cmd = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, hwnd, null()) as u32;
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if !prev.is_null() && prev != hwnd && IsWindow(prev) != 0 {
            SetForegroundWindow(prev);
        }
        handle(hwnd, kind, cmd, cfg, st);
    }
}

fn handle(hwnd: HWND, kind: Kind, cmd: u32, mut cfg: Cfg, st: State) {
    match cmd {
        101 => media::command(media::Cmd::Toggle),
        102 => media::command(media::Cmd::Prev),
        103 => media::command(media::Cmd::Next),
        110 => focus::reset(),
        111 => focus::cycle_mode(),
        120 => crate::notes_editor::open(hwnd),
        121 => {
            let _ = notes::clear_done();
        }
        130 => apps::pick_and_add(hwnd),
        140 => screentime::reset_today(),
        150 => cleanup::scan(),
        151 => crate::widget_ops::confirm_clean(hwnd),
        300..=311 => apps::remove((cmd - 300) as usize),
        1 => match kind {
            Kind::Weather => weather::refresh(),
            Kind::Notes => notes::reload(),
            Kind::Apps => apps::reload(),
            Kind::Cleanup => cleanup::scan(),
            Kind::GitHub => github::refresh(),
            _ => window::repaint_kind(kind),
        },
        2 => {
            cfg.get_mut(kind).on = false;
            let _ = cfg.save();
        }
        3 => open_settings(),
        200..=202 => {
            if let Some(&sz) = SIZES.get((cmd - 200) as usize) {
                if sz != st.size {
                    cfg.get_mut(kind).size = sz;
                    let _ = cfg.save();
                }
            }
        }
        _ => {}
    }
}

fn settings_exe() -> PathBuf {
    let own = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("rust-settings.exe"))).filter(|p| p.is_file());
    own.unwrap_or_else(winrust_common::install::settings_exe)
}

pub fn open_settings() {
    let exe = settings_exe();
    if !winrust_common::launch::executable_args(&exe, &["widgets"]) {
        let _ = winrust_common::launch::program(&exe.to_string_lossy());
    }
}
