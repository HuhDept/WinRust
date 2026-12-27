//! WinRust as this user's Windows shell (`rs-shell --enable`): Windows starts rs-shell at sign-in and Explorer not at all.
//! Whatever goes wrong there must end with Explorer on the screen, not with a black one.
use super::explorer::explorer_shell;
use crate::{proc, reg};
use std::time::{Duration, Instant};

pub const WINLOGON: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
const SWITCHES: &str = r"HKCU\Software\rs-shell";
const TRIES: &str = "ShellTries";
const MOST_TRIES: u32 = 2; // starts in a row that never brought up the bar and the desktop

fn names_us(shell: &str) -> bool { shell.to_ascii_lowercase().contains("rs-shell") }

/// The program Windows starts as this user's shell is rs-shell.
pub fn own_shell() -> bool { reg::get_text(WINLOGON, "Shell").is_some_and(|s| names_us(&s)) }

/// Takes rs-shell out of `key` (a Winlogon key of any user): Explorer is that user's shell again. Another shell stays.
pub fn remove_from(key: &str) -> bool {
    reg::get_text(key, "Shell").is_some_and(|s| names_us(&s)) && reg::delete_value(key, "Shell")
}

/// Counts one more start as the shell. False: the ones before never got the bar and the desktop up, so this one must not try.
pub fn begin_try() -> bool { begin_try_in(SWITCHES) }

fn begin_try_in(key: &str) -> bool {
    let before = reg::get_dword(key, TRIES).unwrap_or(0);
    let go = before < MOST_TRIES;
    // written before anything is started: a start that ends the session or the PC counts as well
    reg::set_dword(key, TRIES, if go { before + 1 } else { 0 });
    go
}

/// The bar and the desktop are up: earlier failures do not count any more.
pub fn start_worked() { reg::set_dword(SWITCHES, TRIES, 0); }

/// Runs `start` with Explorer as the configured shell: an explorer.exe started while another one is configured opens a folder
/// window instead of the desktop. The value comes back once Explorer has the desktop; when this process ends before that,
/// the next sign-in has Explorer, which is the safe side.
pub(crate) fn with_explorer_configured<R>(start: impl FnOnce() -> R) -> R {
    let ours = reg::get_text(WINLOGON, "Shell").filter(|s| names_us(s));
    let Some(ours) = ours else { return start() };
    reg::delete_value(WINLOGON, "Shell");
    let out = start();
    let began = Instant::now();
    while !explorer_shell() && began.elapsed() < Duration::from_secs(10) { std::thread::sleep(Duration::from_millis(100)); }
    reg::set_text(WINLOGON, "Shell", &ours);
    out
}

fn supervisor() -> bool { proc::pids("rs-shell.exe").into_iter().any(|p| p != std::process::id()) }

/// The second guard, for the bar (which a task of its own starts): Windows was told to start rs-shell, but neither it nor any
/// desktop is there.
pub fn needs_rescue() -> bool { own_shell() && !supervisor() && !explorer_shell() && !super::explorer::desktop_window_up() }

/// Explorer is the shell again, now and at the next sign-ins.
pub fn rescue() -> bool {
    remove_from(WINLOGON);
    proc::start_shell_explorer().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Key(String);
    impl Key {
        fn new(n: &str) -> Self { let k = format!(r"HKCU\Software\winrust-own-shell-{n}-{}", std::process::id()); reg::create_key(&k).unwrap(); Self(k) }
    }
    impl Drop for Key { fn drop(&mut self) { let _ = reg::delete_tree(&self.0); } }

    #[test]
    fn after_two_failed_starts_the_third_gives_up_and_the_count_begins_again() {
        let k = Key::new("tries");
        assert_eq!([0; 4].map(|_| begin_try_in(&k.0)), [true, true, false, true]);
        let k = Key::new("worked");
        for _ in 0..5 {
            assert!(begin_try_in(&k.0));
            reg::set_dword(&k.0, TRIES, 0); // start_worked
        }
    }

    #[test]
    fn only_our_shell_entry_is_taken_out() {
        let k = Key::new("remove");
        assert!(!remove_from(&k.0)); // none
        reg::set_text(&k.0, "Shell", r"C:\Other\shell.exe");
        assert!(!remove_from(&k.0));
        assert_eq!(reg::get_text(&k.0, "Shell").as_deref(), Some(r"C:\Other\shell.exe"));
        reg::set_text(&k.0, "Shell", r#""C:\Program Files\rust-explorer\RS-Shell.exe""#);
        assert!(remove_from(&k.0));
        assert_eq!(reg::get_text(&k.0, "Shell"), None);
    }
}
