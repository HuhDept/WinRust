mod overlay;
mod motion;
mod session;
use overlay::{animate, animation_phase, layout};
pub(crate) use session::View;
use session::Session;
use std::time::Instant;
use crate::{accessibility, audio::Recording, native::*, settings, vosk};
use std::cell::RefCell;

struct State {
    session: Session<Recording>,
    focus: Option<accessibility::Focused>,
    shown_at: Option<Instant>,
    fade_done: bool,
    motion: motion::Motion,
    level: f32,
}
impl State {
    fn refresh(&mut self, current: impl FnOnce() -> Option<accessibility::Focused>) {
        if matches!(self.session, Session::Idle) {
            self.focus = current();
        }
    }

    fn same_target(&self, current: Option<&accessibility::Focused>) -> bool {
        self.focus.as_ref().zip(current).is_some_and(|(saved, now)| saved.target == now.target)
    }
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State {
        session: Session::Idle, focus: None, shown_at: None, fade_done: false,
        motion: motion::Motion::new(), level: 0.0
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
static RESULTS: crate::mailbox::Mailbox<Result<String, String>> = crate::mailbox::Mailbox::new();
fn transcribe(hwnd: Handle, samples: Vec<u8>) {
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(|| vosk::transcribe(&samples))
            .unwrap_or_else(|_| Err(t!("Ошибка распознавания Vosk", "Vosk recognition failed", tw: "Vosk 語音辨識失敗").into()));
        RESULTS.post(hwnd, 0x8001, result);
    });
}
fn stop(hwnd: Handle, ready: impl FnOnce(&Recording) -> bool) {
    let result = STATE.with(|s| s.borrow_mut().session.stop(ready, Recording::finish));
    match result {
        Ok(Some(samples)) => transcribe(hwnd, samples),
        Ok(None) => return,
        Err(e) => alert(&e),
    }
    layout(hwnd, false);
}
pub fn shutdown() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if !s.session.shutdown() {
            return;
        }
        unsafe {
            PostQuitMessage(0);
        }
    });
}
unsafe extern "system" fn wnd(h: Handle, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        if m == winrust_common::style::msg() {
            winrust_common::style::reload();
            InvalidateRect(h, std::ptr::null(), 0);
            return 0;
        }
        match m {
            0x113 => {
                if w == 1 {
                    let expired = STATE.with(|s| s.borrow().session.expired(Instant::now()));
                    stop(h, |r| expired || r.full());
                    layout(h, true);
                } else if w == 2 {
                    animate(h);
                }
                0
            }
            0x205 | 0x8020 => {
                let idle = STATE.with(|s| matches!(s.borrow().session, Session::Idle));
                if idle {
                    ShowWindow(h, 0);
                    settings::show();
                }
                0
            }
            0x202 => {
                if !STATE.with(|s| matches!(s.borrow().session, Session::Idle)) {
                    stop(h, |_| true);
                    return 0;
                }
                if crate::catalog::selection().is_none() {
                    ShowWindow(h, 0);
                    settings::show();
                    return 0;
                }
                let current = accessibility::editable();
                let valid = STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    let valid = state.same_target(current.as_ref());
                    state.refresh(|| current);
                    valid
                });
                if !valid {
                    layout(h, false);
                    return 0;
                }
                if let Err(e) = STATE.with(|s| s.borrow_mut().session.start(Recording::start)) {
                    alert(&e);
                }
                layout(h, false);
                0
            }
            0x8001 => {
                let Some(result) = RESULTS.take() else { return 0 };
                let Some(result) = STATE.with(|s| s.borrow_mut().session.complete(result)) else {
                    PostQuitMessage(0);
                    return 0;
                };
                match result {
                    Ok(t) if !t.is_empty() => {
                        let current = accessibility::editable();
                        if STATE.with(|s| s.borrow().same_target(current.as_ref())) {
                            insert(&t)
                        } else {
                            alert(t!("Фокус изменился. Текст не вставлен.", "Focus changed. Text was not inserted.", tw: "輸入焦點已變更。未插入文字。"));
                        }
                    }
                    Ok(_) => (),
                    Err(e) => alert(&e),
                }
                layout(h, false);
                0
            }
            0x0f => {
                let (view, level) = STATE.with(|s| s.try_borrow().map_or((View::Idle, 0.0), |s| (s.session.view(Instant::now()), s.level)));
                crate::theme::paint_overlay(h, &view, animation_phase(), level);
                0
            }
            0x02e0 => {
                layout(h, false);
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
        let settings_only = winrust_common::launch::args().any(|a| a == "--settings");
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
            icon: application_icon(inst),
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
            0x08000000 | 0x00000080 | 0x00000008 | 0x00080000,
            name.as_ptr(),
            name.as_ptr(),
            0x80000000,
            0,
            0,
            40,
            40,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if h == 0 {
            alert(t!("Cannot create window", "Cannot create window", tw: "無法建立視窗"));
            return;
        }
        SetTimer(h, 1, 400, 0);
        SetTimer(h, 2, 33, 0);
        if settings_only || crate::catalog::selection().is_none() {
            settings::show();
        }
        let mut msg = Msg::default();
        while winrust_common::msg::next(&mut msg) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_change_resize_and_loss_replace_the_entire_snapshot() {
        let mut state = State { session: Session::Idle, focus: None, shown_at: None, fade_done: false,
            motion: motion::Motion::new(), level: 0.0 };
        let field = |id, bounds| Some(accessibility::Focused {
            target: (1, id), bounds, protected: Vec::new(),
        });
        state.refresh(|| field(1, Some(Rect::default())));
        assert!(state.same_target(field(1, None).as_ref()));
        assert!(!state.same_target(field(2, None).as_ref()));
        state.refresh(|| field(1, Some(Rect { right: 100, ..Default::default() })));
        assert_eq!(state.focus.as_ref().unwrap().bounds.unwrap().right, 100);
        state.refresh(|| field(2, None));
        assert!(state.focus.as_ref().unwrap().bounds.is_none());
        assert!(!state.same_target(None));
        state.refresh(|| None);
        assert!(state.focus.is_none());
    }
}
