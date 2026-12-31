//! Pure civil (tabular) Hijri date conversion for the Calendar widget.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hijri {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

fn julian_day(mut year: i32, mut month: i32, day: i32) -> i64 {
    if month < 3 {
        year -= 1;
        month += 12;
    }
    let a = year.div_euclid(100);
    let b = 2 - a + a.div_euclid(4);
    ((365.25 * (year as f64 + 4716.0)).floor() as i64)
        + ((30.6001 * (month as f64 + 1.0)).floor() as i64)
        + day as i64
        + b as i64
        - 1524
}

/// Gregorian date to the tabular Islamic (Kuwaiti) calendar.
pub fn from_gregorian(year: i32, month: i32, day: i32) -> Hijri {
    let jd = julian_day(year, month, day);
    let mut l = jd - 1_948_440 + 10_632;
    let n = (l - 1).div_euclid(10_631);
    l = l - 10_631 * n + 354;
    let j = ((10_985 - l).div_euclid(5_316)) * ((50 * l).div_euclid(17_719)) + (l.div_euclid(5_670)) * ((43 * l).div_euclid(15_238));
    l = l - ((30 - j).div_euclid(15)) * ((17_719 * j).div_euclid(50)) - (j.div_euclid(16)) * ((15_238 * j).div_euclid(43)) + 29;
    let month = ((24 * l).div_euclid(709)).clamp(1, 12) as u32;
    let day = (l - (709 * month as i64).div_euclid(24)).clamp(1, 30) as u32;
    let year = (30 * n + j - 30) as i32;
    Hijri { year, month, day }
}

pub fn month_name(month: u32) -> &'static str {
    match month {
        1 => "Muharram",
        2 => "Safar",
        3 => "Rabi I",
        4 => "Rabi II",
        5 => "Jumada I",
        6 => "Jumada II",
        7 => "Rajab",
        8 => "Sha'ban",
        9 => "Ramadan",
        10 => "Shawwal",
        11 => "Dhu al-Qi'dah",
        _ => "Dhu al-Hijjah",
    }
}

/// Full calendar footer month name, such as "Jumada al-Thani".
pub fn month_name_long(month: u32) -> &'static str {
    match month {
        1 => "Muharram",
        2 => "Safar",
        3 => "Rabi al-Awwal",
        4 => "Rabi al-Thani",
        5 => "Jumada al-Ula",
        6 => "Jumada al-Thani",
        7 => "Rajab",
        8 => "Sha'ban",
        9 => "Ramadan",
        10 => "Shawwal",
        11 => "Dhu al-Qi'dah",
        _ => "Dhu al-Hijjah",
    }
}

/// Short readout such as "15 Rajab 1448 AH".
pub fn format(year: i32, month: i32, day: i32) -> String {
    let h = from_gregorian(year, month, day);
    format!("{} {} {} AH", h.day, month_name(h.month), h.year)
}

/// Compact readout for small cards: "15 Rajab".
pub fn format_compact(year: i32, month: i32, day: i32) -> String {
    let h = from_gregorian(year, month, day);
    format!("{} {}", h.day, month_name(h.month))
}

/// Full footer readout such as "4 Jumada al-Thani 1448 AH".
pub fn format_long(year: i32, month: i32, day: i32) -> String {
    let h = from_gregorian(year, month, day);
    format!("{} {} {} AH", h.day, month_name_long(h.month), h.year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_known_dates() {
        assert_eq!(from_gregorian(2023, 7, 19), Hijri { year: 1445, month: 1, day: 1 });
        assert_eq!(from_gregorian(2026, 12, 25), Hijri { year: 1448, month: 7, day: 15 });
        assert_eq!(from_gregorian(2024, 3, 11), Hijri { year: 1445, month: 9, day: 1 });
        assert_eq!(format(2026, 12, 25), "15 Rajab 1448 AH");
        assert_eq!(format_long(2026, 11, 15), "4 Jumada al-Thani 1448 AH");
        assert_eq!(month_name(12), "Dhu al-Hijjah");
    }
}
