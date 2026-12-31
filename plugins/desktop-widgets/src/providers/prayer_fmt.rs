//! Pure Prayer Times texts and geometry: names, short codes, countdowns, times, progress and solar-arc math.

use winrust_common::{t, tf};
use super::hijri;

/// Fajr, Dhuhr, Asr, Maghrib, Isha — the five prayers shown in compact bars and on the solar-axis labels.
pub const FIVE_IDX: [usize; 5] = [0, 2, 3, 4, 5];

fn names_inner() -> [&'static str; 6] {
    [
        t!("Фаджр", "Fajr", ja: "ファジュル", pt: "Fajr", zh: "晨礼", es: "Fajr", de: "Fadschr", fr: "Fajr", tr: "Sabah", tw: "晨禮", ko: "파즈르", uk: "Фаджр"),
        t!("Восход", "Sunrise", ja: "日の出", pt: "Nascer do sol", zh: "日出", es: "Amanecer", de: "Sonnenaufgang", fr: "Lever du soleil", tr: "Güneş", tw: "日出", ko: "일출", uk: "Схід"),
        t!("Зухр", "Dhuhr", ja: "ズフル", pt: "Dhuhr", zh: "晌礼", es: "Dhuhr", de: "Dhuhr", fr: "Dhuhr", tr: "Öğle", tw: "晌禮", ko: "주흐르", uk: "Зухр"),
        t!("Аср", "Asr", ja: "アスル", pt: "Asr", zh: "晡礼", es: "Asr", de: "Asr", fr: "Asr", tr: "İkindi", tw: "晡禮", ko: "아스르", uk: "Аср"),
        t!("Магриб", "Maghrib", ja: "マグリブ", pt: "Maghrib", zh: "昏礼", es: "Maghrib", de: "Maghrib", fr: "Maghrib", tr: "Akşam", tw: "昏禮", ko: "마그리브", uk: "Магриб"),
        t!("Иша", "Isha", ja: "イシャー", pt: "Isha", zh: "宵礼", es: "Isha", de: "Ischa", fr: "Isha", tr: "Yatsı", tw: "宵禮", ko: "이샤", uk: "Іша"),
    ]
}

pub fn names() -> [&'static str; 6] {
    names_inner()
}

pub fn codes() -> [&'static str; 6] {
    [
        t!("ФАЖ", "FJR", ja: "ファ", pt: "FAJ", zh: "晨礼", es: "FAJ", de: "FAJ", fr: "FAJ", tr: "SAH", tw: "晨禮", ko: "파즈", uk: "ФАЖ"),
        t!("ВОС", "SHK", ja: "日の出", pt: "NAS", zh: "日出", es: "AMA", de: "AUF", fr: "LEV", tr: "GÜN", tw: "日出", ko: "일출", uk: "СХІД"),
        t!("ЗУХ", "DHR", ja: "ズフ", pt: "DHU", zh: "晌礼", es: "DHU", de: "DHU", fr: "DHU", tr: "ÖĞL", tw: "晌禮", ko: "주흐", uk: "ЗУХ"),
        t!("АСР", "ASR", ja: "アス", pt: "ASR", zh: "晡礼", es: "ASR", de: "ASR", fr: "ASR", tr: "İKİ", tw: "晡禮", ko: "아스", uk: "АСР"),
        t!("МАГ", "MGB", ja: "マグ", pt: "MAG", zh: "昏礼", es: "MAG", de: "MAG", fr: "MAG", tr: "AKŞ", tw: "昏禮", ko: "마그", uk: "МАГ"),
        t!("ИША", "ISH", ja: "イシ", pt: "ISH", zh: "宵礼", es: "ISH", de: "ISH", fr: "ISH", tr: "YAT", tw: "宵禮", ko: "이샤", uk: "ІША"),
    ]
}

pub fn countdown(secs: u32) -> String {
    let total = secs / 60;
    let (h, m) = (total / 60, total % 60);
    if h > 0 && m > 0 {
        tf!(
            "{} ч, {} мин", "{} hr, {} min",
            ja: "{} 時間 {} 分", pt: "{} h, {} min", zh: "{} 小时 {} 分钟", es: "{} h, {} min",
            de: "{} Std., {} Min.", fr: "{} h, {} min", tr: "{} sa, {} dk", tw: "{} 小時 {} 分鐘",
            ko: "{}시간 {}분", uk: "{} год, {} хв", h, m
        )
    } else if h > 0 {
        tf!(
            "{} ч", "{} hr",
            ja: "{} 時間", pt: "{} h", zh: "{} 小时", es: "{} h", de: "{} Std.",
            fr: "{} h", tr: "{} sa", tw: "{} 小時", ko: "{}시간", uk: "{} год", h
        )
    } else {
        tf!(
            "{} мин", "{} min",
            ja: "{} 分", pt: "{} min", zh: "{} 分钟", es: "{} min", de: "{} Min.",
            fr: "{} min", tr: "{} dk", tw: "{} 分鐘", ko: "{}분", uk: "{} хв", m
        )
    }
}

pub fn left_until(cd: &str, name: &str) -> String {
    tf!(
        "{0} до {1}", "{0} left until {1}",
        ja: "{1} まであと {0}", pt: "faltam {0} para {1}", zh: "距离{1}还有 {0}", es: "faltan {0} para {1}",
        de: "{0} bis {1}", fr: "{0} avant {1}", tr: "{1} için {0} kaldı", tw: "距離{1}還有 {0}",
        ko: "{1}까지 {0} 남음", uk: "залишилось {0} до {1}", cd, name
    )
}

pub fn fmt_short(h: f64, h24: bool) -> String {
    let total = ((h.rem_euclid(24.0) * 60.0).round() as u32) % (24 * 60);
    let (hh, mm) = (total / 60, total % 60);
    if h24 {
        format!("{hh:02}:{mm:02}")
    } else {
        let h12 = hh % 12;
        format!("{}:{mm:02}", if h12 == 0 { 12 } else { h12 })
    }
}

pub fn hijri_short(year: i32, month: i32, day: i32) -> String {
    let h = hijri::from_gregorian(year, month, day);
    format!("{} {}", h.day, hijri::month_name(h.month))
}

/// Font size that keeps `text` on one line inside `width` DIP, capped at `max_dip`.
pub fn fit_dip(text: &str, width: f32, max_dip: f32) -> f32 {
    let n = text.chars().count().max(1) as f32;
    (width / (n * 0.52)).clamp(10.5, max_dip)
}

fn capitalize_place(place: &str) -> String {
    let mut out = String::with_capacity(place.len());
    let mut new_word = true;
    for ch in place.chars() {
        if ch.is_whitespace() || ch == '-' {
            new_word = true;
            out.push(ch);
        } else if new_word && ch.is_alphabetic() {
            out.extend(ch.to_uppercase());
            new_word = false;
        } else {
            out.push(ch);
            if ch.is_alphanumeric() {
                new_word = false;
            }
        }
    }
    out
}

/// Saved city name when the user has one, otherwise compact coordinates.
pub fn location_label(place: &str, lat: f64, lon: f64) -> String {
    let place = place.trim();
    if !place.is_empty() {
        return capitalize_place(place);
    }
    format!("{lat:.2}°, {lon:.2}°")
}

fn progress_inner(times: &[f64; 6], next: usize, secs: u32) -> f32 {
    let (next_h, prev_h) = if next == 0 { (times[0], times[5] - 24.0) } else { (times[next], times[next - 1]) };
    let span = ((next_h - prev_h) * 3600.0).max(1.0);
    let elapsed = (span - secs as f64).clamp(0.0, span);
    (elapsed / span) as f32
}

/// Fraction elapsed between the previous prayer and the next one.
pub fn progress(times: &[f64; 6], next: usize, secs: u32) -> f32 {
    progress_inner(times, next, secs)
}

/// Index in the compact five-prayer bar of the window currently in progress.
pub fn active_small(next: usize) -> usize {
    match next {
        3 => 1,
        4 => 2,
        5 => 3,
        0 => 4,
        _ => 0,
    }
}

/// Normalised position of hour `h` between Fajr and Isha.
pub fn day_pos(times: &[f64; 6], h: f64) -> f32 {
    let span = (times[5] - times[0]).max(0.001);
    ((h - times[0]) / span).clamp(0.0, 1.0) as f32
}

/// Smooth bell-shaped solar height: zero at the endpoints, one at solar noon, flat at both ends.
pub fn arc_height(pos: f32, noon_pos: f32) -> f32 {
    let p = pos.clamp(0.0, 1.0);
    let n = noon_pos.clamp(0.15, 0.85);
    let t = if p <= n { p / n } else { (1.0 - p) / (1.0 - n) };
    0.5 * (1.0 - (std::f32::consts::PI * t.clamp(0.0, 1.0)).cos())
}

/// Progress through the night after Isha and before Fajr: 0 at Isha, 1 at the next Fajr.
pub fn night_progress(times: &[f64; 6], now_h: f64) -> Option<f32> {
    if now_h >= times[0] && now_h <= times[5] {
        return None;
    }
    let span = (24.0 - times[5] + times[0]).max(0.001);
    let elapsed = if now_h > times[5] { now_h - times[5] } else { now_h + 24.0 - times[5] };
    Some((elapsed / span).clamp(0.0, 1.0) as f32)
}

/// Evenly distributed centers of the five solar-axis labels, each inside its own column across `[x0, x0 + w]`.
pub fn axis_label_xs(x0: f32, w: f32) -> [f32; 5] {
    let mut xs = [0.0f32; 5];
    for (i, x) in xs.iter_mut().enumerate() {
        *x = x0 + w * (i as f32 + 0.5) / 5.0;
    }
    xs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_and_sentence_format() {
        assert_eq!(countdown(7028), "1 ч, 57 мин");
        assert_eq!(countdown(3540), "59 мин");
        assert_eq!(countdown(3600), "1 ч");
        assert_eq!(left_until("1 ч, 57 мин", names()[4]), "1 ч, 57 мин до Магриб");
        assert_eq!(codes().len(), 6);
    }

    #[test]
    fn short_times_respect_clock_setting() {
        let maghrib = 18.0 + 58.0 / 60.0;
        assert_eq!(fmt_short(maghrib, true), "18:58");
        assert_eq!(fmt_short(maghrib, false), "6:58");
        assert_eq!(fmt_short(0.0, false), "12:00");
        assert_eq!(fmt_short(12.0, true), "12:00");
    }

    #[test]
    fn progress_window_and_mode_mapping() {
        let times = [5.0, 6.0, 12.0, 15.0, 18.0, 20.0];
        assert!((progress(&times, 4, 5400) - 0.5).abs() < 1e-5);
        assert!((progress(&times, 0, 21600) - (1.0 / 3.0)).abs() < 1e-4);
        assert_eq!((active_small(0), active_small(1), active_small(2)), (4, 0, 0));
        assert_eq!((active_small(3), active_small(4), active_small(5)), (1, 2, 3));
        assert_eq!(hijri_short(2026, 12, 26), "16 Rajab");
    }

    #[test]
    fn solar_arc_peaks_at_noon() {
        let times = [5.0, 6.0, 12.0, 15.0, 18.0, 20.0];
        let noon = day_pos(&times, times[2]);
        assert!((noon - 7.0 / 15.0).abs() < 1e-5);
        assert!(arc_height(0.0, noon) < 0.01);
        assert!((arc_height(noon, noon) - 1.0).abs() < 1e-5);
        assert!(arc_height(1.0, noon) < 0.01);
        assert!(arc_height(noon * 0.5, noon) < arc_height(noon * 0.85, noon));
        assert_eq!(night_progress(&times, 12.0), None);
        assert_eq!(night_progress(&times, 5.0), None);
        let after_isha = night_progress(&times, 22.0).unwrap();
        assert!((after_isha - 2.0 / 9.0).abs() < 1e-5);
        let before_fajr = night_progress(&times, 2.0).unwrap();
        assert!((before_fajr - 6.0 / 9.0).abs() < 1e-5);
        assert!(before_fajr > after_isha);
        let xs = axis_label_xs(146.0, 112.0);
        assert!(xs[0] >= 146.0 && xs[4] <= 258.0);
        assert!(xs.windows(2).all(|w| w[1] - w[0] >= 22.3));
    }

    #[test]
    fn location_prefers_city_then_coords() {
        assert_eq!(location_label("  Kazan  ", 55.75, 37.62), "Kazan");
        assert_eq!(location_label("  jeddah  ", 21.42, 39.82), "Jeddah");
        assert_eq!(location_label("new york", 40.71, -74.0), "New York");
        assert_eq!(location_label("   ", 55.75, 37.62), "55.75°, 37.62°");
    }

    #[test]
    fn long_text_shrinks_only_when_needed() {
        assert_eq!(fit_dip("1 hr", 116.0, 18.2), 18.2);
        assert!(fit_dip("1 Std., 57 Min.", 116.0, 18.2) < 16.0);
        assert!(fit_dip("1 hr, 57 min left until Maghrib", 212.0, 14.8) < 14.8);
    }
}
