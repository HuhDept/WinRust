//! The days a repeating event falls on (RRULE, RFC 5545). Days are counted from 1970-01-01.
use super::{date_of, day_number};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every { Day, Week, Month, Year }

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rule {
    every: Every,
    step: i32,
    count: Option<usize>,
    pub(super) until: Option<String>, // as written: a day, or a time in UTC or in the event's zone
    week_days: Vec<(i32, i32)>,       // the how-manieth of its month (0 = all, -1 = the last), and Monday = 0
    month_days: Vec<i32>,
    months: Vec<i32>,
    positions: Vec<i32>,
    week_start: i32,
}

/// Monday = 0. 1970-01-01 was a Thursday.
fn week_day(day: i32) -> i32 { (day + 3).rem_euclid(7) }

fn week_day_named(s: &str) -> Option<i32> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|d| *d == s).map(|i| i as i32)
}

fn month_len(y: i32, m: i32) -> i32 {
    if m == 12 { 31 } else { day_number((y, m + 1, 1)) - day_number((y, m, 1)) }
}

impl Rule {
    /// None for a rule this calendar does not know (by the hour, by the number of the week): only its first day is shown.
    pub(super) fn parse(text: &str) -> Option<Rule> {
        let mut r = Rule { every: Every::Day, step: 1, count: None, until: None, week_days: vec![], month_days: vec![], months: vec![], positions: vec![], week_start: 0 };
        let mut known = false;
        let numbers = |v: &str| v.split(',').map(|n| n.trim().parse::<i32>().ok()).collect::<Option<Vec<_>>>();
        for part in text.trim().split(';').filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once('=')?;
            match key {
                "FREQ" => {
                    known = true;
                    r.every = match value { "DAILY" => Every::Day, "WEEKLY" => Every::Week, "MONTHLY" => Every::Month, "YEARLY" => Every::Year, _ => return None };
                }
                "INTERVAL" => r.step = value.parse().ok().filter(|n| (1..=1000).contains(n))?,
                "COUNT" => r.count = Some(value.parse().ok()?),
                "UNTIL" => r.until = Some(value.into()),
                "WKST" => r.week_start = week_day_named(value)?,
                "BYDAY" => {
                    for d in value.split(',') {
                        let (nth, name) = d.split_at_checked(d.len().checked_sub(2)?)?;
                        r.week_days.push((if nth.is_empty() { 0 } else { nth.parse().ok()? }, week_day_named(name)?));
                    }
                }
                "BYMONTHDAY" => r.month_days = numbers(value)?,
                "BYMONTH" => r.months = numbers(value)?,
                "BYSETPOS" => r.positions = numbers(value)?,
                _ => return None,
            }
        }
        known.then_some(r)
    }

    fn month_fits(&self, month: i32) -> bool { self.months.is_empty() || self.months.contains(&month) }

    /// The days of one span (a month, or a whole year for "the 20th Monday of the year") that the rule names.
    fn in_span(&self, first: i32, len: i32, start: i32) -> Vec<i32> {
        (0..len).filter(|i| {
            let by_month_day = self.month_days.is_empty() || self.month_days.iter().any(|&n| if n > 0 { n == i + 1 } else { len + n == *i });
            let by_week_day = self.week_days.is_empty() || self.week_days.iter().any(|&(nth, wd)| {
                week_day(first + i) == wd && (nth == 0 || if nth > 0 { i / 7 + 1 == nth } else { (len - 1 - i) / 7 + 1 == -nth })
            });
            by_month_day && by_week_day && (!self.month_days.is_empty() || !self.week_days.is_empty() || i + 1 == date_of(start).2)
        }).map(|i| first + i).collect()
    }

    /// The days of the `n`th period after the one of `start`, in order.
    fn period(&self, start: i32, n: i32) -> Vec<i32> {
        let (y, m, _) = date_of(start);
        let n = n.saturating_mul(self.step);
        let mut days = match self.every {
            Every::Day => {
                let day = start + n;
                let (y, m, d) = date_of(day);
                let fits = self.month_fits(m)
                    && (self.month_days.is_empty() || self.month_days.iter().any(|&x| x == d || x < 0 && month_len(y, m) + x + 1 == d))
                    && (self.week_days.is_empty() || self.week_days.iter().any(|w| w.1 == week_day(day)));
                if fits { vec![day] } else { vec![] }
            }
            Every::Week => {
                let week = start - (week_day(start) - self.week_start).rem_euclid(7) + n.saturating_mul(7);
                (week..week + 7).filter(|&d| {
                    let named = if self.week_days.is_empty() { week_day(d) == week_day(start) } else { self.week_days.iter().any(|w| w.1 == week_day(d)) };
                    named && self.month_fits(date_of(d).1)
                }).collect()
            }
            Every::Month => {
                let month = y * 12 + m - 1 + n;
                let (y, m) = (month.div_euclid(12), month.rem_euclid(12) + 1);
                if self.month_fits(m) { self.in_span(day_number((y, m, 1)), month_len(y, m), start) } else { vec![] }
            }
            Every::Year if self.months.is_empty() && self.month_days.is_empty() && !self.week_days.is_empty() => {
                let first = day_number((y + n, 1, 1));
                self.in_span(first, day_number((y + n + 1, 1, 1)) - first, start)
            }
            Every::Year => (1..=12)
                .filter(|&x| if self.months.is_empty() && self.month_days.is_empty() { x == m } else { self.month_fits(x) })
                .flat_map(|m| self.in_span(day_number((y + n, m, 1)), month_len(y + n, m), start))
                .collect(),
        };
        if !self.positions.is_empty() {
            let len = days.len() as i32;
            days = days.iter().enumerate().filter(|(i, _)| self.positions.iter().any(|&p| p == *i as i32 + 1 || p < 0 && len + p == *i as i32)).map(|d| *d.1).collect();
        }
        days
    }

    /// The days from `start` to `last`, both with it: `start` always counts as the first one.
    pub(super) fn days(&self, start: i32, last: i32) -> Vec<i32> {
        let max = self.count.unwrap_or(usize::MAX).min(40_000);
        let mut out = vec![start];
        for n in 0..40_000 {
            let found = self.period(start, n);
            // a period of its own may have no day at all (the 31st in a short month): look at where it is, not at what it has
            let begins = match self.every { Every::Day => 1, Every::Week => 7, Every::Month => 28, Every::Year => 365 } as i64 * n as i64 * self.step as i64 + start as i64 - 366;
            if begins > last as i64 { break; }
            for d in found.into_iter().filter(|&d| d > start) {
                if d > last || out.len() >= max { return out; }
                out.push(d);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(rule: &str, start: (i32, i32, i32), last: (i32, i32, i32)) -> Vec<(i32, i32)> {
        Rule::parse(rule).unwrap().days(day_number(start), day_number(last)).into_iter().map(|d| (date_of(d).1, date_of(d).2)).collect()
    }

    #[test]
    fn days_and_weeks() {
        assert_eq!(days("FREQ=DAILY;INTERVAL=10;COUNT=4", (2026, 1, 25), (2030, 1, 1)), [(1, 25), (2, 4), (2, 14), (2, 24)]);
        // 2026-01-01 is a Thursday
        assert_eq!(days("FREQ=WEEKLY", (2026, 1, 1), (2026, 1, 21)), [(1, 1), (1, 8), (1, 15)]);
        assert_eq!(days("FREQ=WEEKLY;BYDAY=MO,TH", (2026, 1, 1), (2026, 1, 12)), [(1, 1), (1, 5), (1, 8), (1, 12)]);
        // every other week: the first day of the week decides which Sunday is in it
        assert_eq!(days("FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO", (1997, 8, 5), (1998, 1, 1)), [(8, 5), (8, 10), (8, 19), (8, 24)]);
        assert_eq!(days("FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU", (1997, 8, 5), (1998, 1, 1)), [(8, 5), (8, 17), (8, 19), (8, 31)]);
        assert_eq!(days("FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR", (2026, 1, 1), (2026, 1, 6)), [(1, 1), (1, 2), (1, 5), (1, 6)]);
    }

    #[test]
    fn months_and_years() {
        assert_eq!(days("FREQ=MONTHLY", (2026, 1, 31), (2026, 6, 1)), [(1, 31), (3, 31), (5, 31)], "a short month is left out");
        assert_eq!(days("FREQ=MONTHLY;BYDAY=2TU", (2026, 1, 13), (2026, 3, 31)), [(1, 13), (2, 10), (3, 10)]);
        assert_eq!(days("FREQ=MONTHLY;BYDAY=-1FR", (2026, 1, 30), (2026, 4, 1)), [(1, 30), (2, 27), (3, 27)]);
        assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=-1", (2026, 1, 31), (2026, 3, 31)), [(1, 31), (2, 28), (3, 31)]);
        assert_eq!(days("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", (2026, 1, 30), (2026, 3, 31)), [(1, 30), (2, 27), (3, 31)]);
        assert_eq!(days("FREQ=YEARLY", (2024, 2, 29), (2029, 1, 1)), [(2, 29), (2, 29)], "only in leap years");
        assert_eq!(days("FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU", (1970, 3, 29), (1972, 1, 1)), [(3, 29), (3, 28)]);
        assert_eq!(days("FREQ=YEARLY;BYDAY=20MO", (1997, 5, 19), (1999, 12, 31)), [(5, 19), (5, 18), (5, 17)]);
    }

    #[test]
    fn a_rule_it_does_not_know_is_refused() {
        for bad in ["", "FREQ=HOURLY", "FREQ=DAILY;INTERVAL=0", "FREQ=YEARLY;BYWEEKNO=20", "FREQ=WEEKLY;BYDAY=XX", "FREQ=WEEKLY;BYDAY=é", "INTERVAL=2"] {
            assert_eq!(Rule::parse(bad), None, "{bad}");
        }
    }
}
