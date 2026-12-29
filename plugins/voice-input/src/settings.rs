mod messages;
mod window;
use messages::wnd;
use window::create;

use crate::{
    catalog::{self, Model},
    download,
    native::*,
    providers, theme, ui_language,
};
use std::cell::RefCell;

const MODEL: usize = 101;
const LANGUAGE: usize = 102;
const DOWNLOAD: usize = 103;
const USE: usize = 104;
const CLOSE: usize = 105;
const EXIT: usize = 106;
const PROVIDER: usize = 107;
const MIRROR: usize = 108;
const ALT_MIRROR: usize = 109;
const DETAIL: usize = 110;
const STATUS: usize = 111;
const UI_LANGUAGE: usize = 112;
const HF: usize = 113;
const SETTINGS_PROGRESS: u32 = 0x8010;
const SETTINGS_DONE: u32 = 0x8011;
const CB_ADDSTRING: u32 = 0x0143;
const CB_SETCURSEL: u32 = 0x014e;
const CB_GETCURSEL: u32 = 0x0147;

struct Window {
    hwnd: Handle,
    model: Handle,
    language: Handle,
    ui_language: Handle,
    provider: Handle,
    mirror: Handle,
    alt_mirror: Handle,
    detail: Handle,
    status: Handle,
    download: Handle,
    apply: Handle,
    exit: Handle,
    languages: Vec<String>,
    downloading: bool,
}
thread_local! { static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) }; }

#[link(name = "user32")]
unsafe extern "system" {
    fn GetParent(hwnd: Handle) -> Handle;
    fn GetDlgCtrlID(hwnd: Handle) -> i32;
    fn RedrawWindow(hwnd: Handle, rect: *const Rect, region: Handle, flags: u32) -> i32;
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
    unsafe {
        EnableWindow(h, yes as i32);
    }
}
fn add(h: Handle, s: &str) {
    send(h, CB_ADDSTRING, 0, wide(s).as_ptr() as isize);
}
fn fill_models(h: Handle, index: usize) {
    send(h, 0x014b, 0, 0);
    for model in catalog::MODELS {
        add(h, &format!("{} · {} · {} · {:.1} MB", catalog::description(model),
            model.engine_name(), model.file.name, model.file.bytes as f64 / 1_000_000.0));
    }
    send(h, CB_SETCURSEL, index, 0);
}
fn selected(h: Handle) -> Option<usize> {
    usize::try_from(send(h, CB_GETCURSEL, 0, 0)).ok()
}
fn current(w: &Window) -> &'static Model {
    &catalog::MODELS[selected(w.model)
        .unwrap_or(0)
        .min(catalog::MODELS.len() - 1)]
}
fn language(w: &Window) -> String {
    selected(w.language)
        .and_then(|i| w.languages.get(i))
        .cloned()
        .unwrap_or_default()
}
fn read_text(hwnd: Handle) -> Result<String, String> {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len > 2048 {
        return Err(t!("Слишком длинный URL", "The URL is too long", tw: "網址過長").into());
    }
    let mut buf = vec![0u16; len.max(0) as usize + 1];
    let count = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    Ok(String::from_utf16_lossy(&buf[..count.max(0) as usize]))
}
fn provider_config(w: &Window) -> Result<providers::Config, String> {
    providers::Config::from_fields(
        selected(w.provider).unwrap_or(0),
        &read_text(w.mirror)?,
        &read_text(w.alt_mirror)?,
    )
}
fn active_text() -> String {
    if let Some(model) = crate::hf::active() {
        return tf!("Активна: {} · {}", "Active: {} · {}", tw: "使用中：{} · {}",
            model.artifact.repo, model.artifact.license);
    }
    catalog::selection().map_or_else(
        || t!("Модель не выбрана", "No model selected", tw: "尚未選取模型").into(),
        |(m, l)| {
            tf!(
                "Активна: {} · {}", "Active: {} · {}",
                tw: "使用中：{} · {}", zh: "使用中：{} · {}",
                m.id,
                if l == "auto" {
                    t!("авто", "auto", tw: "自動").into()
                } else {
                    catalog::language_name(&l).to_owned()
                }
            )
        },
    )
}
fn refresh(w: &mut Window, reset_languages: bool) {
    let model = current(w);
    if reset_languages {
        w.languages = if model.engine == catalog::Engine::Whisper {
            catalog::WHISPER_LANGUAGES.iter().map(|s| (*s).to_owned()).collect()
        } else {
            catalog::MODELS.iter().filter(|m| m.engine == catalog::Engine::Vosk)
                .map(|m| m.languages.to_owned()).collect()
        };
        send(w.language, 0x014b, 0, 0);
        for lang in &w.languages {
            add(
                w.language,
                if lang == "auto" {
                    t!("Автоопределение", "Auto detect", tw: "自動偵測")
                } else {
                    catalog::language_name(lang)
                },
            );
        }
        let preferred = catalog::selection().filter(|(m, _)| m.id == model.id)
            .map_or_else(|| model.languages.to_owned(), |(_, lang)| lang);
        let index = w.languages.iter().position(|v| v == &preferred)
            .unwrap_or(0);
        send(w.language, CB_SETCURSEL, index, 0);
    }
    let installed = catalog::installed_model(model).unwrap_or(false);
    let active = catalog::selection().is_some_and(|(m, l)| m.id == model.id && l == language(w));
    set(
        w.detail,
        &tf!(
            "{} · {} МБ · {}\nДвижок {} скачивается отдельно один раз.",
            "{} · {} MB · {}\nThe {} runtime is downloaded once separately.",
            tw: "{} · {} MB · {}\n{} 執行環境只需另外下載一次。", zh: "{} · {} MB · {}\n{} 运行环境只需单独下载一次。",
            model.engine_name(),
            format!("{:.1}", model.file.bytes as f64 / 1_000_000.0),
            model.license, model.engine_name()
        ),
    );
    for h in [
        w.model,
        w.language,
        w.ui_language,
        w.provider,
        w.mirror,
        w.alt_mirror,
        w.exit,
    ] {
        enable(h, !w.downloading);
    }
    enable(w.download, !w.downloading && !installed);
    enable(w.apply, !w.downloading && installed && !active);
    if w.downloading {
        set(w.status, t!("Скачивание…", "Downloading…", tw: "下載中…"));
    } else {
        set(
            w.status,
            &format!(
                "{} · {}",
                if installed {
                    t!("Скачано", "Downloaded", tw: "已下載")
                } else if catalog::damaged(model) {
                    t!("Повреждено · скачайте снова", "Damaged · download again", tw: "已損毀 · 請重新下載")
                } else {
                    t!("Не скачано", "Not downloaded", tw: "尚未下載")
                },
                active_text()
            ),
        );
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDlgItem(hwnd: Handle, id: i32) -> Handle;
}

const LAYOUT: &[(usize, i32, i32, i32, i32)] = &[
    (UI_LANGUAGE, 500, 35, 176, 220),
    (MODEL, 44, 158, 405, 260),
    (LANGUAGE, 467, 158, 209, 220),
    (DETAIL, 44, 199, 632, 40),
    (PROVIDER, 44, 316, 632, 220),
    (MIRROR, 54, 373, 612, 25),
    (ALT_MIRROR, 54, 428, 612, 25),
    (STATUS, 67, 486, 609, 44),
    (DOWNLOAD, 24, 551, 142, 38),
    (USE, 176, 551, 154, 38),
    (HF, 340, 551, 140, 38),
    (CLOSE, 490, 551, 94, 38),
    (EXIT, 596, 551, 100, 38),
];
fn layout(hwnd: Handle) {
    let d = theme::dpi(hwnd);
    let f = theme::resources(d);
    for &(id, x, y, w, h) in LAYOUT {
        let child = unsafe { GetDlgItem(hwnd, id as i32) };
        if child == 0 {
            continue;
        }
        let s = |n| theme::scale(d, n);
        unsafe {
            SetWindowPos(child, 0, s(x), s(y), s(w), s(h), 0x0014);
            SendMessageW(
                child,
                0x0030,
                if id == DETAIL || id == STATUS {
                    f.small
                } else {
                    f.normal
                } as usize,
                1,
            );
            if [MODEL, LANGUAGE, PROVIDER, UI_LANGUAGE].contains(&id) {
                SendMessageW(child, 0x0153, 0, s(29) as isize);
                SendMessageW(child, 0x0153, usize::MAX, s(29) as isize);
            }
        }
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
    if crate::hf::dialog_message(msg) { return true; }
    let hwnd = WINDOW.with(|s| s.borrow().as_ref().map_or(0, |w| w.hwnd));
    hwnd != 0 && unsafe { IsWindowVisible(hwnd) != 0 && IsDialogMessageW(hwnd, msg) != 0 }
}
fn save_config() {
    WINDOW.with(|s| {
        if let Ok(slot) = s.try_borrow() {
            if let Some(w) = slot.as_ref() {
                if let Ok(config) = provider_config(w) {
                    let _ = config.save();
                }
            }
        }
    });
}
