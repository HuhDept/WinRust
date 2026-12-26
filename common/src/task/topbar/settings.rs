//! Both windows read this snapshot. Only a worker touches COM or waits for UAC.
use super::{checked, root, text};
use crate::task::{ElevatedErr, run_elevated_hidden};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::sync::Mutex;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const CHANGED: u32 = WM_APP + 88;

struct State {
    window: isize,
    busy: bool,
    reading: bool,
    changes: u32,
    on: Option<bool>,
    shown: Option<bool>,
    note: &'static str,
}

#[derive(Clone, Copy)]
enum Job {
    Change(bool),
    Read(u32),
}

impl State {
    fn start_change(&mut self) -> Option<Job> {
        // A refresh can finish between activation and the click. Never invert an unseen value.
        let on = self.shown.filter(|_| !self.busy && self.shown == self.on)?;
        self.busy = true;
        self.changes += 1;
        Some(Job::Change(!on))
    }

    // A read leaves the switch clickable: the click that activates a window arrives right after its refresh.
    fn start_read(&mut self) -> Option<Job> {
        if self.busy || self.reading { return None }
        self.reading = true;
        Some(Job::Read(self.changes))
    }

    fn finish_change(&mut self, on: Option<bool>, note: &'static str) {
        (self.on, self.note, self.busy) = (on, note, false);
    }

    // A read that began before a change is out of date.
    fn finish_read(&mut self, changes: u32, on: Option<bool>) {
        self.reading = false;
        if changes == self.changes {
            (self.on, self.note) = (on, "");
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State { window: 0, busy: false, reading: false, changes: 0, on: None, shown: None, note: "" });

pub fn paint_value() -> Option<bool> {
    let mut s = STATE.lock().unwrap();
    s.shown = if s.busy { None } else { s.on };
    s.shown
}

pub fn status() -> &'static str {
    let s = STATE.lock().unwrap();
    if s.busy || (s.reading && s.on.is_none()) { "…" } else if !s.note.is_empty() { s.note } else if s.on.is_none() { text::unavailable() } else { "" }
}

// None while another process holds the name.
fn lock(name: windows_sys::core::PCWSTR) -> Option<OwnedHandle> {
    use windows_sys::Win32::{Foundation::{ERROR_ALREADY_EXISTS, GetLastError}, System::Threading::CreateMutexW};
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name) };
    if handle.is_null() { return None }
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    (!exists).then_some(handle)
}

fn apply(on: bool) -> std::result::Result<u32, ElevatedErr> {
    // The two settings windows run in different processes. Allow just one UAC prompt.
    let _prompt = lock(windows_sys::w!(r"Local\WinRust.TopbarAdmin")).ok_or(ElevatedErr::Failed)?;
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
    if state.window != window as isize {
        state.shown = None;
        state.window = window as isize;
    }
    let Some(job) = (if toggle { state.start_change() } else { state.start_read() }) else { return };
    if std::thread::Builder::new().spawn(move || {
        let result = match job {
            Job::Change(wanted) => Some(apply(wanted)),
            Job::Read(_) => None,
        };
        let on = root().ok().and_then(|f| checked(&f, None).ok());
        let mut s = STATE.lock().unwrap();
        match job {
            Job::Change(wanted) => s.finish_change(on, result.map_or("", |code| outcome(code, wanted, on))),
            Job::Read(changes) => s.finish_read(changes, on),
        }
        unsafe { PostMessageW(s.window as HWND, CHANGED, 0, 0) };
    }).is_err() {
        match job {
            Job::Change(_) => state.busy = false,
            Job::Read(_) => state.reading = false,
        }
        state.note = text::failed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_never_blocks_or_overwrites_a_change() {
        let mut s = State { window: 0, busy: false, reading: false, changes: 0, on: Some(true), shown: Some(true), note: "" };
        let Some(Job::Read(before)) = s.start_read() else { panic!("no read") };
        assert!(matches!(s.start_change(), Some(Job::Change(false))));
        assert!(s.start_change().is_none() && s.start_read().is_none());
        s.finish_change(Some(false), "");
        s.finish_read(before, Some(true));
        assert_eq!(s.on, Some(false));
        let Some(Job::Read(now)) = s.start_read() else { panic!("no read") };
        s.finish_read(now, Some(true));
        assert_eq!(s.on, Some(true));
    }

    #[test]
    fn activation_click_cannot_reverse_a_change_from_another_window() {
        let mut s = State { window: 0, busy: false, reading: true, changes: 0, on: Some(true), shown: Some(true), note: "" };
        s.finish_read(0, Some(false));
        assert!(s.start_change().is_none());
        s.shown = s.on;
        assert!(matches!(s.start_change(), Some(Job::Change(true))));
    }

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
