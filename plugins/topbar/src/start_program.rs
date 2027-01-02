//! Opens the program chosen for the Start button and the Win key instead of our Start (#1737); its file is
//! `winrust_common::start_program`.

use super::*;
use winrust_common::start_program::{line_for, parse};

/// (program, arguments), None = our own Start. The outer None: the file has not been read yet.
static CHOSEN: Mutex<Option<Option<(String, String)>>> = Mutex::new(None);

fn file() -> PathBuf {
    appdata_file(OPTS[Opt::StartProgram as usize].1)
}

pub(crate) fn chosen() -> Option<(String, String)> {
    CHOSEN.lock().unwrap().get_or_insert_with(|| std::fs::read_to_string(file()).ok().and_then(|s| parse(&s))).clone()
}

pub(crate) fn choose(exe: &str) {
    let line = line_for(exe);
    let _ = winrust_common::user_fs::write(file(), &line);
    *CHOSEN.lock().unwrap() = Some(parse(&line));
}

/// WinRust Settings changed the file: read it again at the next press.
pub(crate) fn reload() {
    *CHOSEN.lock().unwrap() = None;
}

/// The file is gone (`set_opt`): Start is ours again.
pub(crate) fn forget() {
    *CHOSEN.lock().unwrap() = Some(None);
}

/// Starts the chosen program for a Start click or a Win press. False when there is none, or when our Start is open and
/// the press is to close it: the caller opens or closes ours.
pub(crate) unsafe fn open_chosen() -> bool {
    if fly::is_open(fly::Kind::Start) {
        return false;
    }
    let Some((exe, args)) = chosen() else { return false };
    fly::close();
    AllowSetForegroundWindow(u32::MAX); // the bar got the press, the program's window has to come to the front (as in `open`)
    crate::shared::spawn(move || {
        // uninstalled since, or it did not start: our Start, so that the button never does nothing
        if !std::path::Path::new(&exe).is_file() || !i18n::launch::new_instance(&exe, &args, "") {
            unsafe { PostMessageW(BAR.load(Relaxed) as HWND, WIN_START, 1, 0) };
        }
    })
}

/// Whether the Win key on its own opens the search card (topbar-win-search.txt). An open Start is closed by the key as ever.
pub(crate) fn win_opens_search(choice: u32, start_open: bool) -> bool {
    choice == 1 && !start_open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_opens_search_only_when_chosen_and_start_is_closed() {
        assert!(!win_opens_search(0, false)); // the default: Start
        assert!(win_opens_search(1, false));
        assert!(!win_opens_search(1, true)); // the key closes an open Start
        assert!(!win_opens_search(7, false)); // a damaged file: the default
    }
}
