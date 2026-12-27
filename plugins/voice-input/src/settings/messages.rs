use super::*;

pub(super) unsafe extern "system" fn wnd(h: Handle, msg: u32, wparam: usize, lparam: isize) -> isize {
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
                        set(w.status, &tf!("Ошибка: {}", "Error: {}", tw: "錯誤：{}", e));
                    }
                }
            });
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wparam, lparam) },
    }
}
