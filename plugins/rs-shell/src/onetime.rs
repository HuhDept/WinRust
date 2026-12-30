//! Jobs Windows' own shell does once at a sign-in: the machine's RunOnce entries (the rest of a setup or an update) and Active
//! Setup (per-user parts of installed programs). While one waits, that sign-in uses Explorer, or the job would be lost.
use winrust_common::reg;

const RUN_ONCE: [&str; 2] = [r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce", r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce"];
const ACTIVE: [&str; 2] = [r"SOFTWARE\Microsoft\Active Setup\Installed Components", r"SOFTWARE\WOW6432Node\Microsoft\Active Setup\Installed Components"];

/// "4,0,1,2" as numbers; a missing or strange part is 0.
fn version(v: &str) -> Vec<u32> {
    let mut n: Vec<u32> = v.split([',', '.']).map(|p| p.trim().parse().unwrap_or(0)).collect();
    while n.last() == Some(&0) { n.pop(); }
    n
}

/// Whether Active Setup would run a component: it has a command, is not switched off, and the user had no run of this version.
fn due(stub: Option<&str>, installed: Option<u32>, machine: Option<&str>, user: Option<&str>, user_ran: bool) -> bool {
    stub.is_some_and(|s| !s.trim().is_empty()) && installed != Some(0)
        && (!user_ran || machine.is_some_and(|m| version(m) > version(user.unwrap_or(""))))
}

fn active_setup() -> Option<String> {
    ACTIVE.iter().find_map(|k| reg::subkeys(&format!(r"HKLM\{k}")).into_iter().find(|id| {
        let (m, u) = (format!(r"HKLM\{k}\{id}"), format!(r"HKCU\{k}\{id}"));
        let text = |key: &str, n: &str| reg::get_text(key, n);
        due(text(&m, "StubPath").as_deref(), reg::get_dword(&m, "IsInstalled"), text(&m, "Version").as_deref(), text(&u, "Version").as_deref(), reg::exists(&u, None))
    }))
}

/// The first job that waits, for the log.
pub(crate) fn waiting() -> Option<String> {
    RUN_ONCE.iter().find_map(|k| reg::values(k).into_iter().find(|v| !v.0.is_empty()).map(|v| format!("RunOnce {}", v.0)))
        .or_else(|| active_setup().map(|id| format!("Active Setup {id}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_component_runs_once_for_each_version() {
        let stub = Some("setup.exe /user");
        assert!(due(stub, None, Some("1,0"), None, false)); // never ran for this user
        assert!(due(stub, Some(1), Some("4,10,0,0"), Some("4,9,0,0"), true)); // a newer one: 10 is more than 9
        assert!(!due(stub, Some(1), Some("4,9"), Some("4,9,0,0"), true));
        assert!(!due(stub, Some(1), None, None, true));
        assert!(!due(stub, Some(0), Some("9"), None, false)); // switched off
        assert!(!due(Some(" "), Some(1), Some("9"), None, false));
        assert!(!due(None, None, Some("9"), None, false));
    }

    #[test]
    #[ignore = "reads the machine: shows what would hold up a start without Explorer"]
    fn shows_what_waits_here() { println!("waiting: {:?}", waiting()); }
}
