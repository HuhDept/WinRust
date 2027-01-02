//! Calendars by link (#415): the events of Google Calendar, Outlook, iCloud and others in the calendar flyout, from the
//! iCal address that each of them gives out. Read only. The link of a private calendar is a secret that opens it to anybody,
//! so Windows encrypts the list of links for this user, and no link is shown again.
use crate::*;
use std::sync::{Mutex, atomic::AtomicBool};
use std::time::{Duration, Instant};
use winrust_common::dev_updates::{get_https, parse_https_url};

mod parse;
mod rule;

type Date = (i32, i32, i32);
const AGAIN: Duration = Duration::from_secs(15 * 60);
const MAX_BYTES: u64 = 32 * 1024 * 1024;

pub(crate) fn day_number((y, m, d): Date) -> i32 { crate::lunar::days_from_civil(y, m as u32, d as u32) }

/// The date of a day counted from 1970-01-01.
fn date_of(day: i32) -> Date {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i32::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Event {
    first: i32,
    last: i32,
    /// When it starts, in minutes of its first day; None for one of whole days.
    minute: Option<i32>,
    pub(crate) title: String,
}

impl Event {
    /// Its time on `day`: None when it goes on all day, as on the later days of a long one.
    fn at(&self, day: i32) -> Option<i32> { self.minute.filter(|_| day == self.first) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum State { Loading, Ready, Failed }

struct Calendar { url: String, name: String, state: State, events: Vec<Event> }

#[derive(Default)]
struct Store { calendars: Option<Vec<Calendar>>, read: Option<Instant> }

static STORE: Mutex<Store> = Mutex::new(Store { calendars: None, read: None });

fn file() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"WinRust\calendars.bin"))
}

/// The links as the file has them before it is encrypted: one line each, with the name behind a tab.
fn write_links(v: &[Calendar]) -> String { v.iter().map(|c| format!("{}\t{}\n", c.url, c.name)).collect() }

fn read_links(text: &str) -> Vec<Calendar> {
    text.lines().filter_map(|l| l.split_once('\t')).map(|(url, name)| Calendar { url: url.into(), name: name.into(), state: State::Loading, events: vec![] }).collect()
}

fn save(v: &[Calendar]) -> bool {
    let Some(f) = file() else { return false };
    if v.is_empty() {
        return winrust_common::user_fs::remove_file(&f).is_ok() || !f.exists();
    }
    crate::hist::crypt(write_links(v).as_bytes(), true).is_some_and(|b| winrust_common::user_fs::write_atomic(&f, &b).is_ok())
}

/// The list, with the links from the file the first time.
fn with<R>(f: impl FnOnce(&mut Vec<Calendar>) -> R) -> R {
    let mut store = STORE.lock().unwrap();
    f(store.calendars.get_or_insert_with(|| {
        let text = file().and_then(|f| std::fs::read(f).ok()).and_then(|b| crate::hist::crypt(&b, false)).unwrap_or_default();
        read_links(&String::from_utf8_lossy(&text))
    }))
}

/// A pasted link as it is asked for: `webcal://` is the same file by https. None for what cannot be a calendar: another
/// scheme, or the page of Google Calendar itself, which needs a sign-in.
fn link(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let url = match typed.split_once("://")? {
        (s, rest) if s.eq_ignore_ascii_case("webcal") || s.eq_ignore_ascii_case("webcals") || s.eq_ignore_ascii_case("https") => format!("https://{rest}"),
        _ => return None,
    };
    let parsed = parse_https_url(&url).ok()?;
    let page = parsed.host == "calendar.google.com" && !parsed.path_and_query.starts_with("/calendar/ical/");
    (!page && !url.contains(char::is_whitespace)).then_some(url)
}

/// Adds the calendar of a pasted link and reads it. Err: what to say under the field.
pub(crate) fn add(typed: &str) -> Result<(), String> {
    let Some(url) = link(typed) else { return Err(tr!("topbar.not_a_calendar_link").to_string()) };
    let host = parse_https_url(&url).map(|u| u.host).unwrap_or_default();
    let saved = with(|v| {
        if v.iter().any(|c| c.url == url) { return true; }
        v.push(Calendar { url: url.clone(), name: host, state: State::Loading, events: vec![] });
        let saved = save(v);
        if !saved { v.pop(); }
        saved
    });
    if !saved { return Err(tr!("topbar.calendar_could_not_be_read").to_string()); }
    crate::shared::spawn(move || { read(&url); tell(); });
    Ok(())
}

pub(crate) fn remove(index: usize) {
    with(|v| if index < v.len() { v.remove(index); save(v); });
}

/// The calendars for the settings: name and state.
pub(crate) fn list() -> Vec<(String, State)> { with(|v| v.iter().map(|c| (c.name.clone(), c.state)).collect()) }

/// Reads the calendars again on a worker when the last time is a while ago; the flyout paints the last answer until then.
pub(crate) fn refresh() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if STORE.lock().unwrap().read.is_some_and(|t| t.elapsed() < AGAIN) { return; }
    crate::shared::spawn_one(&BUSY, || {
        let urls = with(|v| v.iter().map(|c| c.url.clone()).collect::<Vec<_>>());
        for url in &urls { read(url); }
        // a calendar that failed gets another try the next time the flyout opens
        let whole = with(|v| v.iter().all(|c| c.state == State::Ready));
        STORE.lock().unwrap().read = whole.then(Instant::now);
        if !urls.is_empty() { tell(); }
    });
}

/// The bar's thread draws an open settings window again.
fn tell() { unsafe { PostMessageW(BAR.load(Relaxed) as HWND, SNIP, 16, 0) }; }

/// Loads one calendar. When that fails, its events of the last time stay.
fn read(url: &str) {
    let today = day_number({ let n = crate::rem::now(); (n.0, n.1, n.2) });
    let got = get_https(url, MAX_BYTES).ok().and_then(|b| parse::calendar(&String::from_utf8_lossy(&b), today - 400, today + 800, &local));
    with(|v| {
        let Some(c) = v.iter_mut().find(|c| c.url == url) else { return }; // removed in the meantime
        let Some((name, events)) = got else { c.state = State::Failed; return };
        (c.state, c.events) = (State::Ready, events);
        if !name.is_empty() && name != c.name {
            c.name = name;
            save(v);
        }
    });
}

/// A minute in UTC on the PC's clock, by the daylight saving of that day.
fn local(utc: i64) -> i64 {
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTimeEx;
    let (day, minute) = (utc.div_euclid(1440) as i32, utc.rem_euclid(1440) as u16);
    let (y, m, d) = date_of(day);
    let t = SYSTEMTIME { wYear: y.clamp(1601, 30_000) as u16, wMonth: m as u16, wDayOfWeek: 0, wDay: d as u16, wHour: minute / 60, wMinute: minute % 60, wSecond: 0, wMilliseconds: 0 };
    let mut out = t;
    if unsafe { SystemTimeToTzSpecificLocalTimeEx(null(), &t, &mut out) } == 0 { return utc; }
    day_number((out.wYear as i32, out.wMonth as i32, out.wDay as i32)) as i64 * 1440 + out.wHour as i64 * 60 + out.wMinute as i64
}

/// The days of month (y, m) with an event, as bits like `rem::marked_days`.
pub(crate) fn marked_days((y, m): (i32, i32)) -> u32 {
    let first = day_number((y, m, 1));
    with(|v| v.iter().flat_map(|c| &c.events).fold(0, |mask, e| mask | month_bits(e, first)))
}

/// Bit n for day n of the month that starts at `first`; a bit past its end is never looked at.
fn month_bits(e: &Event, first: i32) -> u32 {
    (e.first.max(first)..=e.last.min(first + 30)).fold(0, |mask, d| mask | 1 << (d - first + 1))
}

/// The events of one day with their times: those of the whole day first, then by time.
pub(crate) fn on_day(date: Date) -> Vec<(Option<i32>, String)> {
    let day = day_number(date);
    let mut v: Vec<_> = with(|v| v.iter().flat_map(|c| &c.events).filter(|e| (e.first..=e.last).contains(&day)).map(|e| (e.at(day), e.title.clone())).collect());
    v.sort();
    v.dedup(); // the same meeting in two calendars
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_numbers_go_both_ways() {
        for day in (-200_000..200_000).step_by(37) { assert_eq!(day_number(date_of(day)), day); }
        assert_eq!((date_of(0), date_of(20_454)), ((1970, 1, 1), (2026, 1, 1)));
    }

    #[test]
    fn only_a_calendars_own_link_is_taken() {
        let google = "https://calendar.google.com/calendar/ical/me%40example.com/private-0123/basic.ics";
        assert_eq!(link(&format!("  {google} ")).as_deref(), Some(google));
        assert_eq!(link("webcal://p01.icloud.com/published/2/x").as_deref(), Some("https://p01.icloud.com/published/2/x"));
        for bad in ["", "calendar", "http://example.com/a.ics", "file:///C:/a.ics", "https://", "https://a@b/c.ics", "https://calendar.google.com/calendar/u/0/r", "https://example.com/a b.ics"] {
            assert_eq!(link(bad), None, "{bad}");
        }
    }

    #[test]
    fn links_come_back_from_their_file() {
        let v = read_links("https://a/x.ics\tWork\nbroken\nhttps://b/y.ics\t\n");
        assert_eq!(v.iter().map(|c| (c.url.as_str(), c.name.as_str())).collect::<Vec<_>>(), [("https://a/x.ics", "Work"), ("https://b/y.ics", "")]);
        assert_eq!(write_links(&v), "https://a/x.ics\tWork\nhttps://b/y.ics\t\n");
    }

    #[test]
    fn a_long_event_is_on_each_of_its_days() {
        let first = day_number((2026, 2, 1));
        let trip = Event { first: first - 2, last: first + 1, minute: Some(600), title: "Trip".into() };
        assert_eq!(month_bits(&trip, first), 0b110, "the 1st and the 2nd");
        assert_eq!((trip.at(first - 2), trip.at(first)), (Some(600), None));
        assert_eq!(month_bits(&trip, first + 28), 0);
    }
}
