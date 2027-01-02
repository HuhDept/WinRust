mod messages;
mod window;
use crate::{
    catalog::{self, LanguageEntry},
    download, engine,
    native::*,
    theme, ui_language,
};
use messages::wnd;
use std::cell::RefCell;
use window::{create, layout};

const LANGUAGE: usize = 102;
const DOWNLOAD: usize = 103;
const USE: usize = 104;
const CLOSE: usize = 105;
const EXIT: usize = 106;
const REMOVE: usize = 107;
const DETAIL: usize = 110;
const STATUS: usize = 111;
const UI_LANGUAGE: usize = 112;
const SETTINGS_PROGRESS: u32 = 0x8010;
const SETTINGS_DONE: u32 = 0x8011;
const CB_ADDSTRING: u32 = 0x0143;
const CB_SETCURSEL: u32 = 0x014e;
const CB_GETCURSEL: u32 = 0x0147;

struct Window {
    hwnd: Handle,
    language: Handle,
    ui_language: Handle,
    detail: Handle,
    status: Handle,
    download: Handle,
    apply: Handle,
    remove: Handle,
    exit: Handle,
    downloading: bool,
}
thread_local! { static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) }; }

#[link(name = "user32")]
unsafe extern "system" {
    fn GetParent(hwnd: Handle) -> Handle;
    fn GetDlgCtrlID(hwnd: Handle) -> i32;
    fn RedrawWindow(hwnd: Handle, rect: *const Rect, region: Handle, flags: u32) -> i32;
    fn GetDlgItem(hwnd: Handle, id: i32) -> Handle;
}

fn set(h: Handle, s: &str) {
    unsafe {
        SetWindowTextW(h, wide(s).as_ptr());
        let id = GetDlgCtrlID(h);
        if id == DETAIL as i32 || id == STATUS as i32 {
            RedrawWindow(GetParent(h), std::ptr::null(), 0, 0x0185);
        }
    }
}

fn send(h: Handle, m: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, m, w, l) }
}

fn enable(h: Handle, yes: bool) {
    unsafe { EnableWindow(h, yes as i32); }
}

fn add(h: Handle, s: &str) {
    send(h, CB_ADDSTRING, 0, wide(s).as_ptr() as isize);
}

fn selected(h: Handle) -> Option<usize> {
    usize::try_from(send(h, CB_GETCURSEL, 0, 0)).ok()
}

fn fill_languages(h: Handle, index: usize) {
    send(h, 0x014b, 0, 0);
    let installed_tag = t!("Скачано", "Downloaded", tw: "已下載", zh: "已下载");
    let available_tag = t!("Доступно", "Available", tw: "可下載", zh: "可下载");
    for entry in catalog::languages() {
        let badge = if catalog::is_installed(entry) { installed_tag } else { available_tag };
        add(h, &format!("{} ({}) · {}", entry.name, entry.code, badge));
    }
    let clamped = index.min(catalog::languages().len().saturating_sub(1));
    send(h, CB_SETCURSEL, clamped, 0);
}

fn current(w: &Window) -> &'static LanguageEntry {
    let langs = catalog::languages();
    &langs[selected(w.language).unwrap_or(0).min(langs.len() - 1)]
}

fn active_text() -> String {
    catalog::selection().map_or_else(
        || {
            let suggested = catalog::suggested_default_language();
            tf!(
                "Первый запуск: скачайте язык по умолчанию ({}) для начала диктовки.",
                "First run: download a default language ({}) to start dictating.",
                tw: "首次使用：請先下載預設語言（{}）以開始聽寫。",
                zh: "首次运行：请先下载默认语言（{}）以开始听写。",
                suggested.name
            )
        },
        |entry| {
            tf!(
                "Активен: {} ({})",
                "Active: {} ({})",
                tw: "使用中：{} ({})",
                zh: "使用中：{} ({})",
                entry.name,
                entry.code
            )
        },
    )
}

fn refresh(w: &mut Window, refill_list: bool) {
    if refill_list {
        let idx = selected(w.language).unwrap_or(0);
        fill_languages(w.language, idx);
    }
    let entry = current(w);
    let installed = catalog::is_installed(entry);
    let active = catalog::selection().is_some_and(|cur| cur.code == entry.code);
    set(
        w.detail,
        &tf!(
            "TinyASR · Apache-2.0 · {} · v{}\nМодели скачиваются по запросу в %LOCALAPPDATA%\\WinRust\\VoiceInput.",
            "TinyASR · Apache-2.0 · {} · v{}\nModels are downloaded on demand to %LOCALAPPDATA%\\WinRust\\VoiceInput.",
            tw: "TinyASR · Apache-2.0 · {} · v{}\n模型會依需求下載至 %LOCALAPPDATA%\\WinRust\\VoiceInput。",
            zh: "TinyASR · Apache-2.0 · {} · v{}\n模型按需下载到 %LOCALAPPDATA%\\WinRust\\VoiceInput。",
            entry.pack_file,
            entry.version
        ),
    );
    for h in [w.language, w.ui_language, w.exit] {
        enable(h, !w.downloading);
    }
    enable(w.download, !w.downloading && !installed);
    enable(w.apply, !w.downloading && installed && !active);
    enable(w.remove, !w.downloading && installed);
    if w.downloading {
        set(w.status, t!("Скачивание…", "Downloading…", tw: "下載中…", zh: "正在下载…"));
    } else {
        set(
            w.status,
            &format!(
                "{} · {}",
                if installed {
                    t!("Скачано", "Downloaded", tw: "已下載", zh: "已下载")
                } else {
                    t!("Не скачано", "Not downloaded", tw: "尚未下載", zh: "未下载")
                },
                active_text()
            ),
        );
    }
}

unsafe fn control(parent: Handle, class: &str, title: &str, style: u32, id: usize) -> Handle {
    unsafe {
        CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(title).as_ptr(),
            0x50000000 | style,
            0,
            0,
            10,
            10,
            parent,
            id as isize,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        )
    }
}

pub fn show() {
    WINDOW.with(|slot| {
        if slot.borrow().is_none() {
            let w = unsafe { create() };
            *slot.borrow_mut() = w;
        }
        let hwnd = slot.borrow().as_ref().map_or(0, |w| w.hwnd);
        if hwnd != 0 {
            unsafe {
                ShowWindow(hwnd, 5);
                SetForegroundWindow(hwnd);
            }
        }
    });
}

pub fn dialog_message(msg: &mut Msg) -> bool {
    let hwnd = WINDOW.with(|s| s.borrow().as_ref().map_or(0, |w| w.hwnd));
    hwnd != 0 && unsafe { IsWindowVisible(hwnd) != 0 && IsDialogMessageW(hwnd, msg) != 0 }
}
