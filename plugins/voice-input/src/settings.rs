use crate::{
    catalog::{self, Model},
    download,
    native::*,
    providers, theme,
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
const SETTINGS_PROGRESS: u32 = 0x8010;
const SETTINGS_DONE: u32 = 0x8011;
const CB_ADDSTRING: u32 = 0x0143;
const CB_SETCURSEL: u32 = 0x014e;
const CB_GETCURSEL: u32 = 0x0147;

struct Window {
    hwnd: Handle,
    model: Handle,
    language: Handle,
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
        .unwrap_or_else(|| "auto".into())
}
fn read_text(hwnd: Handle) -> Result<String, String> {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len > 2048 {
        return Err("Слишком длинный URL".into());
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
    catalog::selection().map_or_else(
        || "Модель не выбрана".into(),
        |(m, l)| {
            format!(
                "Активна: {} · {}",
                m.id,
                if l == "auto" {
                    "авто".into()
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
        let active = catalog::selection();
        w.languages = std::iter::once("auto".to_owned())
            .chain(model.languages.split('-').map(str::to_owned))
            .collect();
        send(w.language, 0x014b, 0, 0);
        for lang in &w.languages {
            add(
                w.language,
                if lang == "auto" {
                    "Автоопределение"
                } else {
                    catalog::language_name(lang)
                },
            );
        }
        let index = active
            .filter(|(m, _)| m.id == model.id)
            .and_then(|(_, l)| w.languages.iter().position(|v| *v == l))
            .unwrap_or(0);
        send(w.language, CB_SETCURSEL, index, 0);
    }
    let installed = catalog::installed_model(model).unwrap_or(false);
    let active = catalog::selection().is_some_and(|(m, l)| m.id == model.id && l == language(w));
    set(
        w.detail,
        &format!(
            "{} · {:.1} МБ в архиве\nVAD и определение языка скачиваются отдельно один раз.",
            catalog::description(model),
            model.file.bytes as f64 / 1_000_000.0
        ),
    );
    for h in [
        w.model,
        w.language,
        w.provider,
        w.mirror,
        w.alt_mirror,
        w.exit,
    ] {
        enable(h, !w.downloading);
    }
    enable(w.download, !w.downloading && !installed);
    enable(w.apply, !w.downloading && installed && !active);
    if !w.downloading {
        set(
            w.status,
            &format!(
                "{} · {}",
                if installed {
                    "Скачано"
                } else {
                    "Не скачано"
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
    (MODEL, 44, 158, 405, 260),
    (LANGUAGE, 467, 158, 209, 220),
    (DETAIL, 44, 199, 632, 40),
    (PROVIDER, 44, 316, 632, 220),
    (MIRROR, 54, 373, 612, 25),
    (ALT_MIRROR, 54, 428, 612, 25),
    (STATUS, 67, 486, 609, 44),
    (DOWNLOAD, 24, 551, 142, 38),
    (USE, 176, 551, 154, 38),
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
            if [MODEL, LANGUAGE, PROVIDER].contains(&id) {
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
unsafe fn create() -> Option<Window> {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class = wide("WinRustVoiceSettings");
        let c = Class {
            style: 0,
            proc: Some(wnd),
            cls_extra: 0,
            wnd_extra: 0,
            instance: inst,
            icon: 0,
            cursor: 0,
            background: 0,
            menu: std::ptr::null(),
            name: class.as_ptr(),
        };
        RegisterClassW(&c);
        let style = 0x00ca0000;
        let d = theme::GetDpiForSystem().max(96);
        let mut size = Rect {
            left: 0,
            top: 0,
            right: theme::scale(d, 720),
            bottom: theme::scale(d, 610),
        };
        theme::AdjustWindowRectExForDpi(&mut size, style, 0, 0, d);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Voice Input — настройки").as_ptr(),
            style,
            i32::MIN,
            i32::MIN,
            size.right - size.left,
            size.bottom - size.top,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return None;
        }
        theme::apply(hwnd);
        let combo_style = 0x00210213;
        let model = control(hwnd, "COMBOBOX", "", combo_style, MODEL);
        let language = control(hwnd, "COMBOBOX", "", combo_style, LANGUAGE);
        let provider = control(hwnd, "COMBOBOX", "", combo_style, PROVIDER);
        for h in [model, language, provider] {
            theme::dark_control(h);
        }
        let mirror = control(hwnd, "EDIT", "", 0x00010080, MIRROR);
        let alt_mirror = control(hwnd, "EDIT", "", 0x00010080, ALT_MIRROR);
        for h in [mirror, alt_mirror] {
            send(h, 0x00c5, 2048, 0);
        }
        let detail = control(hwnd, "STATIC", "", 0, DETAIL);
        let status = control(hwnd, "STATIC", "", 0, STATUS);
        let download = control(hwnd, "BUTTON", "Скачать", 0x0001000b, DOWNLOAD);
        let apply = control(hwnd, "BUTTON", "Использовать", 0x0001000b, USE);
        control(hwnd, "BUTTON", "Закрыть", 0x0001000b, CLOSE);
        let exit = control(hwnd, "BUTTON", "Выход", 0x0001000b, EXIT);
        layout(hwnd);
        for m in catalog::MODELS {
            add(
                model,
                &format!(
                    "TinyASR {} · {:.1} МБ",
                    m.id,
                    m.file.bytes as f64 / 1_000_000.0
                ),
            );
        }
        let index = catalog::selection()
            .and_then(|(m, _)| catalog::MODELS.iter().position(|v| v.id == m.id))
            .unwrap_or(0);
        send(model, CB_SETCURSEL, index, 0);
        let config = providers::Config::load();
        for label in providers::LABELS {
            add(provider, label);
        }
        send(provider, CB_SETCURSEL, config.index, 0);
        set(mirror, &config.alhoster);
        set(alt_mirror, &config.alt_hoster);
        let mut w = Window {
            hwnd,
            model,
            language,
            provider,
            mirror,
            alt_mirror,
            detail,
            status,
            download,
            apply,
            exit,
            languages: Vec::new(),
            downloading: false,
        };
        refresh(&mut w, true);
        Some(w)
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
fn post<T>(hwnd: Handle, msg: u32, value: T) {
    let p = Box::into_raw(Box::new(value));
    if unsafe { PostMessageW(hwnd, msg, p as usize, 0) } == 0 {
        unsafe {
            drop(Box::from_raw(p));
        }
    }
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
unsafe extern "system" fn wnd(h: Handle, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        0x000f => {
            theme::paint(h);
            0
        }
        0x0014 => 1,
        0x002b => {
            if lparam != 0 {
                theme::draw_item(unsafe { &*(lparam as *const theme::DrawItem) });
            }
            1
        }
        0x002c => 1,
        0x0133 | 0x0134 => theme::control_color(h, wparam as Handle, true),
        0x0138 => theme::control_color(h, wparam as Handle, false),
        0x02e0 => {
            if lparam != 0 {
                let r = unsafe { &*(lparam as *const Rect) };
                unsafe {
                    SetWindowPos(
                        h,
                        0,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        0x0014,
                    );
                }
                layout(h);
                unsafe {
                    InvalidateRect(h, std::ptr::null(), 1);
                }
            }
            0
        }
        0x0010 => {
            save_config();
            unsafe {
                ShowWindow(h, 0);
            }
            0
        }
        0x0111 => {
            WINDOW.with(|slot| {
                let Ok(mut slot) = slot.try_borrow_mut() else {
                    return;
                };
                let Some(w) = slot.as_mut() else {
                    return;
                };
                let id = wparam & 0xffff;
                let notification = (wparam >> 16) & 0xffff;
                match id {
                    MODEL if notification == 1 => refresh(w, true),
                    LANGUAGE if notification == 1 => refresh(w, false),
                    DOWNLOAD if !w.downloading => {
                        let config = match provider_config(w).and_then(|c| {
                            c.save()?;
                            Ok(c)
                        }) {
                            Ok(c) => c,
                            Err(e) => {
                                set(w.status, &e);
                                return;
                            }
                        };
                        let model = current(w);
                        w.downloading = true;
                        refresh(w, false);
                        let hwnd = w.hwnd;
                        std::thread::spawn(move || {
                            let result = download::install_model(model, &config, |s| {
                                post(hwnd, SETTINGS_PROGRESS, s.to_owned())
                            });
                            post(hwnd, SETTINGS_DONE, result);
                        });
                    }
                    USE if !w.downloading => {
                        let result = provider_config(w)
                            .and_then(|c| c.save())
                            .and_then(|_| catalog::select(current(w), &language(w)));
                        match result {
                            Ok(()) => refresh(w, false),
                            Err(e) => set(w.status, &e),
                        }
                    }
                    CLOSE => {
                        if let Ok(config) = provider_config(w) {
                            let _ = config.save();
                        }
                        unsafe {
                            ShowWindow(h, 0);
                        }
                    }
                    EXIT if !w.downloading => crate::app::shutdown(),
                    _ => (),
                }
            });
            0
        }
        SETTINGS_PROGRESS => {
            let message = unsafe { *Box::from_raw(wparam as *mut String) };
            WINDOW.with(|s| {
                if let Some(w) = s.borrow().as_ref() {
                    set(w.status, &message);
                }
            });
            0
        }
        SETTINGS_DONE => {
            let result = unsafe { *Box::from_raw(wparam as *mut Result<(), String>) };
            WINDOW.with(|s| {
                if let Some(w) = s.borrow_mut().as_mut() {
                    w.downloading = false;
                    if result.is_ok() && catalog::selection().is_none() {
                        let _ = catalog::select(current(w), &language(w));
                    }
                    refresh(w, false);
                    if let Err(e) = result {
                        set(w.status, &format!("Ошибка: {e}"));
                    }
                }
            });
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wparam, lparam) },
    }
}
