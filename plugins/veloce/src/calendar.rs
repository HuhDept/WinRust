//! Gregorian date arithmetic for the calendar flyout. Pure, tested.

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

/// `m` in 1..=12.
pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 = Monday .. 6 = Sunday (Sakamoto's method).
pub fn weekday(y: i32, m: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let sunday0 = (y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + T[(m as usize - 1) % 12] + d as i32)
        .rem_euclid(7);
    ((sunday0 + 6) % 7) as u32
}

/// The month `delta` months from (`y`, `m`).
pub fn add_months(y: i32, m: u32, delta: i32) -> (i32, u32) {
    let i = y * 12 + (m as i32 - 1) + delta;
    (i.div_euclid(12), i.rem_euclid(12) as u32 + 1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// False for the days of the previous and next month that fill the grid.
    pub in_month: bool,
}

/// Six weeks starting on the week that holds the 1st; `first_weekday` is 0 = Monday .. 6 = Sunday.
pub fn month_grid(y: i32, m: u32, first_weekday: u32) -> [Cell; 42] {
    let lead = (weekday(y, m, 1) + 7 - first_weekday % 7) % 7;
    let (py, pm) = add_months(y, m, -1);
    let (ny, nm) = add_months(y, m, 1);
    let prev_days = days_in_month(py, pm);
    let days = days_in_month(y, m);
    std::array::from_fn(|i| {
        let i = i as u32;
        if i < lead {
            Cell { year: py, month: pm, day: prev_days - lead + 1 + i, in_month: false }
        } else if i - lead < days {
            Cell { year: y, month: m, day: i - lead + 1, in_month: true }
        } else {
            Cell { year: ny, month: nm, day: i - lead - days + 1, in_month: false }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_years() {
        assert!(is_leap(2024) && is_leap(2000));
        assert!(!is_leap(1900) && !is_leap(2026));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2026, 11), 30);
    }

    #[test]
    fn weekdays() {
        assert_eq!(weekday(2024, 1, 1), 0, "Monday");
        assert_eq!(weekday(2026, 12, 19), 5, "Saturday");
        assert_eq!(weekday(2000, 2, 29), 1, "Tuesday");
        assert_eq!(weekday(1970, 1, 1), 3, "Thursday");
    }

    #[test]
    fn month_steps() {
        assert_eq!(add_months(2026, 12, 1), (2027, 1));
        assert_eq!(add_months(2026, 1, -1), (2025, 12));
        assert_eq!(add_months(2026, 6, -18), (2024, 12));
        assert_eq!(add_months(2026, 6, 0), (2026, 6));
    }

    #[test]
    fn grid_monday_first() {
        // December 2026 starts on a Tuesday: one day of November first.
        let g = month_grid(2026, 12, 0);
        assert_eq!(g[0], Cell { year: 2026, month: 11, day: 30, in_month: false });
        assert_eq!(g[1], Cell { year: 2026, month: 12, day: 1, in_month: true });
        assert_eq!(g[31], Cell { year: 2026, month: 12, day: 31, in_month: true });
        assert_eq!(g[32], Cell { year: 2027, month: 1, day: 1, in_month: false });
        assert_eq!(g.iter().filter(|c| c.in_month).count(), 31);
    }

    #[test]
    fn grid_sunday_first() {
        let g = month_grid(2026, 12, 6);
        assert_eq!(g[2].day, 1, "Sun, Mon, then Tuesday the 1st");
        assert_eq!(g[0], Cell { year: 2026, month: 11, day: 29, in_month: false });
    }

    #[test]
    fn grid_month_starting_on_first_weekday_has_no_lead() {
        // June 2026 starts on a Monday
        assert_eq!(month_grid(2026, 6, 0)[0], Cell { year: 2026, month: 6, day: 1, in_month: true });
    }
}
