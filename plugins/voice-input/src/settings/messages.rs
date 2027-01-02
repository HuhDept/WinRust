use super::*;
use crate::mailbox::Mailbox;
static PROGRESS: Mailbox<String> = Mailbox::new();
static DONE: Mailbox<Result<(), String>> = Mailbox::new();

fn relabel(w: &mut Window) {
    set(w.hwnd, t!("Voice Input — настройки", "Voice Input — settings", tw: "語音輸入 — 設定", zh: "语音输入 — 设置"));
    for (id, label) in [
        (DOWNLOAD, t!("Скачать", "Download", tw: "下載", zh: "下载")),
        (USE, t!("Использовать", "Use", tw: "使用", zh: "使用")),
        (CLOSE, t!("Закрыть", "Close", tw: "關閉", zh: "关闭")),
        (EXIT, t!("Выход", "Exit", tw: "結束", zh: "退出")),
    ] {
        set(unsafe { GetDlgItem(w.hwnd, id as i32) }, label);
    }
    let model = selected(w.model).unwrap_or(0);
    fill_models(w.model, model);
    let provider = selected(w.provider).unwrap_or(0);
    send(w.provider, 0x014b, 0, 0);
    for label in providers::labels() { add(w.provider, label); }
    send(w.provider, CB_SETCURSEL, provider, 0);
    refresh(w, true);
    unsafe { InvalidateRect(w.hwnd, std::ptr::null(), 1); }
}

pub(super) unsafe extern "system" fn wnd(h: windows_sys::Win32::Foundation::HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    let h = h as Handle;
    if msg == winrust_common::style::msg() {
        theme::reload(|| {
            theme::apply(h);
            for id in [MODEL, LANGUAGE, PROVIDER, UI_LANGUAGE] {
                theme::dark_control(unsafe { GetDlgItem(h, id as i32) });
            }
            layout(h);
            WINDOW.with(|s| {
                if let Some(w) = s.borrow_mut().as_mut() { relabel(w); }
            });
        });
        return 0;
    }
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
                    HF if !w.downloading => crate::hf::show(),
                    LANGUAGE if notification == 1 => {
                        if current(w).engine == catalog::Engine::Whisper {
                            refresh(w, false);
                            return;
                        }
                        let lang = language(w);
                        if let Some(i) = catalog::MODELS.iter().position(|m| m.engine == catalog::Engine::Vosk && m.languages == lang) {
                            send(w.model, CB_SETCURSEL, i, 0);
                            refresh(w, true);
                        }
                    }
                    UI_LANGUAGE if notification == 1 => {
                        let index = selected(w.ui_language).unwrap_or(0);
                        match ui_language::save(index) {
                            Ok(()) => {
                                relabel(w);
                            }
                            Err(e) => {
                                send(w.ui_language, CB_SETCURSEL, ui_language::choice(), 0);
                                set(w.status, &e);
                            }
                        }
                    }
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
                                PROGRESS.post(hwnd, SETTINGS_PROGRESS, s.to_owned())
                            });
                            DONE.post(hwnd, SETTINGS_DONE, result);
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
                    EXIT if !w.downloading && !crate::hf::busy() => crate::app::shutdown(),
                    _ => (),
                }
            });
            0
        }
        SETTINGS_PROGRESS => {
            let Some(message) = PROGRESS.take() else { return 0 };
            WINDOW.with(|s| {
                if let Some(w) = s.borrow().as_ref() {
                    set(w.status, &message);
                }
            });
            0
        }
        0x8031 => {
            WINDOW.with(|s| { if let Some(w) = s.borrow_mut().as_mut() { refresh(w, false); } });
            0
        }
        SETTINGS_DONE => {
            let Some(result) = DONE.take() else { return 0 };
            WINDOW.with(|s| {
                if let Some(w) = s.borrow_mut().as_mut() {
                    w.downloading = false;
                    if result.is_ok() && catalog::selection().is_none() && crate::hf::active().is_none() {
                        let _ = catalog::select(current(w), &language(w));
                    }
                    refresh(w, false);
                    if let Err(e) = result {
                        set(w.status, &tf!("Ошибка: {}", "Error: {}", tw: "錯誤：{}", zh: "错误：{}", e));
                    }
                }
            });
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wparam, lparam) },
    }
}
