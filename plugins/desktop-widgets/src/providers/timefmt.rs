//! Clock and calendar texts: locale-correct time and date strings plus a pure month grid (tested without Windows).

use std::ptr::null;
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Globalization::{
    DATE_SHORTDATE, GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_RETURN_NUMBER, LOCALE_SABBREVDAYNAME1,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};

pub fn now() -> SYSTEMTIME {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    st
}

pub fn utc_now() -> SYSTEMTIME {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetSystemTime(&mut st) };
    st
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Formats a time with the user's 24-hour or 12-hour (AM/PM) picture.
pub fn fmt_time_in(st: &SYSTEMTIME, h24: bool) -> String {
    let pic = wide(if h24 { "HH:mm" } else { "h:mm tt" });
    let mut buf = [0u16; 64];
    let n = unsafe { GetTimeFormatEx(null(), 0, st, pic.as_ptr(), buf.as_mut_ptr(), buf.len() as i32) };
    if n > 0 {
        return to_string(&buf[..n as usize]);
    }
    if h24 {
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    } else {
        let h = st.wHour % 12;
        format!("{}:{:02} {}", if h == 0 { 12 } else { h }, st.wMinute, if st.wHour < 12 { "AM" } else { "PM" })
    }
}

/// Localized clock time without the AM/PM marker, plus the separate localized marker (empty in 24-hour mode).
pub fn fmt_time_split(st: &SYSTEMTIME, h24: bool) -> (String, String) {
    let pic = wide(if h24 { "HH:mm" } else { "h:mm" });
    let mut buf = [0u16; 64];
    let n = unsafe { GetTimeFormatEx(null(), 0, st, pic.as_ptr(), buf.as_mut_ptr(), buf.len() as i32) };
    let main = if n > 0 {
        to_string(&buf[..n as usize])
    } else if h24 {
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    } else {
        let h = st.wHour % 12;
        format!("{}:{:02}", if h == 0 { 12 } else { h }, st.wMinute)
    };
    if h24 {
        return (main, String::new());
    }
    let marker = wide("tt");
    let mut mb = [0u16; 32];
    let k = unsafe { GetTimeFormatEx(null(), 0, st, marker.as_ptr(), mb.as_mut_ptr(), mb.len() as i32) };
    let suffix = if k > 0 { to_string(&mb[..k as usize]) } else if st.wHour < 12 { "AM".to_string() } else { "PM".to_string() };
    (main, suffix.trim().to_string())
}

pub fn fmt_date_short(st: &SYSTEMTIME) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetDateFormatEx(null(), DATE_SHORTDATE, st, null(), buf.as_mut_ptr(), buf.len() as i32, null()) };
    if n <= 0 { format!("{:02}.{:02}", st.wDay, st.wMonth) } else { to_string(&buf[..n as usize]) }
}

/// Formats `st` with a custom date/time picture such as `"MMMM"` or `"ddd"`.
pub fn fmt_picture(st: &SYSTEMTIME, picture: &str) -> String {
    let fmt = wide(picture);
    let mut buf = [0u16; 128];
    let n = unsafe { GetDateFormatEx(null(), 0, st, fmt.as_ptr(), buf.as_mut_ptr(), buf.len() as i32, null()) };
    if n <= 0 { String::new() } else { to_string(&buf[..n as usize]) }
}

/// Abbreviated weekday names in Monday..Sunday order (`LOCALE_SABBREVDAYNAME1..7`).
pub fn weekday_names() -> [String; 7] {
    std::array::from_fn(|i| {
        let mut buf = [0u16; 32];
        let n = unsafe { GetLocaleInfoEx(null(), LOCALE_SABBREVDAYNAME1 + i as u32, buf.as_mut_ptr(), buf.len() as i32) };
        if n <= 0 { String::new() } else { to_string(&buf[..n as usize]) }
    })
}

/// First day of the week as 0 = Monday .. 6 = Sunday.
pub fn first_weekday() -> u32 {
    let mut v: u32 = 0;
    let n = unsafe { GetLocaleInfoEx(null(), LOCALE_IFIRSTDAYOFWEEK | LOCALE_RETURN_NUMBER, (&mut v as *mut u32).cast(), 2) };
    if n > 0 { v % 7 } else { 0 }
}

/// Shifts a UTC `SYSTEMTIME` by whole hours (for the world-clock rows).
pub fn shift_hours(st: &SYSTEMTIME, hours: i32) -> SYSTEMTIME {
    unsafe {
        let mut ft: FILETIME = std::mem::zeroed();
        if SystemTimeToFileTime(st, &mut ft) == 0 {
            return *st;
        }
        let raw = ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) as i64;
        let shifted = (raw + hours as i64 * 3600 * 10_000_000).max(0) as u64;
        ft.dwLowDateTime = shifted as u32;
        ft.dwHighDateTime = (shifted >> 32) as u32;
        let mut out: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&ft, &mut out) == 0 { *st } else { out }
    }
}

pub fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: i32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap(year) { 29 } else { 28 },
        _ => 30,
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(year: i32, month: i32, day: i32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era as i64 * 146_097 + doe as i64 - 719_468
}

/// Weekday of a date with 0 = Monday .. 6 = Sunday.
pub fn weekday(year: i32, month: i32, day: i32) -> u32 {
    // 1970-01-01 was a Thursday (3 with Monday = 0).
    (days_from_civil(year, month, day) + 3).rem_euclid(7) as u32
}

/// Day numbers of a month laid out in weeks of 7 starting at `first_day` (0 = Monday); `None` pads empty cells.
#[cfg(test)]
pub fn month_cells(year: i32, month: i32, first_day: u32) -> Vec<Option<u32>> {
    let offset = (weekday(year, month, 1) as i32 - first_day as i32).rem_euclid(7) as usize;
    let days = days_in_month(year, month) as usize;
    let rows = (offset + days).div_ceil(7);
    let mut cells = vec![None; rows * 7];
    for d in 0..days {
        cells[offset + d] = Some(d as u32 + 1);
    }
    cells
}

/// Short day names in the user's first-day order, for the calendar's weekday header.
pub fn weekday_order(first_day: u32) -> Vec<String> {
    let names = weekday_names();
    (0..7).map(|i| names[((first_day as usize) + i) % 7].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_years_and_month_lengths() {
        assert!(is_leap(2024) && is_leap(2000) && !is_leap(1900) && !is_leap(2026));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2026, 4), 30);
    }

    #[test]
    fn weekdays_match_known_dates() {
        // Monday = 0
        assert_eq!(weekday(1970, 1, 1), 3); // Thursday
        assert_eq!(weekday(2000, 1, 1), 5); // Saturday
        assert_eq!(weekday(2024, 2, 29), 3); // Thursday
        assert_eq!(weekday(2026, 12, 25), 4); // Friday
        assert_eq!(weekday(1969, 12, 31), 2); // Wednesday
    }

    #[test]
    fn month_grids_pad_and_wrap() {
        let mon = month_cells(2026, 12, 0);
        assert_eq!(mon.len(), 35); // Dec 1 2026 is Tuesday, 31 days -> 5 rows
        assert_eq!(mon[0], None);
        assert_eq!(mon[1], Some(1));
        assert_eq!(mon[31], Some(31));
        assert_eq!(mon[32], None);
        let sun = month_cells(2026, 12, 6);
        assert_eq!(sun[0], None);
        assert_eq!(sun[1], None);
        assert_eq!(sun[2], Some(1));
        assert_eq!(sun.len(), 35);
        // August 2026 starts on Saturday: a 6-row month with Monday first
        let aug = month_cells(2026, 8, 0);
        assert_eq!(aug.len(), 42);
        assert_eq!(aug[5], Some(1));
        assert_eq!(aug[35], Some(31));
        // February 2024, Monday first: 29 days from Thursday -> 5 rows
        assert_eq!(month_cells(2024, 2, 0).len(), 35);
        assert_eq!(month_cells(2024, 2, 0)[3], Some(1));
    }
}
