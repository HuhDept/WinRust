//! Pure Weather texts, unit conversions and clock formatting for every card size.

use windows_sys::Win32::Foundation::SYSTEMTIME;
use winrust_common::widgets::Units;
use winrust_common::t;
use super::timefmt;
use super::weather_parse::{convert, ClockTime, DayForecast, Now};

/// Font size that keeps `text` on one line inside `width` DIP, capped at `max_dip`.
pub fn fit_dip(text: &str, width: f32, max_dip: f32) -> f32 {
    let n = text.chars().count().max(1) as f32;
    (width / (n * 0.56)).clamp(10.5, max_dip)
}

pub fn capitalize_place(place: &str) -> String {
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

pub fn city_name(place: &str) -> String {
    let place = place.trim();
    if place.is_empty() { "—".to_string() } else { capitalize_place(place) }
}

pub fn desc(code: u8) -> &'static str {
    match code {
        0 => t!("Ясно", "Clear", tw: "晴朗"),
        1 => t!("Почти ясно", "Mostly clear", tw: "大致晴朗"),
        2 => t!("Переменная облачность", "Partly cloudy", tw: "局部多雲"),
        3 => t!("Пасмурно", "Overcast", tw: "陰天"),
        45 | 48 => t!("Туман", "Fog", tw: "有霧"),
        51..=57 => t!("Морось", "Drizzle", tw: "毛毛雨"),
        61..=67 => t!("Дождь", "Rain", tw: "雨"),
        71..=77 => t!("Снег", "Snow", tw: "雪"),
        80..=82 => t!("Ливни", "Showers", tw: "陣雨"),
        85 | 86 => t!("Снегопад", "Snow showers", tw: "陣雪"),
        95..=99 => t!("Гроза", "Thunderstorm", tw: "雷雨"),
        _ => t!("Облачно", "Cloudy", tw: "多雲"),
    }
}

pub fn temp(c: f64, units: Units) -> String {
    let v = convert(c, units).round();
    let v = if v == 0.0 { 0.0 } else { v };
    format!("{}°", v as i64)
}

pub fn temp_unit(c: f64, units: Units) -> String {
    format!("{}{}", temp(c, units), match units { Units::Celsius => "C", Units::Fahrenheit => "F" })
}

pub fn feels_word() -> &'static str {
    t!("Ощущается", "Feels", ja: "体感", pt: "Sensação", zh: "体感", es: "Sensación", de: "Gefühlt", fr: "Ressenti", tr: "Hissedilen", tw: "體感", ko: "체감", uk: "Відчувається")
}

fn updated_word() -> &'static str {
    t!("Обновлено", "Updated", ja: "更新", pt: "Atualizado", zh: "已更新", es: "Actualizado", de: "Aktualisiert", fr: "Mis à jour", tr: "Güncellendi", tw: "已更新", ko: "업데이트됨", uk: "Оновлено")
}

fn offline_word() -> &'static str {
    t!("Офлайн", "Offline", ja: "オフライン", pt: "Offline", zh: "离线", es: "Sin conexión", de: "Offline", fr: "Hors ligne", tr: "Çevrimdışı", tw: "離線", ko: "오프라인", uk: "Офлайн")
}

fn hum_word() -> &'static str {
    t!("Влажн.", "Hum", ja: "湿度", pt: "Umid.", zh: "湿度", es: "Humed.", de: "Feuchte", fr: "Hum.", tr: "Nem", tw: "濕度", ko: "습도", uk: "Волог.")
}

fn wind_word() -> &'static str {
    t!("Ветер", "Wind", ja: "風", pt: "Vento", zh: "风", es: "Viento", de: "Wind", fr: "Vent", tr: "Rüzgar", tw: "風", ko: "바람", uk: "Вітер")
}

fn uv_word() -> &'static str {
    t!("УФ", "UV", ja: "UV", pt: "UV", zh: "UV", es: "UV", de: "UV", fr: "UV", tr: "UV", tw: "UV", ko: "UV", uk: "УФ")
}

fn rain_word() -> &'static str {
    t!("Дождь", "Rain", ja: "雨", pt: "Chuva", zh: "降雨", es: "Lluvia", de: "Regen", fr: "Pluie", tr: "Yağmur", tw: "雨", ko: "비", uk: "Дощ")
}

fn sun_word() -> &'static str {
    t!("Солнце", "Sun", ja: "太陽", pt: "Sol", zh: "太阳", es: "Sol", de: "Sonne", fr: "Soleil", tr: "Güneş", tw: "太陽", ko: "해", uk: "Сонце")
}

/// A SYSTEMTIME with just enough date for Windows' time formatter.
fn clock_st(t: ClockTime) -> SYSTEMTIME {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    st.wYear = 2000;
    st.wMonth = 1;
    st.wDay = 1;
    st.wHour = (t.hour % 24) as u16;
    st.wMinute = (t.minute % 60) as u16;
    st
}

pub fn clock_text(t: ClockTime, h24: bool) -> String {
    timefmt::fmt_time_in(&clock_st(t), h24)
}

pub fn minute_text(min: u16, h24: bool) -> String {
    let min = min % (24 * 60);
    clock_text(ClockTime { hour: (min / 60) as u8, minute: (min % 60) as u8 }, h24)
}

pub fn hour_label(hour: u8, h24: bool) -> String {
    let h = hour % 24;
    if h24 {
        return format!("{h:02}");
    }
    let (main, mark) = timefmt::fmt_time_split(&clock_st(ClockTime { hour: h, minute: 0 }), false);
    let base = main.split(':').next().unwrap_or(&main);
    if mark.is_empty() { base.to_string() } else { format!("{base} {mark}") }
}

pub fn stamp(updated: Option<ClockTime>, offline: bool, h24: bool) -> String {
    match (updated, offline) {
        (Some(t), true) => format!("{} · {}", offline_word(), clock_text(t, h24)),
        (Some(t), false) => format!("{} · {}", updated_word(), clock_text(t, h24)),
        (None, true) => offline_word().to_string(),
        (None, false) => String::new(),
    }
}

pub fn short_stamp(updated: Option<ClockTime>, offline: bool, h24: bool) -> String {
    if offline {
        return offline_word().to_string();
    }
    updated.map_or_else(String::new, |t| clock_text(t, h24))
}

pub fn now_minute(d: &Now) -> u16 {
    d.cur_min.unwrap_or_else(|| {
        let now = ClockTime::now();
        now.hour as u16 * 60 + now.minute as u16
    })
}

pub fn sun_event(day: Option<&DayForecast>, now_min: u16, h24: bool) -> String {
    let Some(day) = day else { return "↑--:--".to_string() };
    let Some(rise) = day.sunrise_min else { return "↑--:--".to_string() };
    if now_min < rise {
        return format!("↑{}", minute_text(rise, h24));
    }
    match day.sunset_min {
        Some(set) => format!("↓{}", minute_text(set, h24)),
        None => format!("↑{}", minute_text(rise, h24)),
    }
}

fn wind_value(kmh: f64, units: Units) -> f64 {
    match units {
        Units::Celsius => kmh,
        Units::Fahrenheit => kmh * 0.621_371,
    }
}

/// The five info-strip columns as (label, value) pairs for the two-line large layout.
pub fn metric_pairs(d: &Now, units: Units, h24: bool, now_min: u16) -> [(String, String); 5] {
    [
        (hum_word().to_string(), format!("{:.0}%", d.humidity)),
        (wind_word().to_string(), format!("{:.0}", wind_value(d.wind_kmh, units))),
        (uv_word().to_string(), format!("{:.0}", d.uv_index.round())),
        (rain_word().to_string(), format!("{:.0}%", d.precip_prob)),
        (sun_word().to_string(), sun_event(d.days.first(), now_min, h24)),
    ]
}

/// Compact wide-card summary: humidity and wind with units on one line.
pub fn short_metrics(d: &Now, units: Units) -> String {
    let unit = match units {
        Units::Celsius => "km/h",
        Units::Fahrenheit => "mph",
    };
    format!("{:.0}% · {:.0} {unit}", d.humidity, wind_value(d.wind_kmh, units))
}

/// The five equal-width info-strip columns used by compact/test callers.
#[cfg(test)]
pub fn metrics(d: &Now, units: Units, h24: bool, now_min: u16) -> [String; 5] {
    let p = metric_pairs(d, units, h24, now_min);
    [
        format!("{} {}", p[0].0, p[0].1),
        format!("{} {}", p[1].0, p[1].1),
        format!("{} {}", p[2].0, p[2].1),
        format!("{} {}", p[3].0, p[3].1),
        p[4].1.clone(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::widgets::Units;

    fn day(rise: u16, set: u16) -> DayForecast {
        DayForecast { max_c: 10.0, min_c: 0.0, code: 0, weekday: 0, sunrise_min: Some(rise), sunset_min: Some(set) }
    }

    #[test]
    fn capitalizes_place_cleanly() {
        assert_eq!(capitalize_place("new york"), "New York");
        assert_eq!(capitalize_place("são paulo"), "São Paulo");
        assert_eq!(capitalize_place(" saint-denis "), " Saint-Denis ");
        assert_eq!(city_name("  moscow  "), "Moscow");
        assert_eq!(city_name("   "), "—");
    }

    #[test]
    fn formats_temperature_units_and_wind() {
        assert_eq!(temp(-0.2, Units::Celsius), "0°");
        assert_eq!(temp(0.0, Units::Fahrenheit), "32°");
        assert_eq!(temp_unit(-5.2, Units::Celsius), "-5°C");
        assert_eq!(temp_unit(0.0, Units::Fahrenheit), "32°F");
    }

    #[test]
    fn clock_hour_and_sun_labels_follow_clock_setting() {
        assert_eq!(clock_text(ClockTime { hour: 14, minute: 5 }, true), "14:05");
        assert_eq!(hour_label(15, true), "15");
        assert_eq!(hour_label(0, true), "00");
        assert!(hour_label(15, false).starts_with("3 "));
        let d = day(8 * 60 + 52, 16 * 60 + 40);
        assert_eq!(sun_event(Some(&d), 7 * 60, true), "↑08:52");
        assert_eq!(sun_event(Some(&d), 12 * 60, true), "↓16:40");
        assert_eq!(sun_event(None, 12 * 60, true), "↑--:--");
        let legacy = DayForecast { sunrise_min: None, sunset_min: None, ..d };
        assert_eq!(sun_event(Some(&legacy), 12 * 60, true), "↑--:--");
    }

    #[test]
    fn stamp_and_metrics_keep_compact_labels() {
        let t = ClockTime { hour: 9, minute: 7 };
        let offline = stamp(Some(t), true, true);
        assert!(offline.starts_with(offline_word()) && offline.ends_with("09:07"));
        let updated = stamp(Some(t), false, true);
        assert!(updated.starts_with(updated_word()) && updated.ends_with("09:07"));
        assert_eq!(short_stamp(Some(t), true, true), offline_word());
        assert_eq!(short_stamp(Some(t), false, true), "09:07");
        assert_eq!(short_stamp(None, false, true), "");
        let mut now = super::Now {
            temp_c: 5.0, feels_c: 3.0, humidity: 82.0, wind_kmh: 10.0, uv_index: 4.6, precip_prob: 35.0,
            code: 0, is_day: true, tmax_c: 10.0, tmin_c: 0.0, cur_min: Some(12 * 60),
            hourly: Vec::new(), days: vec![day(8 * 60 + 52, 16 * 60 + 40)],
        };
        let m = metrics(&now, Units::Celsius, true, now_minute(&now));
        assert!(m[0].ends_with("82%"));
        assert!(m[1].ends_with(" 10"));
        assert!(m[2].ends_with(" 5"));
        assert!(m[3].ends_with("35%"));
        assert_eq!(m[4], "↓16:40");
        now.cur_min = Some(6 * 60);
        let m = metrics(&now, Units::Fahrenheit, true, now_minute(&now));
        assert!(m[1].ends_with(" 6"));
        assert_eq!(m[4], "↑08:52");
    }
}
