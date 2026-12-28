//! `%APPDATA%\topbar-tiler.txt`: the settings ("on mode gap ratio ring"), then one line per tiled window with its place from
//! before tiling ("hwnd pid show left top right bottom"), so a bar that was killed can still give the windows back. Pure.
use super::layout::{Mode, Rect};

#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Saved {
    pub on: bool,
    pub mode: Mode,
    pub gap: i32,
    pub ratio: i32,
    /// The glowing ring around the tile in front.
    pub ring: bool,
    /// (window, process, show state, normal rectangle)
    pub wins: Vec<(isize, u32, u32, Rect)>,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { on: false, mode: Mode::Dwindle, gap: 8, ratio: 50, ring: true, wins: Vec::new() }
    }
}

pub(crate) fn format(s: &Saved) -> String {
    let mode = if s.mode == Mode::Master { "master" } else { "dwindle" };
    let mut out = format!("{} {mode} {} {} {}\n", s.on as u8, s.gap, s.ratio, s.ring as u8);
    for &(w, pid, show, [l, t, r, b]) in &s.wins {
        out += &format!("{w} {pid} {show} {l} {t} {r} {b}\n");
    }
    out
}

/// A missing or damaged part falls back to its default; a damaged window line is skipped.
pub(crate) fn parse(text: &str) -> Saved {
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().unwrap_or("").split_whitespace().collect();
    let number = |i: usize, or: i32| head.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
    let d = Saved::default();
    Saved {
        on: head.first() == Some(&"1"),
        mode: if head.get(1) == Some(&"master") { Mode::Master } else { d.mode },
        gap: number(2, d.gap).clamp(0, 64),
        ratio: number(3, d.ratio).clamp(20, 80),
        ring: head.get(4) != Some(&"0"),
        wins: lines.filter_map(|l| {
            let v: Vec<i64> = l.split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
            let &[w, pid, show, a, b, c, d] = v.as_slice() else { return None };
            Some((w as isize, pid as u32, show as u32, [a as i32, b as i32, c as i32, d as i32]))
        }).collect(),
    }
}

/// Resolves `%APPDATA%\topbar-tiler.txt`; `None` when `%APPDATA%` is unset or empty (e.g. SYSTEM/different account).
pub(crate) fn restore_path(appdata: Option<&std::ffi::OsStr>) -> Option<std::path::PathBuf> {
    appdata.filter(|v| !v.is_empty()).map(|dir| std::path::PathBuf::from(dir).join("topbar-tiler.txt"))
}

/// Retains only entries matching `keep` while preserving user settings; returns `true` iff any entry was removed.
pub(crate) fn retain_wins(s: &mut Saved, keep: impl FnMut(&(isize, u32, u32, [i32; 4])) -> bool) -> bool {
    let before = s.wins.len();
    s.wins.retain(keep);
    s.wins.len() != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let s = Saved { on: true, mode: Mode::Master, gap: 12, ratio: 65, ring: false, wins: vec![(0x1234, 42, 1, [-1920, 0, -960, 540])] };
        assert_eq!(parse(&format(&s)), s);
    }

    #[test]
    fn damage_falls_back_to_the_defaults() {
        assert_eq!(parse(""), Saved::default());
        let s = parse("1 nonsense 999 x\n1 2 3\nbad line\n5 6 1 0 0 10 10");
        assert_eq!((s.on, s.mode, s.gap, s.ratio), (true, Mode::Dwindle, 64, 50));
        assert_eq!(s.wins, [(5, 6, 1, [0, 0, 10, 10])]);
    }

    #[test]
    fn retain_wins_keeps_skipped_live_entries_and_is_idempotent() {
        let mut s = Saved {
            on: true,
            mode: Mode::Master,
            gap: 14,
            ratio: 60,
            ring: false,
            wins: vec![
                (0x10, 99, 1, [0, 0, 800, 600]),
                (0x20, 100, 1, [10, 10, 500, 400]),
            ],
        };
        // Simulate restoring/dropping 0x10 while retaining hidden live window 0x20.
        assert!(retain_wins(&mut s, |&(w, ..)| w == 0x20));
        assert_eq!(s.wins, [(0x20, 100, 1, [10, 10, 500, 400])]);
        assert_eq!((s.on, s.mode, s.gap, s.ratio, s.ring), (true, Mode::Master, 14, 60, false));
        assert_eq!(parse(&format(&s)), s);
        // Second pass with same predicate must report false so caller does not rewrite unnecessarily.
        assert!(!retain_wins(&mut s, |&(w, ..)| w == 0x20));
    }

    #[test]
    fn restore_path_is_none_when_appdata_missing_or_empty() {
        use std::ffi::OsStr;
        assert_eq!(restore_path(None), None);
        assert_eq!(restore_path(Some(OsStr::new(""))), None);
        assert_eq!(restore_path(Some(OsStr::new(r"C:\Users\u\AppData\Roaming"))), Some(std::path::PathBuf::from(r"C:\Users\u\AppData\Roaming\topbar-tiler.txt")));
    }
}
