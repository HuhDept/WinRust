//! How much went through today and this month, counted while the bar runs and kept in a small file.

use super::*;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(180); // the file is written at most this often

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Count {
    day: u32, // 20261227
    today: (u64, u64),
    month: (u64, u64),
}

struct State { count: Count, total: Option<(u64, u64)>, saved: Instant, dirty: bool }

static STATE: Mutex<Option<State>> = Mutex::new(None);

impl Count {
    /// On the day `day` `(down, up)` more bytes went through.
    fn add(&mut self, day: u32, (down, up): (u64, u64)) {
        if self.day / 100 != day / 100 { self.month = (0, 0); }
        if self.day != day { self.today = (0, 0); }
        self.day = day;
        for c in [&mut self.today, &mut self.month] { *c = (c.0.saturating_add(down), c.1.saturating_add(up)); }
    }

    fn text(&self) -> String { format!("{} {} {} {} {}", self.day, self.today.0, self.today.1, self.month.0, self.month.1) }

    fn parse(s: &str) -> Option<Count> {
        let v: Vec<u64> = s.split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let [day, a, b, c, d] = v[..] else { return None };
        Some(Count { day: day.try_into().ok()?, today: (a, b), month: (c, d) })
    }
}

fn file() -> std::path::PathBuf { crate::appdata_file("topbar-net-usage.txt") }

fn day() -> u32 {
    let mut t: SYSTEMTIME = unsafe { zeroed() };
    unsafe { GetLocalTime(&mut t) };
    t.wYear as u32 * 10000 + t.wMonth as u32 * 100 + t.wDay as u32
}

fn fresh() -> State {
    let count = std::fs::read_to_string(file()).ok().and_then(|s| Count::parse(&s)).unwrap_or_default();
    State { count, total: None, saved: Instant::now(), dirty: false }
}

/// `total`: the bytes counted since the bar started.
pub(super) fn add(total: (u64, u64)) {
    let mut s = STATE.lock().unwrap();
    let s = s.get_or_insert_with(fresh);
    let Some(was) = s.total.replace(total) else { return };
    let more = (total.0.saturating_sub(was.0), total.1.saturating_sub(was.1));
    let old = s.count;
    s.count.add(day(), more);
    s.dirty |= s.count != old;
    if s.dirty && s.saved.elapsed() >= EVERY {
        (s.dirty, s.saved) = (false, Instant::now());
        let text = s.count.text();
        crate::shared::spawn(move || {
            // whole or not at all: a half written file would lose the month
            let tmp = file().with_extension("tmp");
            let _ = winrust_common::user_fs::run(|| { std::fs::write(&tmp, text)?; std::fs::rename(&tmp, file()) });
        });
    }
}

/// Today's and this month's bytes (down, up).
pub(super) fn now() -> ((u64, u64), (u64, u64)) {
    let mut c = STATE.lock().unwrap().get_or_insert_with(fresh).count;
    if !PREVIEW.load(Relaxed) { c.add(day(), (0, 0)); } // yesterday's are not today's
    (c.today, c.month)
}

pub(super) fn sample() {
    let count = Count { day: day(), today: (3_640_000_000, 412_000_000), month: (96_800_000_000, 11_200_000_000) };
    *STATE.lock().unwrap() = Some(State { count, total: None, saved: Instant::now(), dirty: false });
}

#[test]
fn a_new_day_and_a_new_month_start_at_zero() {
    let mut c = Count::default();
    c.add(20261230, (100, 10));
    c.add(20261230, (1, 1));
    assert_eq!((c.today, c.month), ((101, 11), (101, 11)));
    c.add(20261231, (5, 5));
    assert_eq!((c.today, c.month), ((5, 5), (106, 16)));
    c.add(20270101, (7, 0));
    assert_eq!((c.today, c.month), ((7, 0), (7, 0)));
}

#[test]
fn the_file_gives_back_what_was_written() {
    let c = Count { day: 20261227, today: (1, 2), month: (3, u64::MAX) };
    assert_eq!(Count::parse(&c.text()), Some(c));
    for s in ["", "1 2 3", "x 1 2 3 4", "20261227 1 2 3 4 5"] { assert_eq!(Count::parse(s), None, "{s}"); }
}
