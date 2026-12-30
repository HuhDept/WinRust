//! How long a start takes: a few lines per start of the bar, the desktop and rs-shell in
//! %LOCALAPPDATA%\WinRust\start-times.log. A sign-in cannot be started by hand to look at it, so this is always on.
use std::{io::Write, path::PathBuf, sync::OnceLock, time::{SystemTime, UNIX_EPOCH}};

const MOST: u64 = 64 * 1024; // some hundred starts; then it begins again
const LINES: u32 = 40; // of one process: a mark reached again and again must not fill the file

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("WinRust").join("start-times.log"))
}

fn now_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

/// When this process was made, ms since 1970: the loading of its DLLs counts too.
fn born_ms() -> u64 {
    static BORN: OnceLock<u64> = OnceLock::new();
    *BORN.get_or_init(|| {
        use windows_sys::Win32::{Foundation::FILETIME, System::Threading::{GetCurrentProcess, GetProcessTimes}};
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut born, mut a, mut b, mut c) = (zero, zero, zero, zero);
        if unsafe { GetProcessTimes(GetCurrentProcess(), &mut born, &mut a, &mut b, &mut c) } == 0 { return now_ms(); }
        unix_ms((born.dwHighDateTime as u64) << 32 | born.dwLowDateTime as u64)
    })
}

/// A FILETIME (100 ns since 1601) as ms since 1970.
fn unix_ms(filetime: u64) -> u64 { (filetime / 10_000).saturating_sub(11_644_473_600_000) }

fn line(who: &str, now: u64, born: u64, what: &str) -> String {
    format!("{}.{:03} {who} {:>6} ms  {what}\n", now / 1000, now % 1000, now.saturating_sub(born))
}

/// Notes that this program (`who`) has come to `what`.
pub fn mark(who: &str, what: &str) {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if cfg!(test) || COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= LINES { return; }
    let Some(f) = file() else { return };
    let text = line(who, now_ms(), born_ms(), what);
    if f.metadata().is_ok_and(|m| m.len() > MOST) { let _ = std::fs::remove_file(&f); }
    let open = || std::fs::OpenOptions::new().create(true).append(true).open(&f);
    // the folder is there on every start but the first
    if let Ok(mut o) = open().or_else(|e| { f.parent().map(std::fs::create_dir_all); open().map_err(|_| e) }) {
        let _ = o.write_all(text.as_bytes()); // in one piece: several programs write here
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_tells_the_moment_and_the_time_since_the_process_began() {
        assert_eq!(line("bar", 1_798_389_284_050, 1_798_389_282_000, "shown"), "1798389284.050 bar   2050 ms  shown\n");
        assert_eq!(line("bar", 5, 9, "x"), "0.005 bar      0 ms  x\n"); // the clock was set back
        assert_eq!(unix_ms(116_444_736_000_000_000 + 25_000), 2);
        assert!(born_ms() <= now_ms() && now_ms() - born_ms() < 3_600_000);
    }
}
