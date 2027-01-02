//! Protection history: what Defender itself still lists (`MSFT_MpThreatDetection` and `MSFT_MpThreat`), as Windows Security
//! shows it. The Defender event log is no source for it: an entry stays there after Defender has dropped the detection.

use super::wmi::{wmi_all, wmi_bool, wmi_connect_ns, wmi_str, wmi_str_list, wmi_u8};
use super::*;
use std::sync::atomic::Ordering::SeqCst;

/// The most detections the page lists.
const SHOWN: usize = 8;

#[derive(Debug, PartialEq)]
pub(super) enum History {
    /// Defender did not answer (turned off, replaced by another antivirus, access denied).
    Unavailable,
    List(Vec<Threat>),
}

#[derive(Debug, PartialEq)]
pub(super) struct Threat {
    pub name: String,
    /// Local time, "2026-12-31"; empty when Defender gave none.
    pub date: String,
    pub state: State,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    /// Still a danger: the only state that asks for attention.
    Active,
    /// Seen, and neither active nor settled (an action failed or was given up).
    Detected,
    Cleaned,
    Quarantined,
    Removed,
    Allowed,
    Blocked,
}

impl State {
    pub(super) fn label(self) -> &'static str {
        match self {
            State::Active => tr!("rust_settings.threat_active"),
            State::Detected => tr!("rust_settings.threat_detected"),
            State::Cleaned => tr!("rust_settings.threat_cleaned"),
            State::Quarantined => tr!("rust_settings.threat_quarantined"),
            State::Removed => tr!("rust_settings.threat_removed"),
            State::Allowed => tr!("rust_settings.threat_allowed"),
            State::Blocked => tr!("rust_settings.threat_blocked"),
        }
    }
}

/// One `MSFT_MpThreatDetection`.
#[derive(Default)]
pub(super) struct Detection {
    pub threat: String,
    pub status: u8,
    /// UTC, in FILETIME ticks.
    pub time: Option<u64>,
    pub resources: Vec<String>,
}

/// One `MSFT_MpThreat`.
pub(super) struct Known {
    pub id: String,
    pub name: String,
    pub active: Option<bool>,
}

/// `ThreatStatusID`, and whether Defender calls the threat active (`None`: it does not say).
pub(super) fn state_of(status: u8, active: Option<bool>) -> State {
    match status {
        5 => State::Allowed, // the user's own choice
        _ if active == Some(true) => State::Active,
        2 => State::Cleaned,
        3 => State::Quarantined,
        4 => State::Removed,
        6 => State::Blocked,
        // detected, or a failed action
        1 | 101..=107 if active.is_none() => State::Active,
        _ => State::Detected,
    }
}

/// The file of a detection that lists several things ("file:_C:\a", "process:_pid:12"): an archive before what is in it.
fn path_of(resources: &[String]) -> String {
    let of = |kind: &str| resources.iter().find_map(|r| r.strip_prefix(kind));
    of("containerfile:_")
        .or_else(|| of("file:_"))
        .or_else(|| resources.first().map(|r| r.split_once(":_").map_or(r.as_str(), |x| x.1)))
        .unwrap_or_default()
        .to_string()
}

/// The list of the page: active threats first, then the newest.
pub(super) fn threats(mut found: Vec<Detection>, known: &[Known]) -> Vec<Threat> {
    found.sort_by_key(|d| std::cmp::Reverse(d.time));
    let mut seen: Vec<String> = vec![];
    let mut out: Vec<Threat> = found
        .into_iter()
        .map(|d| {
            let k = known.iter().find(|k| k.id == d.threat);
            // "active" is said of the threat, not of one detection: it is about the newest one
            let newest = !seen.contains(&d.threat);
            let active = k.and_then(|k| k.active).map(|a| a && newest);
            let threat = Threat {
                name: k.map_or_else(|| d.threat.clone(), |k| k.name.clone()),
                date: d.time.and_then(local_day).unwrap_or_default(),
                state: state_of(d.status, active),
                path: path_of(&d.resources),
            };
            seen.push(d.threat);
            threat
        })
        .collect();
    out.sort_by_key(|t| t.state != State::Active);
    out.truncate(SHOWN);
    out
}

/// A WMI time ("20261231202527.123000+060": local time, then its minutes ahead of UTC) as UTC FILETIME ticks.
pub(super) fn utc_ticks(s: &str) -> Option<u64> {
    use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::SystemTimeToFileTime};
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<u16>().ok();
    let t = SYSTEMTIME { wYear: n(0..4)?, wMonth: n(4..6)?, wDay: n(6..8)?, wHour: n(8..10)?, wMinute: n(10..12)?, wSecond: n(12..14)?, ..Default::default() };
    let ahead: i64 = s.get(21..)?.parse().ok()?;
    let mut f = FILETIME::default();
    unsafe { SystemTimeToFileTime(&t, &mut f).ok()? };
    let ticks = (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    ticks.checked_add_signed(-ahead * 60 * 10_000_000)
}

fn local_day(utc: u64) -> Option<String> {
    use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    let f = FILETIME { dwLowDateTime: utc as u32, dwHighDateTime: (utc >> 32) as u32 };
    let (mut u, mut t) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&f, &mut u).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &u, &mut t).ok()?;
    }
    Some(format!("{}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay))
}

fn ask_defender() -> Option<Vec<Threat>> {
    let svc = wmi_connect_ns(DEFENDER_NS)?;
    let found = wmi_all(&svc, "SELECT * FROM MSFT_MpThreatDetection")?;
    let known = wmi_all(&svc, "SELECT * FROM MSFT_MpThreat")?;
    let found = found.iter().map(|o| Detection {
        threat: wmi_str(o, "ThreatID").unwrap_or_default(),
        status: wmi_u8(o, "ThreatStatusID").unwrap_or(0),
        time: wmi_str(o, "InitialDetectionTime").and_then(|s| utc_ticks(&s)),
        resources: wmi_str_list(o, "Resources").unwrap_or_default(),
    });
    let known: Vec<Known> = known
        .iter()
        .filter_map(|o| Some(Known { id: wmi_str(o, "ThreatID")?, name: wmi_str(o, "ThreatName")?, active: wmi_bool(o, "IsActive") }))
        .collect();
    Some(threats(found.collect(), &known))
}

pub(super) fn read_threats() {
    if READING.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        *THREATS.lock().unwrap() = Some(ask_defender().map_or(History::Unavailable, History::List));
        READING.store(false, SeqCst);
        ping();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detection(threat: &str, status: u8, time: &str, resources: &[&str]) -> Detection {
        Detection { threat: threat.into(), status, time: utc_ticks(time), resources: resources.iter().map(|r| r.to_string()).collect() }
    }

    fn known(id: &str, active: bool) -> Known {
        Known { id: id.into(), name: format!("Name {id}"), active: Some(active) }
    }

    #[test]
    fn a_settled_detection_is_listed_without_a_warning() {
        let found = vec![detection("7", 4, "20261231202527.000000+000", &[r"file:_C:\a.com", r"file:_C:\b.com"])];
        let got = threats(found, &[known("7", false)]);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].name.as_str(), got[0].state, got[0].path.as_str()), ("Name 7", State::Removed, r"C:\a.com"));
        assert!(!got[0].date.is_empty());
    }

    #[test]
    fn nothing_from_defender_is_an_empty_list() {
        assert!(threats(vec![], &[known("7", false)]).is_empty());
    }

    #[test]
    fn only_the_newest_detection_of_an_active_threat_is_active_and_comes_first() {
        let found = vec![
            detection("1", 3, "20261201100000.000000+000", &[]),
            detection("2", 4, "20261230100000.000000+000", &[]),
            detection("1", 1, "20261220100000.000000+000", &[]),
        ];
        let got = threats(found, &[known("1", true), known("2", false)]);
        let states: Vec<_> = got.iter().map(|t| (t.name.as_str(), t.state)).collect();
        assert_eq!(states, [("Name 1", State::Active), ("Name 2", State::Removed), ("Name 1", State::Quarantined)]);
    }

    #[test]
    fn an_old_active_threat_is_not_cut_off_by_newer_ones() {
        let mut found: Vec<_> = (10..22).map(|d| detection("2", 4, &format!("202612{d}100000.000000+000"), &[])).collect();
        found.push(detection("1", 1, "20261101100000.000000+000", &[]));
        let got = threats(found, &[known("1", true), known("2", false)]);
        assert_eq!(got.len(), SHOWN);
        assert_eq!(got[0].state, State::Active);
    }

    #[test]
    fn states_follow_defender() {
        for (status, active, want) in [
            (1, Some(false), State::Detected),
            (1, None, State::Active),
            (2, Some(false), State::Cleaned),
            (3, Some(false), State::Quarantined),
            (3, None, State::Quarantined),
            (4, Some(true), State::Active),
            (5, Some(true), State::Allowed),
            (6, Some(false), State::Blocked),
            (102, None, State::Active),
            (102, Some(false), State::Detected),
            (0, None, State::Detected),
        ] {
            assert_eq!(state_of(status, active), want, "{status} {active:?}");
        }
    }

    #[test]
    fn the_path_is_the_file_or_its_archive() {
        let p = |r: &[&str]| path_of(&r.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(p(&["process:_pid:12", r"file:_C:\x.exe"]), r"C:\x.exe");
        assert_eq!(p(&[r"file:_C:\a.zip->x.exe", r"containerfile:_C:\a.zip"]), r"C:\a.zip");
        assert_eq!(p(&["regkey:_HKLM\\x"]), "HKLM\\x");
        assert_eq!(p(&[]), "");
    }

    #[test]
    fn wmi_times_are_read_with_their_offset() {
        let utc = utc_ticks("20261231202527.123000+000");
        assert!(utc.is_some());
        assert_eq!(utc_ticks("20261231222527.123000+120"), utc);
        assert_eq!(utc_ticks("20261231152527.123000-300"), utc);
        for bad in ["", "2026-12-31", "20261331202527.000000+000", "20261231202527.000000"] {
            assert_eq!(utc_ticks(bad), None, "{bad}");
        }
    }
}
