//! The shut-down box behind Alt+F4 on the desktop (#189). Explorer shows one there, so our desktop shows its own:
//! Windows' task dialog (keyboard, screen reader, high contrast and DPI come with it) with one command link per action.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::{task_dialog::{choose, FIRST_ID}, w};
use std::{ptr, sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst}};
use winrust_common::{power::Action, tr};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{HWND_TOPMOST, MB_ICONWARNING, MessageBoxW, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos},
};

static OPEN: AtomicBool = AtomicBool::new(false); // one box at a time
static BOX: AtomicIsize = AtomicIsize::new(0); // its window while it is on screen

/// Top to bottom. The first one has the focus, like in Explorer's box: Alt+F4, Enter shuts down.
const ACTIONS: [Action; 4] = [Action::ShutDown, Action::Restart, Action::Sleep, Action::SignOut];

fn action_of(id: i32) -> Option<Action> {
    usize::try_from(id - FIRST_ID).ok().and_then(|i| ACTIONS.get(i)).copied()
}

/// `&` marks the key that picks the line.
fn label(a: Action) -> &'static str {
    match a {
        Action::ShutDown => tr!("rust_explorer.shut_down"),
        Action::Restart => tr!("rust_explorer.restart"),
        Action::Sleep => tr!("rust_explorer.s_leep"),
        Action::SignOut => tr!("rust_explorer.sign_out"),
    }
}

const CREATED: u32 = 0; // TDN_CREATED
const DESTROYED: u32 = 5; // TDN_DESTROYED

/// The box has no owner (the desktop must stay at the bottom), so it is brought above the other windows itself.
unsafe extern "system" fn on_event(h: HWND, event: u32, _: WPARAM, _: LPARAM, _: isize) -> i32 {
    match event {
        CREATED => {
            BOX.store(h as isize, SeqCst);
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            SetForegroundWindow(h);
        }
        DESTROYED => BOX.store(0, SeqCst),
        _ => {}
    }
    0 // S_OK
}

/// Shows the box and waits. Ok(None): cancelled.
fn show() -> Result<Option<Action>, String> {
    let title = tr!("rust_explorer.shut_down_windows");
    let heading = tr!("rust_explorer.what_do_you_want_the_computer_to_do");
    let (picked, _) = choose(ptr::null_mut(), title, heading, "", &ACTIONS.map(label), None, Some(on_event))?;
    Ok(action_of(picked))
}

/// Opens the box, or brings the open one to the front. Returns at once: the box has its own thread, so the desktop keeps
/// working and Sleep (which returns only after wake-up) blocks nothing.
pub fn ask() {
    if OPEN.swap(true, SeqCst) {
        let h = BOX.load(SeqCst) as HWND;
        if !h.is_null() {
            unsafe { SetForegroundWindow(h) };
        }
        return;
    }
    std::thread::spawn(|| {
        let picked = show();
        OPEN.store(false, SeqCst); // before the action: after a sleep the box must open again at once
        let done = picked.and_then(|a| a.map_or(Ok(()), |a| a.run().map_err(|e| e.to_string())));
        if let Err(e) = done {
            let text = w(&format!("{}\n{e}", tr!("rust_explorer.that_did_not_work")));
            unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), w("WinRust").as_ptr(), winrust_common::message_flags() | MB_ICONWARNING) };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_ids_map_back_to_actions() {
        for (a, id) in ACTIONS.into_iter().zip(FIRST_ID..) {
            assert_eq!(action_of(id), Some(a));
        }
        assert_eq!(action_of(2), None); // IDCANCEL: Esc, Alt+F4, Cancel
        assert_eq!(action_of(0), None);
        assert_eq!(action_of(FIRST_ID + ACTIONS.len() as i32), None);
    }

    #[test]
    fn every_line_has_its_own_key() {
        let keys: std::collections::HashSet<_> = ACTIONS.into_iter().filter_map(|a| label(a).split_once('&')?.1.chars().next()).flat_map(char::to_lowercase).collect();
        assert_eq!(keys.len(), ACTIONS.len());
    }
}
