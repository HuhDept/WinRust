//! Reminders of the calendar flyout: added for a day with "HH:MM text", kept in `%APPDATA%\topbar-reminders.txt`
//! (one `yyyy-mm-dd hh:mm|text` per line), shown in a message box when they fall due. One that repeats says so after the time:
//! `hh:mm:daily`, `hh:mm:weekly`, `hh:mm:monthly31`; a bar that does not know this yet reads it as a single one.

use std::sync::{LazyLock, Mutex};

type Day = (i32, i32, i32); // y, m, d
type When = (i32, i32, i32, i32, i32); // y, m, d, hh, mm

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Every {
    #[default]
    Once,
    Day,
    Week,
    Month(i32), // the day of the month it was set for: `at` has an earlier one in a shorter month
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rem {
    pub at: When, // of one that repeats: the next time
    pub text: String,
    pub every: Every,
}

static LIST: LazyLock<Mutex<Vec<Rem>>> = LazyLock::new(|| Mutex::new(load()));

fn file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("topbar-reminders.txt")
}

fn load() -> Vec<Rem> {
    let mut v: Vec<Rem> = std::fs::read_to_string(file()).unwrap_or_default().lines().filter_map(line).collect();
    v.sort_by_key(|r| r.at);
    v
}

fn line(l: &str) -> Option<Rem> {
    let (when, text) = l.split_once('|')?;
    let (date, time) = when.split_once(' ')?;
    let mut d = date.split('-').map(|x| x.parse::<i32>());
    let mut t = time.split(':');
    let at = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?, t.next()?.parse().ok()?, t.next()?.parse().ok()?);
    // only a date that exists can be counted on from
    let real = (1..=9999).contains(&at.0) && (1..=12).contains(&at.1) && (1..=month_days(at.0, at.1)).contains(&at.2);
    let every = match t.next().filter(|_| real) {
        Some("daily") => Every::Day,
        Some("weekly") => Every::Week,
        Some(m) => m.strip_prefix("monthly").and_then(|d| d.parse().ok()).filter(|d| (1..=31).contains(d)).map_or(Every::Once, Every::Month),
        None => Every::Once,
    };
    Some(Rem { at, text: text.to_string(), every })
}

fn to_line(r: &Rem) -> String {
    let every = match r.every {
        Every::Once => String::new(),
        Every::Day => ":daily".into(),
        Every::Week => ":weekly".into(),
        Every::Month(d) => format!(":monthly{d}"),
    };
    format!("{:04}-{:02}-{:02} {:02}:{:02}{every}|{}\n", r.at.0, r.at.1, r.at.2, r.at.3, r.at.4, r.text)
}

fn save(v: &[Rem]) {
    let _ = std::fs::write(file(), v.iter().map(to_line).collect::<String>());
}

fn month_days(y: i32, m: i32) -> i32 {
    let first = |y: i32, m: i32| crate::lunar::days_from_civil(y, m as u32, 1);
    if m == 12 { 31 } else { first(y, m + 1) - first(y, m) }
}

fn next_day((y, m, d): Day) -> Day {
    if d < month_days(y, m) { (y, m, d + 1) } else if m < 12 { (y, m + 1, 1) } else { (y + 1, 1, 1) }
}

/// Is `r` set for this day? One that repeats: from its next time on.
fn occurs(r: &Rem, day: Day) -> bool {
    let start = (r.at.0, r.at.1, r.at.2);
    let days = |d: Day| crate::lunar::days_from_civil(d.0, d.1 as u32, d.2 as u32);
    match r.every {
        Every::Once => day == start,
        Every::Day => day >= start,
        Every::Week => day >= start && (days(day) - days(start)) % 7 == 0,
        Every::Month(d) => day >= start && day.2 == d.min(month_days(day.0, day.1)), // the 31st: the last day of a shorter month
    }
}

/// The first time of `r` after `n`; the ones in between are skipped. By the clock on the wall, so daylight saving does not
/// move it; a time in the hour the clock skips is due when it jumps, one in the hour it repeats is due once.
fn next_after(r: &Rem, n: When) -> When {
    if r.every == Every::Once {
        return r.at;
    }
    let mut day = (r.at.0, r.at.1, r.at.2).max((n.0, n.1, n.2));
    loop {
        let at = (day.0, day.1, day.2, r.at.3, r.at.4);
        if at > n && occurs(r, day) {
            return at;
        }
        day = next_day(day);
    }
}

/// `r` made to repeat, on the weekday or the day of the month it is for. A first time already gone is skipped.
pub fn repeating(mut r: Rem, every: Every, now: When) -> Rem {
    r.every = if let Every::Month(_) = every { Every::Month(r.at.2) } else { every };
    r.at = next_after(&r, now);
    r
}

/// Takes the due ones out; those that repeat go back in with their next time.
fn take_due(rows: &mut Vec<Rem>, n: When) -> Vec<Rem> {
    let (due, mut keep): (Vec<_>, Vec<_>) = rows.drain(..).partition(|r| r.at <= n);
    keep.extend(due.iter().filter(|r| r.every != Every::Once).map(|r| Rem { at: next_after(r, n), ..r.clone() }));
    keep.sort_by_key(|r| r.at);
    *rows = keep;
    due
}

fn clock(first: &str) -> Option<(i32, i32)> {
    first.split_once(':').and_then(|(h, m)| Some((h.parse::<i32>().ok()?, m.parse::<i32>().ok()?))).filter(|&(h, m)| (0..24).contains(&h) && (0..60).contains(&m))
}

/// Only replace a prefix the reminder parser would read as a time.
pub(crate) fn without_time(draft: &str) -> &str {
    let s = draft.trim_start();
    let (first, rest) = s.split_once(' ').unwrap_or((s, ""));
    if clock(first).is_some() { rest.trim_start() } else { draft }
}

/// "15:30 call mum" → 15:30 on `day`; without a time: 09:00, or an hour from now when the day is today.
pub fn parse(input: &str, day: (i32, i32, i32), now: (i32, i32, i32, i32, i32)) -> Option<Rem> {
    let s: String = input.chars().map(|c| if c == '|' || c.is_control() { ' ' } else { c }).collect();
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (first, rest) = s.split_once(' ').unwrap_or((s, ""));
    let timed = clock(first);
    let ((h, m), text) = match timed {
        Some(hm) => (hm, if rest.trim().is_empty() { "Reminder" } else { rest.trim() }),
        None => {
            let later = (now.3 * 60 + now.4 + 60).min(23 * 60 + 59);
            (if day == (now.0, now.1, now.2) { (later / 60, later % 60) } else { (9, 0) }, s)
        }
    };
    Some(Rem { at: (day.0, day.1, day.2, h, m), text: text.to_string(), every: Every::Once })
}

pub fn now() -> (i32, i32, i32, i32, i32) {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    (t.wYear as i32, t.wMonth as i32, t.wDay as i32, t.wHour as i32, t.wMinute as i32)
}

pub fn add(r: Rem) {
    let mut v = LIST.lock().unwrap();
    v.push(r);
    v.sort_by_key(|r| r.at);
    save(&v);
}

pub fn remove(r: &Rem) {
    let mut v = LIST.lock().unwrap();
    if let Some(i) = v.iter().position(|x| x == r) {
        v.remove(i);
        save(&v);
    }
}

fn day_mask(rows: &[Rem], (year, month): (i32, i32)) -> u32 {
    (1..=month_days(year, month)).filter(|&d| rows.iter().any(|r| occurs(r, (year, month, d)))).fold(0, |bits, d| bits | (1 << d))
}

pub fn marked_days(month: (i32, i32)) -> u32 {
    day_mask(&LIST.lock().unwrap(), month)
}
/// The reminders of one day, in time order.
pub fn on_day(d: (i32, i32, i32)) -> Vec<Rem> {
    LIST.lock().unwrap().iter().filter(|r| occurs(r, d)).cloned().collect()
}

/// Called every second: the ones that fell due are shown (one box for all) and dropped, or set for their next time.
pub fn check() {
    let n = now();
    let due: Vec<Rem> = {
        let mut v = LIST.lock().unwrap();
        if !v.iter().any(|r| r.at <= n) {
            return;
        }
        let due = take_due(&mut v, n);
        save(&v);
        due
    };
    for r in &due {
        crate::island::remind(&r.text); // the island shows it too, without taking the keyboard
    }
    crate::shared::spawn(move || {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW};
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let body: String = due.iter().map(|r| format!("{:02}:{:02}  {}", r.at.3, r.at.4, r.text)).collect::<Vec<_>>().join("\n");
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(&body).as_ptr(), wide("Reminder").as_ptr(), MB_TOPMOST | MB_SETFOREGROUND | MB_ICONINFORMATION) };
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: (i32, i32, i32, i32, i32) = (2026, 12, 9, 14, 30);

    #[test]
    fn timed_untimed_and_junk() {
        assert_eq!(parse("15:30 call mum", (2026, 12, 10), NOW).unwrap().at, (2026, 12, 10, 15, 30));
        assert_eq!(parse("buy milk", (2026, 12, 10), NOW).unwrap().at, (2026, 12, 10, 9, 0)); // other day: 09:00
        assert_eq!(parse("buy milk", (2026, 12, 9), NOW).unwrap().at, (2026, 12, 9, 15, 30)); // today: in an hour
        assert_eq!(parse("25:00 x", (2026, 12, 10), NOW).unwrap().text, "25:00 x"); // not a time: all text
        assert!(parse("   ", (2026, 12, 10), NOW).is_none());
        assert_eq!(parse("9:05 a|b", (2026, 12, 10), NOW).unwrap().text, "a b");
    }

    #[test]
    fn file_line_round_trip() {
        let r = Rem { at: (2026, 1, 2, 3, 4), text: "x y".into(), every: Every::Once };
        assert_eq!(line("2026-01-02 03:04|x y"), Some(r.clone()));
        assert_eq!(to_line(&r), "2026-01-02 03:04|x y\n"); // a single one is written as before
        for (every, l) in [(Every::Day, "2026-01-02 03:04:daily|x y"), (Every::Week, "2026-01-02 03:04:weekly|x y"), (Every::Month(31), "2026-01-02 03:04:monthly31|x y")] {
            let r = Rem { every, ..r.clone() };
            assert_eq!(to_line(&r), format!("{l}\n"));
            assert_eq!(line(l), Some(r));
        }
        for l in ["2026-01-02 03:04:yearly|x y", "2026-01-02 03:04:monthly0|x y"] {
            assert_eq!(line(l), Some(r.clone())); // not known: once
        }
        assert_eq!(line("2026-13-02 03:04:monthly2|x y").unwrap().every, Every::Once); // no such date
    }

    fn rem(at: When, every: Every) -> Rem {
        Rem { at, text: String::new(), every }
    }

    #[test]
    fn repeats_skip_what_was_missed() {
        assert_eq!(next_after(&rem((2026, 12, 9, 14, 30), Every::Day), NOW), (2026, 12, 10, 14, 30)); // just due
        assert_eq!(next_after(&rem((2026, 12, 1, 9, 0), Every::Day), NOW), (2026, 12, 10, 9, 0)); // eight days off
        assert_eq!(next_after(&rem((2026, 12, 1, 18, 0), Every::Day), NOW), (2026, 12, 9, 18, 0)); // still to come today
        assert_eq!(next_after(&rem((2026, 12, 31, 9, 0), Every::Day), (2026, 12, 31, 9, 0)), (2027, 1, 1, 9, 0));
        assert_eq!(next_after(&rem((2026, 12, 2, 14, 30), Every::Week), NOW), (2026, 12, 16, 14, 30)); // Wednesday stays Wednesday
        assert_eq!(next_after(&rem((2026, 12, 28, 9, 0), Every::Week), (2026, 12, 28, 9, 0)), (2027, 1, 4, 9, 0));
        assert_eq!(next_after(&rem((2026, 12, 9, 9, 0), Every::Once), NOW), (2026, 12, 9, 9, 0));
    }

    #[test]
    fn the_31st_is_the_last_day_of_a_shorter_month_and_comes_back() {
        let mut r = rem((2028, 1, 31, 9, 0), Every::Month(31));
        for day in [(2028, 2, 29), (2028, 3, 31), (2028, 4, 30), (2028, 5, 31)] {
            r.at = next_after(&r, r.at);
            assert_eq!((r.at.0, r.at.1, r.at.2), day);
        }
        assert_eq!(next_after(&rem((2026, 12, 31, 9, 0), Every::Month(31)), (2027, 2, 3, 0, 0)), (2027, 2, 28, 9, 0));
    }

    #[test]
    fn a_time_in_the_hour_the_clock_repeats_is_due_once() {
        let mut rows = vec![rem((2026, 10, 25, 2, 30), Every::Day), rem((2026, 10, 25, 2, 45), Every::Once)];
        assert_eq!(take_due(&mut rows, (2026, 10, 25, 2, 30)).len(), 1);
        assert!(take_due(&mut rows, (2026, 10, 25, 2, 0)).is_empty()); // 02:59 -> 02:00
        assert_eq!(take_due(&mut rows, (2026, 10, 25, 2, 45)), [rem((2026, 10, 25, 2, 45), Every::Once)]);
        assert_eq!(rows, [rem((2026, 10, 26, 2, 30), Every::Day)]);
    }

    #[test]
    fn a_new_repeating_one_starts_at_its_next_time() {
        let r = parse("9:00 water", (2026, 12, 9), NOW).unwrap(); // gone for today
        assert_eq!(repeating(r.clone(), Every::Once, NOW).at, r.at); // a single one is left for the caller to refuse
        assert_eq!(repeating(r.clone(), Every::Day, NOW).at, (2026, 12, 10, 9, 0));
        assert_eq!(repeating(r.clone(), Every::Week, NOW).at, (2026, 12, 16, 9, 0));
        let r = repeating(r, Every::Month(0), NOW);
        assert_eq!((r.at, r.every), ((2027, 1, 9, 9, 0), Every::Month(9)));
    }

    #[test]
    fn the_calendar_marks_repeats_from_their_next_time_on() {
        assert_eq!(day_mask(&[rem((2026, 2, 26, 9, 0), Every::Day)], (2026, 2)), 1 << 26 | 1 << 27 | 1 << 28);
        assert_eq!(day_mask(&[rem((2026, 12, 9, 9, 0), Every::Week)], (2026, 12)), 1 << 9 | 1 << 16 | 1 << 23 | 1 << 30);
        assert_eq!(day_mask(&[rem((2026, 12, 31, 9, 0), Every::Month(31))], (2027, 2)), 1 << 28);
        assert_eq!(day_mask(&[rem((2026, 12, 31, 9, 0), Every::Month(31))], (2026, 11)), 0);
    }
}

#[test]
fn month_marks_ignore_other_months_and_combine_duplicates() {
    let at = |y, m, d| Rem { at: (y, m, d, 8, 30), text: String::new(), every: Every::Once };
    let rows = [at(2026, 1, 1), at(2026, 1, 31), at(2026, 1, 1), at(2026, 2, 9), at(2025, 1, 2)];
    assert_eq!(day_mask(&rows, (2026, 1)), 2 | (1 << 31));
    assert_eq!(day_mask(&rows, (2026, 3)), 0);
}
