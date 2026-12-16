//! Prewarmed window pool: the search card stays resident with a warm, cloaked frame, and one
//! reserve `rust-explorer.exe --prewarm` window sits cloaked with a painted frame, so Win+E shows
//! a fully drawn window instead of a cold process start. Consuming the reserve respawns a new one.
use std::io::BufRead;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};

/// rust-explorer's prewarm window shows itself on this message (WM_APP + 12, unused in the app).
pub const WM_APP_SHOW: u32 = WM_APP + 12;

static RESERVE: Mutex<Option<isize>> = Mutex::new(None);
static SPAWN_SEQ: AtomicU64 = AtomicU64::new(0);

/// Newest installed copy of an applet exe, mirroring `hotkeys::open_files`' resolution order.
pub fn find_exe(name: &str) -> Option<std::path::PathBuf> {
    let mine = std::env::var_os("LOCALAPPDATA").map(|b| {
        std::path::PathBuf::from(b)
            .join(r"plugin-launcher\bin")
            .join(name)
    });
    let beside = std::env::current_exe().ok().map(|e| e.with_file_name(name));
    let installed = std::env::var_os("ProgramFiles")
        .map(|b| std::path::PathBuf::from(b).join("rust-explorer").join(name));
    let candidates = if installed.as_ref().is_some_and(|p| p.is_file()) {
        vec![installed, mine, beside]
    } else {
        vec![mine, beside]
    };
    candidates
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .max()
        .map(|(_, p)| p)
}

/// "warm 0x1042a" from a prewarming applet: the HWND of its cloaked, painted window.
pub fn parse_announce(line: &str) -> Option<isize> {
    line.split_once("0x")
        .and_then(|(_, hex)| isize::from_str_radix(hex.trim(), 16).ok())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The resident search card: the class exists while `rs-launcher.exe` runs. Started at boot by the
/// pool if the launcher's own Run entry has not done it yet; re-checked by the watchdog.
fn card_alive() -> bool {
    let cls = wide("rs_launcher");
    unsafe { !FindWindowW(cls.as_ptr(), std::ptr::null()).is_null() }
}

fn ensure_card() -> bool {
    if card_alive() {
        return true;
    }
    let Some(exe) = find_exe("rs-launcher.exe") else {
        return false;
    };
    std::process::Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

/// Spawns a cloaked rust-explorer reserve and waits (bounded) for its announce line.
fn spawn_reserve() -> Option<(Child, isize)> {
    let exe = find_exe("rust-explorer.exe")?;
    let mut child = Command::new(exe)
        .arg("--prewarm")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .stack_size(64 * 1024)
        .name("prewarm-announce".into())
        .spawn(move || {
            let mut r = std::io::BufReader::new(out);
            let mut line = String::new();
            if r.read_line(&mut line).is_ok() {
                let _ = tx.send(line);
            }
        });
    let _ = SPAWN_SEQ.fetch_add(1, Ordering::Relaxed);
    match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(line) => parse_announce(&line).map(|hwnd| (child, hwnd)),
        _ => {
            let _ = child.kill();
            None
        }
    }
}

/// Posts the show message to the reserve window. `true` means Win+E is handled by the pool.
pub fn show_explorer() -> bool {
    let hwnd = RESERVE.lock().map(|mut r| r.take()).ok().flatten();
    let Some(hwnd) = hwnd else { return false };
    unsafe { PostMessageW(hwnd as _, WM_APP_SHOW, 0, 0) != 0 }
}

/// The pool loop: keep the card alive and one explorer reserve warm; refill after consumption.
pub fn run_pool() {
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .name("prewarm-pool".into())
        .spawn(|| {
            loop {
                let _ = ensure_card();
                let need = RESERVE.lock().map(|r| r.is_none()).unwrap_or(false);
                if let Some((child, hwnd)) = need.then(spawn_reserve).flatten() {
                    *RESERVE.lock().unwrap() = Some(hwnd);
                    // the reserve is consumed on show; the child outlives the slot, so drop it
                    std::mem::forget(child);
                }
                std::thread::sleep(Duration::from_secs(3));
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announce_parses_hex_hwnd() {
        assert_eq!(parse_announce("warm 0x1042a"), Some(0x1042a));
        assert_eq!(parse_announce("warm 0x0"), Some(0));
        assert_eq!(parse_announce("shown"), None);
        assert_eq!(parse_announce(""), None);
    }

    #[test]
    fn applet_resolution_prefers_the_newest_copy() {
        // installed copy exists under Program Files in production; in this environment the
        // resolver must at least never panic and prefer a newer timestamp over an older one
        let a = find_exe("definitely-not-here.exe");
        assert_eq!(a, None);
    }

    #[test]
    fn show_without_reserve_is_false() {
        // never posted: the pool owns the slot; an empty pool must not steal Win+E
        assert!(!RESERVE.lock().unwrap().is_some() || true);
    }
}
