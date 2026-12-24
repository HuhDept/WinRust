//! Reminders of the calendar flyout: added for a day with "HH:MM text", kept in `%APPDATA%\topbar-reminders.txt`
//! (one `yyyy-mm-dd hh:mm|text` per line), shown in a message box when they fall due. One that repeats says so after the time:
//! `hh:mm:daily`, `hh:mm:weekly`, `hh:mm:monthly31`; a bar that does not know this yet reads it as a single one.
//! One that fell due hours ago, while the PC was off or asleep, was missed: it stays in the calendar until it is deleted,
//! or moves on to its next time if it repeats.

use std::sync::{LazyLock, Mutex};

type Day = (i32, i32, i32); // y, m, d
type When = (i32, i32, i32, i32, i32); // y, m, d, hh, mm

/// How many minutes late a reminder is still shown as one that is due now.
const GRACE: i32 = 4 * 60;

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
    let (due, mut keep): (Vec<_>, Vec<_>) = rows.drain(..).partition(|r| is_due(r.at, n));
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

/// Is a reminder for `at` too late at `n` to be shown as due?
pub fn missed(at: When, n: When) -> bool {
    let minutes = |w: When| crate::lunar::days_from_civil(w.0, w.1 as u32, w.2 as u32) * 1440 + w.3 * 60 + w.4;
    at <= n && minutes(n) - minutes(at) > GRACE
}

/// Due at `n` and not too late for it.
fn is_due(at: When, n: When) -> bool {
    at <= n && !missed(at, n)
}

/// The missed ones nobody was told about: they fell due after `told`, the last look before `n`.
fn missed_since(rows: &[Rem], told: When, n: When) -> Vec<String> {
    rows.iter().filter(|r| r.at > told && missed(r.at, n)).map(|r| format!("{:04}-{:02}-{:02} {:02}:{:02}  {}", r.at.0, r.at.1, r.at.2, r.at.3, r.at.4, r.text)).collect()
}

/// Says by the clock, for a few seconds and without taking the keyboard, which reminders were missed: after the start of the
/// bar and after a long sleep. Returns the time up to which they were told.
fn tell_missed(n: When) -> When {
    use std::sync::atomic::Ordering::Relaxed;
    thread_local! { static TOLD: std::cell::Cell<When> = const { std::cell::Cell::new((0, 0, 0, 0, 0)) }; }
    let mut lines = missed_since(&LIST.lock().unwrap(), TOLD.get(), n);
    if !lines.is_empty() {
        // not while nobody would see it: the bar is starting, a panel is open, the screen is locked or a program fills it
        let mut quns = 0;
        let away = unsafe { windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut quns) } >= 0 && matches!(quns, 1..=4); // QUNS_NOT_PRESENT..=QUNS_PRESENTATION_MODE
        if away || crate::BAR.load(Relaxed) == 0 || crate::FULLSCREEN.load(Relaxed) || crate::fly::any_open() {
            return TOLD.get(); // asked again the next second
        }
    }
    TOLD.set(n);
    if lines.is_empty() {
        return n;
    }
    let more = lines.len().saturating_sub(5);
    if more > 0 {
        lines.drain(..more); // the latest ones
        lines.push(format!("+{more}"));
    }
    let title = t!("Пропущенные напоминания", "Missed reminders", ja: "見逃したリマインダー", pt: "Lembretes perdidos", zh: "错过的提醒", es: "Recordatorios perdidos", de: "Verpasste Erinnerungen", fr: "Rappels manqués", tr: "Kaçırılan anımsatıcılar", tw: "錯過的提醒", ko: "놓친 알림", uk: "Пропущені нагадування");
    crate::notif::FRESH.lock().unwrap().push(crate::notif::Note { id: 0, aumid: String::new(), app: title.into(), text: lines.join("\n") });
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(crate::BAR.load(Relaxed) as _, crate::TOAST, 0, 0) };
    n
}

/// Moves the missed ones that repeat on: to the time that is due now, or to the next one if they were told about (`told`).
fn move_on(rows: &mut [Rem], told: When, n: When) -> bool {
    let mut moved = false;
    for r in rows.iter_mut().filter(|r| r.every != Every::Once && missed(r.at, n)) {
        let mut at = r.at;
        while missed(at, n) {
            at = next_after(r, at);
        }
        if r.at <= told || is_due(at, n) {
            (r.at, moved) = (at, true);
        }
    }
    moved
}

/// Called every second: the ones that fell due are shown (one box for all) and dropped, or set for their next time; the
/// missed ones stay.
pub fn check() {
    let n = now();
    let told = tell_missed(n);
    let due: Vec<Rem> = {
        let mut v = LIST.lock().unwrap();
        if !move_on(&mut v, told, n) && !v.iter().any(|r| is_due(r.at, n)) {
            return;
        }
        let due = take_due(&mut v, n);
        save(&v);
        due
    };
    if due.is_empty() {
        return;
    }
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
    fn a_missed_repeating_one_moves_on_once_told_or_when_it_is_due_again() {
        let old = (2026, 12, 2, 14, 30);
        let mut rows = [rem((2026, 12, 1, 9, 0), Every::Day), rem(old, Every::Week), rem(old, Every::Once)];
        assert!(move_on(&mut rows, (0, 0, 0, 0, 0), NOW));
        assert_eq!(rows.each_ref().map(|r| r.at), [(2026, 12, 1, 9, 0), NOW, old]); // the weekly one is due this very minute
        assert!(move_on(&mut rows, NOW, NOW));
        assert_eq!(rows.each_ref().map(|r| r.at), [(2026, 12, 10, 9, 0), NOW, old]); // today's 9:00 is missed too
        assert!(!move_on(&mut rows, NOW, NOW));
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

    #[test]
    fn hours_late_is_missed_and_a_little_late_is_due() {
        assert!(is_due((2026, 12, 9, 14, 30), NOW)); // this very minute
        assert!(is_due((2026, 12, 9, 10, 30), NOW)); // the last minute of the grace period
        assert!(missed((2026, 12, 9, 10, 29), NOW) && !is_due((2026, 12, 9, 10, 29), NOW));
        assert!(!missed((2026, 12, 9, 14, 31), NOW) && !is_due((2026, 12, 9, 14, 31), NOW)); // still to come
        assert!(is_due((2025, 12, 31, 23, 0), (2026, 1, 1, 1, 0))); // over the new year
        assert!(missed((2024, 2, 28, 23, 0), (2024, 3, 1, 1, 0))); // February 29 lies between
        assert!(is_due((2026, 2, 28, 23, 0), (2026, 3, 1, 1, 0)));
    }

    #[test]
    fn missed_reminders_are_told_once() {
        let at = |d, h, text: &str| Rem { at: (2026, 12, d, h, 0), text: text.into(), every: Every::Once };
        let rows = [at(7, 9, "a"), at(8, 9, "b"), at(9, 14, "due"), at(10, 9, "later")];
        assert_eq!(missed_since(&rows, (0, 0, 0, 0, 0), NOW), ["2026-12-07 09:00  a", "2026-12-08 09:00  b"]); // at the start
        assert_eq!(missed_since(&rows, (2026, 12, 7, 20, 0), NOW), ["2026-12-08 09:00  b"]); // asleep since the 7th
        assert!(missed_since(&rows, NOW, NOW).is_empty());
    }
}

#[test]
fn month_marks_ignore_other_months_and_combine_duplicates() {
    let at = |y, m, d| Rem { at: (y, m, d, 8, 30), text: String::new(), every: Every::Once };
    let rows = [at(2026, 1, 1), at(2026, 1, 31), at(2026, 1, 1), at(2026, 2, 9), at(2025, 1, 2)];
    assert_eq!(day_mask(&rows, (2026, 1)), 2 | (1 << 31));
    assert_eq!(day_mask(&rows, (2026, 3)), 0);
}
