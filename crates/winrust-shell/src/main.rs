//! winrust-shell: the resident modules in one process. Runs the whole ReShell stack (the Win-chord
//! hook FSM, the IPC broker, the screensaver guard, the topbar watchdog) as one binary so the session
//! pays for one runtime instead of several; fonts and the LocaleCatalog are process-wide, so every
//! service inside reads the same catalog without extra copies. topbar and rust-search stay their own
//! processes on purpose: the bar must survive a hung search daemon, and rust-search needs panic =
//! unwind (the shared workspace profile is panic = abort), so it cannot move into this binary yet.
use reshell::{hotkeys, ipc, saver, watchdog};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let code = match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["saver", m @ ("on" | "off")] => saver::run(*m == "on"),
        ["shell"] | ["hotkeys"] | ["reshell"] | [] => {
            // one hook per session: a mutex keeps the copy in Program Files and this one from doubling keys
            unsafe {
                use windows_sys::Win32::{
                    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
                    System::Threading::CreateMutexW,
                };
                let name: Vec<u16> = "Local\\reshell-hotkeys\0".encode_utf16().collect();
                CreateMutexW(std::ptr::null(), 0, name.as_ptr());
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    std::process::exit(0);
                }
            }
            unsafe { windows_sys::Win32::System::Console::FreeConsole() };
            ipc::spawn_server();
            reshell::prewarm::run_pool();
            let _ = std::thread::Builder::new()
                .stack_size(128 * 1024)
                .name("watchdog".into())
                .spawn(watchdog::run);
            hotkeys::run()
        }
        _ => {
            eprintln!("usage: winrust-shell saver on|off | shell (default)");
            2
        }
    };
    std::process::exit(code);
}
