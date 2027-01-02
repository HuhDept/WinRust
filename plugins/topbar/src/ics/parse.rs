//! An iCalendar file (RFC 5545) as the events of a span of days, in the PC's own time.
use super::{Event, day_number, rule::Rule};
use std::collections::HashMap;

/// Minutes since 1970-01-01 00:00, in UTC or on some wall clock.
type Minute = i64;
const DAY: Minute = 24 * 60;

struct Prop<'a> { params: &'a str, value: &'a str }

impl Prop<'_> {
    fn param(&self, name: &str) -> Option<&str> {
        self.params.split(';').find_map(|p| p.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(name))).map(|(_, v)| v.trim_matches('"'))
    }
}

#[derive(Default)]
struct Block<'a> { name: &'a str, props: Vec<(&'a str, Prop<'a>)>, inner: Vec<Block<'a>> }

impl<'a> Block<'a> {
    fn all(&self, name: &'static str) -> impl Iterator<Item = &Prop<'a>> { self.props.iter().filter(move |p| p.0.eq_ignore_ascii_case(name)).map(|p| &p.1) }
    fn get(&self, name: &'static str) -> Option<&Prop<'a>> { self.all(name).next() }
}

/// A long line goes on in the next one, which then starts with a space or a tab.
fn unfold(text: &str) -> String {
    text.trim_start_matches('\u{FEFF}').replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "")
}

/// `NAME;PARAM="a:b":value`: a colon in quotes does not end the parameters.
fn property(line: &str) -> Option<(&str, Prop<'_>)> {
    let mut quoted = false;
    let colon = line.bytes().position(|b| { quoted ^= b == b'"'; b == b':' && !quoted })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    Some((name, Prop { params, value }))
}

fn blocks(text: &str) -> Block<'_> {
    let mut stack = vec![Block::default()];
    for (name, prop) in text.lines().filter_map(property) {
        if name.eq_ignore_ascii_case("BEGIN") {
            if stack.len() > 16 { break; }
            stack.push(Block { name: prop.value.trim(), ..Block::default() });
        } else if name.eq_ignore_ascii_case("END") {
            if stack.len() > 1 { let b = stack.pop().unwrap(); stack.last_mut().unwrap().inner.push(b); }
        } else {
            stack.last_mut().unwrap().props.push((name, prop));
        }
    }
    stack.swap_remove(0) // a block without its end is cut off: left out
}

#[derive(Clone, Debug, PartialEq)]
enum Clock { Day, Utc, Wall, Zone(String) }

/// `20260131`, `20260131T153000` or `20260131T153000Z`.
fn digits(v: &str) -> Option<(Minute, Option<bool>)> {
    let v = v.trim();
    let n = |r: std::ops::Range<usize>| v.get(r)?.parse::<u32>().ok().map(|n| n as i32);
    let date = (n(0..4)?, n(4..6)?, n(6..8)?);
    if !(1..=12).contains(&date.1) || !(1..=31).contains(&date.2) { return None; }
    let day = day_number(date) as Minute * DAY;
    if v.len() == 8 { return Some((day, None)); }
    let (h, m) = (n(9..11)?, n(11..13)?);
    (v.as_bytes()[8] == b'T' && h < 24 && m < 60).then(|| (day + (h * 60 + m) as Minute, Some(v.ends_with('Z'))))
}

fn when(p: &Prop, value: &str) -> Option<(Minute, Clock)> {
    let (t, utc) = digits(value)?;
    Some((t, match (utc, p.param("TZID")) {
        (None, _) => Clock::Day,
        (Some(true), _) => Clock::Utc,
        (Some(false), Some(zone)) => Clock::Zone(zone.to_string()),
        (Some(false), None) => Clock::Wall,
    }))
}

/// `PT1H30M`, `P1D`, `P2W`.
fn duration(v: &str) -> Option<Minute> {
    let (mut total, mut n) = (0, 0);
    for c in v.trim().trim_start_matches('+').strip_prefix('P')?.chars() {
        match c {
            '0'..='9' => n = (n * 10 + c as Minute - '0' as Minute).min(DAY * 3660),
            'T' => {}
            'W' | 'D' | 'H' | 'M' | 'S' => total += std::mem::take(&mut n) * match c { 'W' => 7 * DAY, 'D' => DAY, 'H' => 60, 'M' => 1, _ => 0 },
            _ => return None,
        }
    }
    Some(total)
}

/// `+0530` in minutes.
fn offset(v: &str) -> Option<Minute> {
    let v = v.trim();
    let n = |r: std::ops::Range<usize>| v.get(r)?.parse::<Minute>().ok();
    Some((n(1..3)? * 60 + n(3..5)?) * if v.starts_with('-') { -1 } else { 1 })
}

/// A time zone as the file describes it: from which minute of its wall clock on it is how far from UTC.
struct Zone { before: Minute, from: Vec<(Minute, Minute)> }

impl Zone {
    fn read(b: &Block, last: i32) -> Option<Zone> {
        let (mut from, mut before) = (vec![], None);
        for part in &b.inner {
            let (Some(start), Some(to)) = (part.get("DTSTART").and_then(|p| digits(p.value)), part.get("TZOFFSETTO").and_then(|p| offset(p.value))) else { continue };
            let start = start.0;
            before = before.min(part.get("TZOFFSETFROM").and_then(|p| offset(p.value)).map(|o| (start, o))).or(Some((start, to)));
            let days = match part.get("RRULE").and_then(|p| Rule::parse(p.value)) {
                Some(rule) => {
                    let end = rule.until.as_deref().and_then(digits).map_or(last, |u| last.min((u.0 / DAY) as i32));
                    rule.days((start / DAY) as i32, end)
                }
                None => vec![(start.div_euclid(DAY)) as i32],
            };
            from.extend(days.into_iter().map(|d| (d as Minute * DAY + start.rem_euclid(DAY), to)));
            from.extend(part.all("RDATE").flat_map(|p| p.value.split(',')).filter_map(digits).map(|d| (d.0, to)));
        }
        from.sort_unstable();
        Some(Zone { before: before?.1, from })
    }

    fn utc(&self, wall: Minute) -> Minute {
        wall - self.from[..self.from.partition_point(|f| f.0 <= wall)].last().map_or(self.before, |f| f.1)
    }
}

struct Times<'a> { zones: HashMap<&'a str, Zone>, local: &'a dyn Fn(Minute) -> Minute }

impl Times<'_> {
    /// On the PC's clock. A zone that the file does not describe is taken for the PC's own.
    fn here(&self, t: Minute, clock: &Clock) -> Minute {
        match clock {
            Clock::Day | Clock::Wall => t,
            Clock::Utc => (self.local)(t),
            Clock::Zone(z) => self.zones.get(z.as_str()).map_or(t, |z| (self.local)(z.utc(t))),
        }
    }
}

/// `\,` `\;` `\\` and `\n` of a text, on one line.
fn plain(v: &str) -> String {
    let (mut out, mut escaped) = (String::new(), false);
    for c in v.chars() {
        match (std::mem::take(&mut escaped), c) {
            (false, '\\') => escaped = true,
            (true, 'n' | 'N') => out.push(' '),
            (_, c) if c.is_control() => out.push(' '),
            (_, c) => out.push(c),
        }
    }
    out.trim().chars().take(200).collect()
}

/// The calendar's own name, and its events that touch the days `first` to `last`. None when the text is no calendar.
/// `local` turns a minute in UTC into one of the PC's clock.
pub(super) fn calendar(text: &str, first: i32, last: i32, local: &dyn Fn(Minute) -> Minute) -> Option<(String, Vec<Event>)> {
    let text = unfold(text);
    let root = blocks(&text);
    let cal = root.inner.iter().find(|b| b.name.eq_ignore_ascii_case("VCALENDAR"))?;
    let zones = cal.inner.iter().filter(|b| b.name.eq_ignore_ascii_case("VTIMEZONE"))
        .filter_map(|b| Some((b.get("TZID")?.value.trim(), Zone::read(b, last + 1)?))).collect();
    let times = Times { zones, local };
    let events = || cal.inner.iter().filter(|b| b.name.eq_ignore_ascii_case("VEVENT"));
    // one day of a repeating event that was moved or cancelled stands as an event of its own: it takes that day's place
    let mut moved: HashMap<&str, Vec<Minute>> = HashMap::new();
    for e in events() {
        if let (Some(uid), Some(id)) = (e.get("UID"), e.get("RECURRENCE-ID"))
            && let Some((t, clock)) = when(id, id.value) {
                moved.entry(uid.value).or_default().push(times.here(t, &clock));
            }
    }
    let mut out = Vec::new();
    for e in events() {
        add(e, &times, &moved, (first, last), &mut out);
    }
    Some((cal.get("X-WR-CALNAME").map(|p| plain(p.value)).unwrap_or_default(), out))
}

fn add(e: &Block, times: &Times, moved: &HashMap<&str, Vec<Minute>>, (first, last): (i32, i32), out: &mut Vec<Event>) {
    if e.get("STATUS").is_some_and(|s| s.value.trim().eq_ignore_ascii_case("CANCELLED")) { return; }
    let Some((start, clock)) = e.get("DTSTART").and_then(|p| when(p, p.value)) else { return };
    let begins = times.here(start, &clock);
    let all_day = clock == Clock::Day;
    let length = e.get("DTEND").and_then(|p| when(p, p.value)).map(|(t, c)| times.here(t, &c) - begins)
        .or_else(|| e.get("DURATION").and_then(|p| duration(p.value)))
        .unwrap_or(if all_day { DAY } else { 0 }).max(if all_day { DAY } else { 0 });
    let mut starts = vec![begins];
    if e.get("RECURRENCE-ID").is_none() {
        if let Some(rule) = e.get("RRULE").and_then(|p| Rule::parse(p.value)) {
            // by the clock of the event's own zone, so that 9:00 there stays 9:00 there when the clocks change
            let until = rule.until.as_deref().and_then(digits).map(|(t, utc)| match utc {
                None => (t + DAY - 1, false),
                Some(true) => ((times.local)(t), true),
                Some(false) => (t, false),
            });
            let days = rule.days(start.div_euclid(DAY) as i32, last + 1);
            starts = days.into_iter().map(|d| d as Minute * DAY + start.rem_euclid(DAY)).filter_map(|t| {
                let here = times.here(t, &clock);
                until.is_none_or(|(u, by_here)| if by_here { here <= u } else { t <= u }).then_some(here)
            }).collect();
        }
        let listed = |name| e.all(name).flat_map(|p| p.value.split(',').filter_map(|v| when(p, v))).map(|(t, c)| times.here(t, &c)).collect::<Vec<_>>();
        starts.extend(listed("RDATE"));
        let gone = listed("EXDATE");
        let moved = e.get("UID").and_then(|u| moved.get(u.value));
        starts.retain(|t| !gone.contains(t) && moved.is_none_or(|m| !m.contains(t)));
        starts.sort_unstable();
        starts.dedup();
    }
    let title = e.get("SUMMARY").map(|p| plain(p.value)).filter(|s| !s.is_empty()).unwrap_or_else(|| "…".into());
    for t in starts {
        let day = t.div_euclid(DAY) as i32;
        let ends = (t + length - 1).max(t).div_euclid(DAY) as i32; // midnight ends the day before
        if ends >= first && day <= last {
            out.push(Event { first: day, last: ends, minute: (!all_day).then(|| t.rem_euclid(DAY) as i32), title: title.clone() });
        }
    }
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
