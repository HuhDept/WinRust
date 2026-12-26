//! Both windows read this snapshot. Only a worker touches COM or waits for UAC.
use super::{checked, root, text};
use crate::task::{ElevatedErr, run_elevated_hidden};
use std::sync::Mutex;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const CHANGED: u32 = WM_APP + 88;

struct State {
    window: isize,
    busy: bool,
    on: Option<bool>,
    note: &'static str,
}

static STATE: Mutex<State> = Mutex::new(State { window: 0, busy: false, on: None, note: "" });

pub fn value() -> Option<bool> {
    let s = STATE.lock().unwrap();
    if s.busy { None } else { s.on }
}

pub fn status() -> &'static str {
    let s = STATE.lock().unwrap();
    if s.busy { "…" } else if !s.note.is_empty() { s.note } else if s.on.is_none() { text::unavailable() } else { "" }
}

fn apply(on: bool) -> std::result::Result<u32, ElevatedErr> {
    // The two settings windows run in different processes. Allow just one UAC prompt.
    let _prompt = super::lock(windows_sys::w!(r"Local\WinRust.TopbarAdmin")).ok_or(ElevatedErr::Failed)?;
    run_elevated_hidden(&crate::install::self_exe(), if on { "topbar-admin on" } else { "topbar-admin off" })
}

fn outcome(result: Result<u32, ElevatedErr>, wanted: bool, actual: Option<bool>) -> &'static str {
    match result {
        Ok(0) if actual == Some(wanted) => "",
        Ok(2) | Err(ElevatedErr::Missing) => text::update(),
        Err(ElevatedErr::Canceled) => text::canceled(),
        _ => text::failed(),
    }
}

pub fn refresh(window: HWND) { request(window, false) }
pub fn toggle(window: HWND) { request(window, true) }

fn request(window: HWND, toggle: bool) {
    let mut state = STATE.lock().unwrap();
    state.window = window as isize;
    if state.busy || (toggle && state.on.is_none()) { return }
    let change = state.on.filter(|_| toggle).map(|on| !on);
    state.busy = true;
    if std::thread::Builder::new().spawn(move || {
        let result = change.map(|wanted| (wanted, apply(wanted)));
        let on = root().ok().and_then(|f| checked(&f, None).ok());
        let note = result.map_or("", |(wanted, code)| outcome(code, wanted, on));
        let mut s = STATE.lock().unwrap();
        *s = State { on, note, busy: false, window: s.window };
        unsafe { PostMessageW(s.window as HWND, CHANGED, 0, 0) };
    }).is_err() {
        state.busy = false;
        state.note = text::failed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_old_installer_and_failed_readback_are_distinct() {
        assert_eq!(outcome(Err(ElevatedErr::Canceled), true, Some(false)), text::canceled());
        assert_eq!(outcome(Ok(2), false, Some(true)), text::update());
        assert_eq!(outcome(Err(ElevatedErr::Missing), false, None), text::update());
        assert_eq!(outcome(Ok(1), false, Some(true)), text::failed());
        assert_eq!(outcome(Ok(0), false, Some(true)), text::failed());
        assert_eq!(outcome(Ok(0), false, None), text::failed());
        assert_eq!(outcome(Ok(0), false, Some(false)), "");
    }
}
