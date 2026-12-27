use crate::{accessibility, audio::Recording, native::*, settings, tiny};
use std::cell::RefCell;

struct State {
    recording: Option<Recording>,
    target: (Handle, u64),
    bounds: Option<Rect>,
    busy: bool,
}
thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State {
        recording: None, target: (0, 0), bounds: None, busy: false
    }) };
}

fn alert(s: &str) {
    unsafe {
        MessageBoxW(0, wide(s).as_ptr(), wide(t!("Voice Input", "Voice Input", tw: "語音輸入")).as_ptr(), 0x10);
    }
}
fn insert(text: &str) {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Key {
        vk: u16,
        scan: u16,
        flags: u32,
        time: u32,
        extra: usize,
    }
    #[repr(C)]
    union Data {
        key: Key,
        pad: [usize; 4],
    }
    #[repr(C)]
    struct Input {
        kind: u32,
        data: Data,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendInput(n: u32, p: *const Input, size: i32) -> u32;
    }
    for ch in text.encode_utf16() {
        for flags in [4, 6] {
            let input = Input {
                kind: 1,
                data: Data {
                    key: Key {
                        vk: 0,
                        scan: ch,
                        flags,
                        time: 0,
                        extra: 0,
                    },
                },
            };
            unsafe {
                SendInput(1, &input, std::mem::size_of::<Input>() as i32);
            }
        }
    }
}
fn transcribe(hwnd: Handle, samples: Vec<u8>) {
    std::thread::spawn(move || {
        let result = if samples.len() < 3200 {
            Err(t!("Запись слишком короткая", "Recording is too short", tw: "錄音時間太短").into())
        } else {
            std::panic::catch_unwind(|| tiny::transcribe(&samples))
                .unwrap_or_else(|_| Err(t!("Ошибка распознавания TinyASR", "TinyASR recognition failed", tw: "TinyASR 語音辨識失敗").into()))
        };
        let p = Box::into_raw(Box::new(result));
        if unsafe { PostMessageW(hwnd, 0x8001, p as usize, 0) } == 0 {
            unsafe {
                drop(Box::from_raw(p));
            }
        }
    });
}
pub fn shutdown() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.busy {
            return;
        }
        if let Some(r) = s.recording.take() {
            r.finish();
        }
        unsafe {
            PostQuitMessage(0);
        }
    });
}
unsafe extern "system" fn wnd(h: Handle, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        match m {
            0x113 => {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.recording.as_ref().is_some_and(Recording::full) {
                        let samples = s.recording.take().unwrap().finish();
                        s.busy = true;
                        transcribe(h, samples);
                    }
                    let target = if s.recording.is_some() || s.busy {
                        Some(s.target)
                    } else {
                        accessibility::editable().map(|f| {
                            s.bounds = f.bounds;
                            f.target
                        })
                    };
                    if let Some(t) = target {
                        s.target = t;
                        let mut r = Rect::default();
                        if GetWindowRect(t.0, &mut r) != 0 {
                            let mut g = GuiInfo {
                                size: std::mem::size_of::<GuiInfo>() as u32,
                                ..Default::default()
                            };
                            let tid = GetWindowThreadProcessId(t.0, std::ptr::null_mut());
                            let (x, y) = if let Some(b) = s.bounds {
                                (b.right + 4, b.top)
                            } else if GetGUIThreadInfo(tid, &mut g) != 0 && g.caret != 0 {
                                let mut p = Point {
                                    x: g.caret_rect.right,
                                    y: g.caret_rect.bottom,
                                };
                                ClientToScreen(g.caret, &mut p);
                                (p.x + 8, p.y + 4)
                            } else {
                                (r.right - 42, r.top + 36)
                            };
                            let d = crate::theme::dpi(h);
                            let (width, height) =
                                (crate::theme::scale(d, 40), crate::theme::scale(d, 36));
                            let (x, y) =
                                accessibility::fit_to_monitor(x, y, width, height, s.bounds);
                            SetWindowPos(h, -1, x, y, width, height, 0x0010 | 0x0040);
                        }
                    } else {
                        ShowWindow(h, 0);
                    }
                });
                0
            }
            0x205 | 0x8020 => {
                let idle = STATE.with(|s| {
                    let s = s.borrow();
                    !s.busy && s.recording.is_none()
                });
                if idle {
                    ShowWindow(h, 0);
                    settings::show();
                }
                0
            }
            0x202 => {
                if crate::catalog::selection().is_none() {
                    ShowWindow(h, 0);
                    settings::show();
                    return 0;
                }
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.busy {
                        return;
                    }
                    if let Some(rec) = s.recording.take() {
                        let samples = rec.finish();
                        s.busy = true;
                        transcribe(h, samples);
                    } else {
                        match Recording::start() {
                            Ok(r) => s.recording = Some(r),
                            Err(e) => alert(&e),
                        }
                    }
                    InvalidateRect(h, std::ptr::null(), 1);
                });
                0
            }
            0x8001 => {
                let result = *Box::from_raw(w as *mut Result<String, String>);
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.busy = false;
                    match result {
                        Ok(t)
                            if !t.is_empty()
                                && accessibility::editable().map(|f| f.target)
                                    == Some(s.target) =>
                        {
                            insert(&t)
                        }
                        Ok(t) if !t.is_empty() => alert(t!("Фокус изменился. Текст не вставлен.", "Focus changed. Text was not inserted.", tw: "輸入焦點已變更。未插入文字。")),
                        Ok(_) => (),
                        Err(e) => alert(&e),
                    }
                });
                InvalidateRect(h, std::ptr::null(), 1);
                0
            }
            0x0f => {
                let active = STATE.with(|s| s.try_borrow().is_ok_and(|s| s.recording.is_some()));
                let busy = STATE.with(|s| s.try_borrow().is_ok_and(|s| s.busy));
                crate::theme::paint_overlay(h, active, busy);
                0
            }
            0x02e0 => {
                crate::theme::overlay_shape(h);
                0
            }
            2 => {
                shutdown();
                0
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
pub fn run() {
    unsafe {
        let settings_only = std::env::args().any(|a| a == "--settings");
        let mutex = CreateMutexW(
            std::ptr::null_mut(),
            0,
            wide("Local\\WinRustVoiceInput").as_ptr(),
        );
        let already_running = GetLastError() == 183;
        if already_running {
            let h = FindWindowW(wide("WinRustVoiceInput").as_ptr(), std::ptr::null());
            if h != 0 {
                PostMessageW(h, 0x8020, 0, 0);
            }
            if mutex != 0 {
                CloseHandle(mutex);
            }
            return;
        }
        let inst = GetModuleHandleW(std::ptr::null());
        let name = wide("WinRustVoiceInput");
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
            name: name.as_ptr(),
        };
        if RegisterClassW(&c) == 0 {
            alert(t!("Cannot register window", "Cannot register window", tw: "無法註冊視窗類別"));
            return;
        }
        let h = CreateWindowExW(
            0x08000000 | 0x00000080 | 0x00000008,
            name.as_ptr(),
            name.as_ptr(),
            0x80000000,
            0,
            0,
            36,
            32,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if h == 0 {
            alert(t!("Cannot create window", "Cannot create window", tw: "無法建立視窗"));
            return;
        }
        crate::theme::overlay_shape(h);
        SetTimer(h, 1, 400, 0);
        if settings_only || crate::catalog::selection().is_none() {
            settings::show();
        }
        let mut msg = Msg::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if !settings::dialog_message(&mut msg) {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if mutex != 0 {
            CloseHandle(mutex);
        }
    }
}
