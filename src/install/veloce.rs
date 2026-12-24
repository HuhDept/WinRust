//! veloce: a top bar, a dock and a launcher that take the taskbar's place while they run (plugins/veloce). Explorer keeps
//! running; nothing in Windows' own settings is changed. What the install puts down, all of it taken away again by the
//! uninstall:
//! - `Program Files\veloce\veloce.exe` and the Start menu shortcut "Veloce";
//! - `%ProgramData%\WinRust\veloce.toml` and `palette.toml`, only when there are none (an update keeps the user's);
//! - start at sign-in: the value `Veloce` under the user's `Run` key.
//!
//! veloce itself runs from a copy in `%LOCALAPPDATA%\Veloce\run\` (plugins/veloce/src/runcopy.rs), so the file here is
//! never in use: an update replaces it, and the next start picks it up.
use crate::*;

pub(crate) fn vl_dir() -> PathBuf {
    program_files().join("veloce")
}

const VL_EXE: &str = "veloce.exe";
const VL_LNK: &str = "Veloce";
const VL_RUN: &str = "Veloce";

/// The settings shipped with veloce: written only where the user has none.
const VL_SETTINGS: [(&str, &str); 2] = [("veloce.toml", include_str!("../../veloce.toml")), ("palette.toml", include_str!("../../palette.toml"))];

fn settings_dir() -> PathBuf {
    program_data().join("WinRust")
}

/// Asks a running veloce to end as on its "Quit veloce" (it gives the taskbar and the screen's work area back, and ends
/// WinRust's desktop if it started it), waits for it, then ends what is left: its copies and their watchers.
fn vl_quit() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, RegisterWindowMessageW};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    for _ in 0..25 {
        let host = unsafe { FindWindowW(w("WinRustVeloce").as_ptr(), w("veloce").as_ptr()) };
        if host.is_null() {
            break;
        }
        // the message veloce answers by ending, also from a process with other rights (runcopy::sys::quit_message)
        unsafe { PostMessageW(host, RegisterWindowMessageW(w("WinRustVeloceQuit").as_ptr()), 0, 0) };
        thread::sleep(std::time::Duration::from_millis(200));
    }
    // the copies are named veloce-<size>-<time>.exe; the build itself may be running too (a developer's)
    for (pid, name) in i18n::proc::list() {
        let n = name.to_lowercase();
        if n == VL_EXE || (n.starts_with("veloce-") && n.ends_with(".exe")) {
            i18n::proc::kill(pid);
        }
    }
}

pub(crate) fn vl_install() -> Result<(), String> {
    vl_quit();
    tool_install(VL_EXE, &vl_dir(), Some(VL_LNK))?;
    let exe = vl_dir().join(VL_EXE);
    // a veloce that was killed may have left the taskbar hidden
    soft("veloce --restore", run(&exe.to_string_lossy(), &["--restore"]));
    let dir = settings_dir();
    for (name, text) in VL_SETTINGS {
        let p = dir.join(name);
        if !p.exists() {
            soft(&p.display().to_string(), fs::create_dir_all(&dir).and_then(|_| fs::write(&p, text)).map_err(|e| e.to_string()));
        }
    }
    // start at sign-in: veloce rewrites this value to its newest copy each time it starts
    run("reg", &["add", RUN_KEY, "/v", VL_RUN, "/t", "REG_SZ", "/d", &format!("\"{}\" --autostart", exe.display()), "/f"])?;
    let _ = winrust_common::launch::program(&exe.to_string_lossy()); // now, with the user's normal rights
    Ok(())
}

pub(crate) fn vl_uninstall() -> Result<(), String> {
    vl_quit();
    let _ = run("reg", &["delete", RUN_KEY, "/v", VL_RUN, "/f"]);
    let exe = vl_dir().join(VL_EXE);
    if exe.is_file() {
        soft("veloce --restore", run(&exe.to_string_lossy(), &["--restore"]));
    }
    tool_remove(VL_EXE, &vl_dir(), Some(VL_LNK));
    // the settings go only while they are still the shipped ones: the user's own edits stay
    for (name, text) in VL_SETTINGS {
        let p = settings_dir().join(name);
        if fs::read_to_string(&p).is_ok_and(|t| t == text) {
            let _ = fs::remove_file(&p);
        }
    }
    // the folders go only when nothing else is in them (other WinRust plugins and the user's pins live there too)
    let _ = fs::remove_dir(settings_dir());
    if let Some(roaming) = std::env::var_os("APPDATA") {
        let _ = fs::remove_dir(Path::new(&roaming).join("WinRust"));
    }
    // the copies veloce ran from and its log (the signed-in user's, as rust-search does)
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let _ = fs::remove_dir_all(Path::new(&local).join("Veloce"));
    }
    Ok(())
}
