//! Pure calendar date math for the Calendar widget: month stepping, 6-week grids, ISO weeks and day-of-year.

use super::timefmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: i32,
    pub day: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub date: Date,
    pub in_month: bool,
}

pub fn date(year: i32, month: i32, day: u32) -> Date {
    let d = day.clamp(1, timefmt::days_in_month(year, month));
    Date { year, month, day: d }
}

/// Steps a year/month pair by whole months, crossing year boundaries cleanly.
pub fn step_month(year: i32, month: i32, delta: i32) -> (i32, i32) {
    let total = year * 12 + (month - 1) + delta;
    (total.div_euclid(12), total.rem_euclid(12) + 1)
}

/// Steps a selected date by whole months, clamping the day to the target month's length.
pub fn step_date_month(d: Date, delta: i32) -> Date {
    let (y, m) = step_month(d.year, d.month, delta);
    date(y, m, d.day)
}

pub fn days_in_year(year: i32) -> u32 {
    if timefmt::is_leap(year) { 366 } else { 365 }
}

/// 1-based day of the year.
pub fn day_of_year(year: i32, month: i32, day: u32) -> u32 {
    let mut n = day;
    for m in 1..month {
        n += timefmt::days_in_month(year, m);
    }
    n.clamp(1, days_in_year(year))
}

/// ISO-8601 week `(iso_year, week)` for a Gregorian date.
pub fn iso_week(year: i32, month: i32, day: u32) -> (i32, u32) {
    let doy = day_of_year(year, month, day) as i64;
    let iso_wd = timefmt::weekday(year, month, day as i32) as i64 + 1;
    let thursday = doy + (4 - iso_wd);
    let year_days = days_in_year(year) as i64;
    if thursday < 1 {
        iso_week(year - 1, 12, 31)
    } else if thursday > year_days {
        (year + 1, 1)
    } else {
        (year, ((thursday - 1) / 7 + 1) as u32)
    }
}

/// The 42 dates (six full rows) of a month grid, including adjacent-month leading/trailing days.
pub fn grid_cells(year: i32, month: i32, first_weekday: u32) -> Vec<Cell> {
    let first = first_weekday % 7;
    let lead = (timefmt::weekday(year, month, 1) as i32 - first as i32).rem_euclid(7) as u32;
    let current = timefmt::days_in_month(year, month);
    let (py, pm) = step_month(year, month, -1);
    let prev = timefmt::days_in_month(py, pm);
    let (ny, nm) = step_month(year, month, 1);
    (0..42u32)
        .map(|i| {
            if i < lead {
                Cell { date: Date { year: py, month: pm, day: prev - lead + i + 1 }, in_month: false }
            } else if i < lead + current {
                Cell { date: Date { year, month, day: i - lead + 1 }, in_month: true }
            } else {
                Cell { date: Date { year: ny, month: nm, day: i - lead - current + 1 }, in_month: false }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_stepping_crosses_year_boundaries() {
        assert_eq!(step_month(2026, 12, 1), (2027, 1));
        assert_eq!(step_month(2026, 1, -1), (2025, 12));
        assert_eq!(step_month(2026, 11, 2), (2027, 1));
        assert_eq!(step_month(2026, 2, 24), (2028, 2));
        let d = Date { year: 2026, month: 1, day: 31 };
        assert_eq!(step_date_month(d, 1), Date { year: 2026, month: 2, day: 28 });
        assert_eq!(step_date_month(d, -1), Date { year: 2025, month: 12, day: 31 });
    }

    #[test]
    fn iso_weeks_match_known_boundaries() {
        assert_eq!(iso_week(2026, 11, 14), (2026, 46));
        assert_eq!(iso_week(2026, 1, 1), (2026, 1));
        assert_eq!(iso_week(2024, 12, 30), (2025, 1));
        assert_eq!(iso_week(2021, 1, 1), (2020, 53));
        assert_eq!(iso_week(2020, 12, 31), (2020, 53));
        assert_eq!(iso_week(2027, 1, 1), (2026, 53));
    }

    #[test]
    fn day_of_year_accounts_for_leap_years() {
        assert_eq!(day_of_year(2026, 11, 14), 318);
        assert_eq!(days_in_year(2026), 365);
        assert_eq!(days_in_year(2024), 366);
        assert_eq!(day_of_year(2024, 2, 29), 60);
        assert_eq!(day_of_year(2024, 12, 31), 366);
        assert_eq!(day_of_year(2026, 12, 31), 365);
    }

    #[test]
    fn grid_has_six_rows_with_adjacent_months() {
        let cells = grid_cells(2026, 12, 0);
        assert_eq!(cells.len(), 42);
        assert_eq!(cells.iter().filter(|c| c.in_month).count(), 31);
        assert!(cells[0].date == Date { year: 2026, month: 11, day: 30 } && !cells[0].in_month);
        assert!(cells[32].date == Date { year: 2027, month: 1, day: 1 } && !cells[32].in_month);
        let aug = grid_cells(2026, 8, 0);
        assert!(aug[5].date == Date { year: 2026, month: 8, day: 1 });
        assert_eq!(aug.len(), 42);
    }
}
