//! Opens the program chosen for the Start button and the Win key instead of our Start (#1737), its file is
//! `winrust_common::start_program`, or the one for the Win key alone (`winrust_common::startmenu::WinKey`).

use super::*;
use winrust_common::{start_program::{FILE, line_for, parse}, startmenu::{WIN_PROGRAM_FILE, WinKey}};

/// A chosen program: its file and what was read from it, the program and its arguments. The outer None: not read yet.
pub(crate) struct Program(&'static str, Mutex<Option<Option<(String, String)>>>);

/// For the Start button, and for the Win key while it opens Start.
pub(crate) static START: Program = Program(FILE, Mutex::new(None));
pub(crate) static WIN_KEY: Program = Program(WIN_PROGRAM_FILE, Mutex::new(None));

impl Program {
    pub(crate) fn chosen(&self) -> Option<(String, String)> {
        self.1.lock().unwrap().get_or_insert_with(|| std::fs::read_to_string(appdata_file(self.0)).ok().and_then(|s| parse(&s))).clone()
    }

    pub(crate) fn choose(&self, exe: &str) {
        let line = line_for(exe);
        let _ = winrust_common::user_fs::write(appdata_file(self.0), &line);
        *self.1.lock().unwrap() = Some(parse(&line));
    }
}

/// WinRust Settings changed the files: read them again at the next press.
pub(crate) fn reload() {
    for program in [&START, &WIN_KEY] { *program.1.lock().unwrap() = None; }
}

/// The file is gone (`set_opt`): Start is ours again.
pub(crate) fn forget() {
    *START.1.lock().unwrap() = Some(None);
}

/// Starts the program for a Start click or a Win press. False when none is chosen, or when our Start is open and the press
/// is to close it: the caller opens or closes ours.
pub(crate) unsafe fn open(program: &Program) -> bool {
    if fly::is_open(fly::Kind::Start) {
        return false;
    }
    let Some((exe, args)) = program.chosen() else { return false };
    fly::close();
    AllowSetForegroundWindow(u32::MAX); // the bar got the press, the program's window has to come to the front (as in `open`)
    crate::shared::spawn(move || {
        // uninstalled since, or it did not start: our Start, so that the button never does nothing
        if !std::path::Path::new(&exe).is_file() || !i18n::launch::new_instance(&exe, &args, "") {
            unsafe { PostMessageW(BAR.load(Relaxed) as HWND, WIN_START, 1, 0) };
        }
    })
}

/// What the Win key on its own opens now. An open Start is closed by the key as ever.
pub(crate) fn win_key(choice: u32, start_open: bool) -> WinKey {
    if start_open { WinKey::Start } else { WinKey::from_opt(choice) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_win_key_opens_what_was_chosen_and_closes_an_open_start() {
        assert_eq!([0, 1, 2, 7].map(|n| win_key(n, false)), [WinKey::Start, WinKey::Search, WinKey::Program, WinKey::Start]);
        for n in 0..3 { assert_eq!(win_key(n, true), WinKey::Start); }
    }
}
