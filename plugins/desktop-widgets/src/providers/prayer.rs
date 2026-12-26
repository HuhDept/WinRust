//! Local prayer-time calculation (Fajr 18°, Isha 17°, Asr with shadow factor 1) for the configured coordinates and the
//! system's current UTC offset. No network is used.

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Time::SystemTimeToFileTime;
use winrust_common::widgets::PrayerMethod;
use super::timefmt;

/// Fajr, Sunrise, Dhuhr, Asr, Maghrib, Isha — local decimal hours (0..24).
pub fn times_for_method(lat: f64, lon: f64, tz_min: f64, year: i32, month: i32, day: i32, method: PrayerMethod) -> Option<[f64; 6]> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) || !tz_min.is_finite() {
        return None;
    }
    let (y, m) = if month <= 2 { (year - 1, month + 12) } else { (year, month) };
    let a = (y as f64 / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    let jd = (365.25 * (y as f64 + 4716.0)).floor() + (30.6001 * (m as f64 + 1.0)).floor() + day as f64 + b - 1524.5 - lon / 360.0;
    let g = (357.529 + 0.98560028 * jd).rem_euclid(360.0).to_radians();
    let q = (280.459 + 0.98564736 * jd).rem_euclid(360.0);
    let l = (q + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).rem_euclid(360.0).to_radians();
    let e = (23.439 - 0.00000036 * jd).to_radians();
    let ra = (e.cos() * l.sin()).atan2(l.cos()).to_degrees().rem_euclid(360.0) / 15.0;
    let decl = (e.sin() * l.sin()).asin().to_degrees();
    let mut eqt = (q / 15.0 - ra).rem_euclid(24.0);
    if eqt > 12.0 {
        eqt -= 24.0;
    }
    let noon = 12.0 - lon / 15.0 - eqt + tz_min / 60.0;
    let ha = |alt: f64| -> Option<f64> {
        let latr = lat.to_radians();
        let declr = decl.to_radians();
        let cos_h = (alt.to_radians().sin() - latr.sin() * declr.sin()) / (latr.cos() * declr.cos());
        if !cos_h.is_finite() || !(-1.0..=1.0).contains(&cos_h) {
            return None;
        }
        Some(cos_h.acos().to_degrees() / 15.0)
    };
    let (fajr_angle, isha_angle, isha_delay, asr_factor) = match method {
        PrayerMethod::Mwl => (18.0, 17.0, 0.0, 1.0),
        PrayerMethod::UmmAlQura => (18.5, 0.0, 90.0, 1.0),
        PrayerMethod::Egyptian => (19.5, 17.5, 0.0, 1.0),
        PrayerMethod::Isna => (15.0, 15.0, 0.0, 1.0),
        PrayerMethod::Karachi => (18.0, 18.0, 0.0, 2.0),
    };
    let h_fajr = ha(-fajr_angle)?;
    let h_sun = ha(-0.833)?;
    let z = (lat - decl).abs().to_radians().tan();
    let asr_alt = (1.0 / (asr_factor + z)).atan().to_degrees();
    let h_asr = ha(asr_alt)?;
    let isha = if isha_delay > 0.0 {
        noon + h_sun + isha_delay / 60.0
    } else {
        noon + ha(-isha_angle)?
    };
    let norm = |h: f64| h.rem_euclid(24.0);
    Some([norm(noon - h_fajr), norm(noon - h_sun), norm(noon), norm(noon + h_asr), norm(noon + h_sun), norm(isha)])
}

/// The current local timezone offset in minutes (UTC + offset).
pub fn tz_minutes() -> f64 {
    let (loc, utc) = (timefmt::now(), timefmt::utc_now());
    let to_min = |st: &windows_sys::Win32::Foundation::SYSTEMTIME| -> Option<i64> {
        let mut ft: FILETIME = unsafe { std::mem::zeroed() };
        if unsafe { SystemTimeToFileTime(st, &mut ft) } == 0 {
            return None;
        }
        let raw = ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) as i64;
        Some(raw / 600_000_000)
    };
    match (to_min(&loc), to_min(&utc)) {
        (Some(l), Some(u)) => (l - u) as f64,
        _ => 0.0,
    }
}

pub struct Day {
    pub times: Option<[f64; 6]>,
    /// Next prayer index and seconds from now (may wrap to tomorrow's Fajr).
    pub next: Option<(usize, u32)>,
    /// Current local decimal hour (0..24), used by the solar arc and past-prayer styling.
    pub now_h: f64,
}

/// Next prayer index and whole seconds until it (wraps to tomorrow's Fajr).
pub fn next_prayer(times: &[f64; 6], now_h: f64) -> (usize, u32) {
    for (i, &h) in times.iter().enumerate() {
        if h > now_h {
            return (i, ((h - now_h) * 3600.0).round().max(0.0) as u32);
        }
    }
    (0, ((24.0 - now_h + times[0]) * 3600.0).round().max(0.0) as u32)
}

pub fn today() -> Day {
    let now = timefmt::now();
    let (lat, lon) = crate::app::prayer_coords();
    let tz = tz_minutes();
    let method = crate::app::prayer_method();
    let times = times_for_method(lat, lon, tz, now.wYear as i32, now.wMonth as i32, now.wDay as i32, method);
    let now_h = now.wHour as f64 + now.wMinute as f64 / 60.0 + now.wSecond as f64 / 3600.0;
    let next = times.map(|t| next_prayer(&t, now_h));
    Day { times, next, now_h }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mwl(a: f64, b: f64) -> Option<[f64; 6]> {
        times_for_method(a, b, 180.0, 2026, 12, 25, PrayerMethod::Mwl)
    }

    #[test]
    fn mecca_times_are_ordered_and_in_range() {
        let t = mwl(21.4225, 39.8262).unwrap();
        for w in t.windows(2) {
            assert!(w[0] < w[1], "times out of order: {t:?}");
        }
        assert!(t[0] > 4.0 && t[0] < 7.0, "fajr {t:?}");
        assert!(t[2] > 11.5 && t[2] < 13.0, "dhuhr {t:?}");
        assert!(t[4] > 17.0 && t[4] < 19.5, "maghrib {t:?}");
        assert!(times_for_method(90.0, 0.0, 0.0, 2026, 6, 21, PrayerMethod::Mwl).is_none());
        let umm = times_for_method(21.4225, 39.8262, 180.0, 2026, 12, 25, PrayerMethod::UmmAlQura).unwrap();
        assert!((umm[5] - (umm[4] + 1.5)).abs() < 0.01, "isha delay {umm:?}");
        let egypt = times_for_method(21.4225, 39.8262, 180.0, 2026, 12, 25, PrayerMethod::Egyptian).unwrap();
        let base = mwl(21.4225, 39.8262).unwrap();
        assert!(egypt[0] < base[0], "higher Fajr angle is earlier");
        let karachi = times_for_method(21.4225, 39.8262, 180.0, 2026, 12, 25, PrayerMethod::Karachi).unwrap();
        assert!(karachi[3] > base[3], "Hanafi Asr is later");
    }

    #[test]
    fn next_prayer_wraps_after_isha() {
        let times = [5.0, 6.0, 12.0, 15.0, 18.0, 20.0];
        let (i, secs) = next_prayer(&times, 17.5);
        assert_eq!(i, 4);
        assert_eq!(secs, 1800);
        let (i, secs) = next_prayer(&times, 21.0);
        assert_eq!(i, 0);
        assert_eq!(secs, 8 * 3600);
    }
}
