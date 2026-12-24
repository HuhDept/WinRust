//! Reminders of the calendar flyout: added for a day with "HH:MM text", kept in `%APPDATA%\topbar-reminders.txt`
//! (one `yyyy-mm-dd hh:mm|text` per line). One that fell due is asked about: done, or remind again later.

use std::sync::{LazyLock, Mutex};

type When = (i32, i32, i32, i32, i32); // y, m, d, hh, mm

/// When a due reminder comes back.
#[derive(Clone, Copy)]
enum Snooze {
    Minutes(i32),
    Tomorrow, // at its own time of day
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rem {
    pub at: When,
    pub text: String,
}

static LIST: LazyLock<Mutex<Vec<Rem>>> = LazyLock::new(|| Mutex::new(load()));
static ASKED: Mutex<Vec<Rem>> = Mutex::new(Vec::new()); // the due ones a dialog is open for; they stay in LIST until it is answered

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
    let mut t = time.split(':').map(|x| x.parse::<i32>());
    let at = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?, t.next()?.ok()?, t.next()?.ok()?);
    Some(Rem { at, text: text.to_string() })
}

fn save(v: &[Rem]) {
    let s: String = v.iter().map(|r| format!("{:04}-{:02}-{:02} {:02}:{:02}|{}\n", r.at.0, r.at.1, r.at.2, r.at.3, r.at.4, r.text)).collect();
    let _ = std::fs::write(file(), s);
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
    Some(Rem { at: (day.0, day.1, day.2, h, m), text: text.to_string() })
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
    rows.iter().map(|r| r.at).filter(|&(y, m, d, ..)| {
        y == year && m == month && (1..=31).contains(&d)
    }).fold(0, |bits, (_, _, d, ..)| bits | (1 << d))
}

pub fn marked_days(month: (i32, i32)) -> u32 {
    day_mask(&LIST.lock().unwrap(), month)
}
/// The reminders of one day, in time order.
pub fn on_day(d: (i32, i32, i32)) -> Vec<Rem> {
    LIST.lock().unwrap().iter().filter(|r| (r.at.0, r.at.1, r.at.2) == d).cloned().collect()
}

fn next_day((y, m, d): (i32, i32, i32)) -> (i32, i32, i32) {
    let days = |y: i32, m: i32| crate::lunar::days_from_civil(y, m as u32, 1);
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    if d < days(ny, nm) - days(y, m) { (y, m, d + 1) } else { (ny, nm, 1) }
}

/// When a reminder of `at` comes back if it is put off at `n`. By the clock on the wall: in the hour that daylight saving
/// skips it comes when the clock jumps, in the one it repeats up to an hour late, never at once.
fn snoozed(at: When, by: Snooze, n: When) -> When {
    let (minutes, day) = match by {
        Snooze::Minutes(m) => (n.3 * 60 + n.4 + m, (n.0, n.1, n.2)),
        Snooze::Tomorrow => (at.3 * 60 + at.4 + 24 * 60, (n.0, n.1, n.2)),
    };
    let (y, m, d) = if minutes >= 24 * 60 { next_day(day) } else { day };
    (y, m, d, minutes / 60 % 24, minutes % 60)
}

/// The answer for the `due` ones: put off, or done (None) and dropped. One deleted in the calendar meanwhile stays deleted.
fn settle(rows: &mut Vec<Rem>, due: &[Rem], by: Option<Snooze>, n: When) {
    for r in due {
        if let Some(i) = rows.iter().position(|x| x == r) {
            let r = rows.remove(i);
            rows.extend(by.map(|by| Rem { at: snoozed(r.at, by, n), text: r.text }));
        }
    }
    rows.sort_by_key(|r| r.at);
}

/// Shows the due ones in one dialog and waits. Only its Done button ends them: Enter or Space from somebody who was typing,
/// and Esc, put them off for five minutes.
fn ask(due: &[Rem]) -> Option<Snooze> {
    use crate::{Button, on_accent, pal};
    const SHOWN: usize = 5;
    let mut lines: Vec<String> = due.iter().take(SHOWN).map(|r| format!("{:02}:{:02}  {}", r.at.3, r.at.4, r.text)).collect();
    if due.len() > SHOWN {
        lines.push(format!("+{}", due.len() - SHOWN));
    }
    let buttons = [
        Button { id: 101, label: t!("Через 5 мин", "In 5 min", ja: "5分後", pt: "Em 5 min", zh: "5 分钟后", es: "En 5 min", de: "In 5 Min.", fr: "Dans 5 min", tr: "5 dk sonra", tw: "5 分鐘後", ko: "5분 후", uk: "Через 5 хв"), color: None },
        Button { id: 102, label: t!("Через 1 час", "In 1 hour", ja: "1時間後", pt: "Em 1 hora", zh: "1 小时后", es: "En 1 hora", de: "In 1 Std.", fr: "Dans 1 h", tr: "1 saat sonra", tw: "1 小時後", ko: "1시간 후", uk: "Через 1 годину"), color: None },
        Button { id: 103, label: t!("Завтра", "Tomorrow", ja: "明日", pt: "Amanhã", zh: "明天", es: "Mañana", de: "Morgen", fr: "Demain", tr: "Yarın", tw: "明天", ko: "내일", uk: "Завтра"), color: None },
        Button { id: 104, label: t!("Готово", "Done", ja: "完了", pt: "Concluído", zh: "完成", es: "Listo", de: "Erledigt", fr: "Terminé", tr: "Tamam", tw: "完成", ko: "완료", uk: "Готово"), color: Some((pal().accent, on_accent())) },
    ];
    let title = t!("Напоминание", "Reminder", ja: "リマインダー", pt: "Lembrete", zh: "提醒", es: "Recordatorio", de: "Erinnerung", fr: "Rappel", tr: "Anımsatıcı", tw: "提醒", ko: "알림", uk: "Нагадування");
    match unsafe { crate::ask_choice(std::ptr::null_mut(), ("\u{EA8F}", pal().accent), title, &lines.join("\n"), &buttons) } {
        104 => None,
        103 => Some(Snooze::Tomorrow),
        102 => Some(Snooze::Minutes(60)),
        _ => Some(Snooze::Minutes(5)),
    }
}

/// Called every second: the ones that fell due are asked about, one dialog for all. A full-screen program is not
/// interrupted: they wait until it is left, only the island may show them.
pub fn check() {
    thread_local! { static TOLD: std::cell::Cell<When> = const { std::cell::Cell::new((0, 0, 0, 0, 0)) }; }
    let n = now();
    let due: Vec<Rem> = {
        let asked = ASKED.lock().unwrap();
        LIST.lock().unwrap().iter().filter(|r| r.at <= n && !asked.contains(r)).cloned().collect()
    };
    if due.is_empty() {
        return;
    }
    let told = TOLD.replace(n);
    for r in due.iter().filter(|r| r.at > told) {
        crate::island::remind(&r.text); // the island shows it too, without taking the keyboard
    }
    if unsafe { crate::tip_suppressed() } {
        return;
    }
    ASKED.lock().unwrap().extend(due.iter().cloned());
    let asked = due.clone();
    let started = crate::shared::spawn(move || {
        let by = ask(&due);
        {
            let mut v = LIST.lock().unwrap();
            settle(&mut v, &due, by, now());
            save(&v);
        }
        ASKED.lock().unwrap().retain(|r| !due.contains(r));
    });
    if !started {
        ASKED.lock().unwrap().retain(|r| !asked.contains(r)); // no memory for a thread: tried again the next second
    }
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
        let r = Rem { at: (2026, 1, 2, 3, 4), text: "x y".into() };
        assert_eq!(line("2026-01-02 03:04|x y"), Some(r));
    }

    #[test]
    fn snoozing_crosses_midnight_months_and_years() {
        let at = (2026, 12, 9, 14, 0);
        assert_eq!(snoozed(at, Snooze::Minutes(5), NOW), (2026, 12, 9, 14, 35)); // from the answer, not from the reminder
        assert_eq!(snoozed(at, Snooze::Minutes(60), (2026, 12, 31, 23, 30)), (2027, 1, 1, 0, 30));
        assert_eq!(snoozed(at, Snooze::Minutes(5), (2026, 4, 30, 23, 55)), (2026, 5, 1, 0, 0));
        assert_eq!(snoozed(at, Snooze::Tomorrow, NOW), (2026, 12, 10, 14, 0)); // its own time of day
        assert_eq!(snoozed(at, Snooze::Tomorrow, (2028, 2, 28, 18, 0)), (2028, 2, 29, 14, 0));
        assert_eq!(snoozed(at, Snooze::Tomorrow, (2026, 2, 28, 18, 0)), (2026, 3, 1, 14, 0));
    }

    #[test]
    fn an_answer_moves_or_drops_only_the_due_ones() {
        let at = |d, text: &str| Rem { at: (2026, 12, d, 14, 0), text: text.into() };
        let all = [at(9, "a"), at(9, "b"), at(10, "c")];
        let mut rows = all.to_vec();
        settle(&mut rows, &all[..2], None, NOW);
        assert_eq!(rows, [at(10, "c")]);
        let mut rows = all[1..].to_vec(); // "a" was deleted in the calendar while the dialog was open
        settle(&mut rows, &all[..2], Some(Snooze::Minutes(5)), NOW);
        assert_eq!(rows, [Rem { at: (2026, 12, 9, 14, 35), text: "b".into() }, at(10, "c")]);
    }
}

#[test]
fn month_marks_ignore_other_months_and_combine_duplicates() {
    let at = |y, m, d| Rem { at: (y, m, d, 8, 30), text: String::new() };
    let rows = [at(2026, 1, 1), at(2026, 1, 31), at(2026, 1, 1), at(2026, 2, 9), at(2025, 1, 2)];
    assert_eq!(day_mask(&rows, (2026, 1)), 2 | (1 << 31));
    assert_eq!(day_mask(&rows, (2026, 3)), 0);
}
