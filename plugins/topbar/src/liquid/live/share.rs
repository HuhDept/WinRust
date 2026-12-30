//! Whether somebody else gets the picture of this screen: a remote session, a remote control, a call with the screen shared.
//! Live glass has our windows left out of every copy of the screen, so it rests until that is over: the bar is seen there.

use super::*;
use windows_sys::Win32::System::{RemoteDesktop::ProcessIdToSessionId, SystemInformation::GetSystemTimeAsFileTime};

const EVERY: u64 = 2000; // ms between two looks
static SHARED: AtomicBool = AtomicBool::new(false);
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The screen was shared when it was last looked at.
pub(crate) fn shared() -> bool {
    SHARED.load(Relaxed)
}

/// Looks again when it is time to.
pub(super) fn check() -> bool {
    let now = unsafe { crate::now_ms() };
    if now >= NEXT.load(Relaxed) {
        NEXT.store(now + EVERY, Relaxed);
        let is = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 || {
            let all = winrust_common::proc::list();
            all.iter().any(|(pid, exe)| sends(exe, || here(*pid), || winrust_common::proc::cmdline(*pid))) || filmed(&all)
        };
        if SHARED.swap(is, Relaxed) != is { note(if is { "screen shared" } else { "screen no longer shared" }); }
    }
    shared()
}

/// The process belongs to the user at this screen.
fn here(pid: u32) -> bool {
    let (mut a, mut b) = (0, 0);
    unsafe { ProcessIdToSessionId(pid, &mut a) != 0 && ProcessIdToSessionId(std::process::id(), &mut b) != 0 && a == b }
}

/// `exe` runs only while it sends this screen to somebody. `here`: it runs at this screen; `line`: its command line, None
/// when it belongs to the system.
fn sends(exe: &str, here: impl Fn() -> bool, line: impl Fn() -> Option<String>) -> bool {
    let exe = exe.to_ascii_lowercase();
    match exe.as_str() {
        // TeamViewer, Zoom, Chrome Remote Desktop, Quick Assist, OBS
        "teamviewer_desktop.exe" | "cpthost.exe" | "remoting_desktop.exe" | "quickassist.exe" | "obs64.exe" => here(),
        "rustdesk.exe" => here() && line().is_some_and(|l| l.contains("--cm")), // its window for who is connected
        // its icon and its window are the user's; what sends the screen is started by its service
        e if e.starts_with("anydesk") && e.ends_with(".exe") => here() && line().is_none_or(|l| l.contains("--backend")),
        _ => false,
    }
}

/// A program films the screen through Windows (Discord, Teams, browsers): Windows writes down when each began and stopped.
fn filmed(all: &[(u32, String)]) -> bool {
    use winrust_common::reg::{get_qword, subkeys};
    let boot = unsafe {
        let mut t = std::mem::zeroed();
        GetSystemTimeAsFileTime(&mut t);
        ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64).saturating_sub(crate::now_ms() * 10_000)
    };
    ["graphicsCaptureProgrammatic", "graphicsCaptureWithoutBorder"].iter().any(|kind| {
        let root = format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{kind}");
        let now = |key: &str| get_qword(key, "LastUsedTimeStart").zip(get_qword(key, "LastUsedTimeStop")).is_some_and(|(from, to)| films(from, to, boot));
        subkeys(&root).iter().any(|k| if k == "NonPackaged" {
            // the whole path of the exe, with # for \; one that crashed never wrote that it stopped
            let desk = format!(r"{root}\{k}");
            subkeys(&desk).iter().any(|p| {
                let exe = p.rsplit('#').next().unwrap_or(p);
                !exe.eq_ignore_ascii_case("topbar.exe") && now(&format!(r"{desk}\{p}")) && all.iter().any(|(_, n)| n.eq_ignore_ascii_case(exe))
            })
        } else { now(&format!(r"{root}\{k}")) })
    })
}

/// It began since Windows started and has not stopped.
fn films(from: u64, to: u64, boot: u64) -> bool {
    to == 0 && from > boot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_sends_the_screen_counts() {
        let line = |s: &'static str| move || Some(s.to_string());
        assert!(!sends("AnyDesk.exe", || true, line("AnyDesk.exe --control"))); // its icon
        assert!(!sends("AnyDesk.exe", || true, line("AnyDesk.exe"))); // looking at another PC
        assert!(!sends("AnyDesk.exe", || false, || None)); // its service
        assert!(sends("AnyDesk.exe", || true, || None) && sends("AnyDesk.exe", || true, line("AnyDesk.exe --backend")));
        assert!(!sends("rustdesk.exe", || true, line("rustdesk.exe --tray")) && !sends("rustdesk.exe", || true, || None));
        assert!(sends("rustdesk.exe", || true, line("rustdesk.exe --cm")));
        assert!(sends("CptHost.exe", || true, || None) && !sends("CptHost.exe", || false, || None) && !sends("Zoom.exe", || true, || None));
    }

    #[test]
    fn a_film_counts_until_it_stops() {
        assert!(films(20, 0, 10));
        assert!(!films(20, 30, 10) && !films(5, 0, 10) && !films(0, 0, 10)); // over, from before the restart, never
    }
}
