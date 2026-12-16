//! The resident shell stack: the Win-chord FSM hook, the IPC broker, the screensaver guard and the
//! topbar watchdog. `winrust-shell` runs all four in ONE process (see crates/winrust-shell); the
//! classic `reshell.exe` binary keeps working for existing Run keys and scheduled tasks.
pub mod hotkeys;
pub mod ipc;
pub mod prewarm;
pub mod saver;
pub mod watchdog;
