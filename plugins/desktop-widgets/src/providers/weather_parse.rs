//! Open-Meteo data model, URL builders and pure JSON parsing (current, next 6 hours, 5-day min/max and codes).

use winrust_common::widgets::Units;
use super::timefmt;

#[derive(Clone, Debug, PartialEq)]
pub struct HourPoint {
    pub hour: u8,
    pub temp_c: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayForecast {
    pub max_c: f64,
    pub min_c: f64,
    /// WMO weather code for the day; 0 when an older response omitted it.
    pub code: u8,
    /// 0 = Monday .. 6 = Sunday.
    pub weekday: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub temp_c: f64,
    pub feels_c: f64,
    pub humidity: f64,
    pub wind_kmh: f64,
    pub code: u8,
    pub is_day: bool,
    pub tmax_c: f64,
    pub tmin_c: f64,
    pub hourly: Vec<HourPoint>,
    pub days: Vec<DayForecast>,
}

#[derive(Clone, Default)]
pub struct Snap {
    pub data: Option<Now>,
    pub loading: bool,
    pub error: bool,
    /// Wall-clock time the shown data was fetched (unix seconds), 0 when never.
    pub fetched: u64,
}

fn pct(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn geocode_url(location: &str) -> String {
    format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json", pct(location.trim()))
}

pub fn forecast_url(lat: f64, lon: f64) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m&hourly=temperature_2m&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=5"
    )
}

/// The `{...}` or `[...]` value that follows `"key":`.
fn container<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let i = s.find(&pat)? + pat.len();
    let r = s[i..].trim_start().strip_prefix(':')?.trim_start();
    let (open, close) = match r.as_bytes().first()? {
        b'{' => ('{', '}'),
        b'[' => ('[', ']'),
        _ => return None,
    };
    let end = r.find(close)?;
    Some(&r[open.len_utf8()..end])
}

fn json_string(s: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":");
    let i = s.find(&pat)? + pat.len();
    let r = s[i..].trim_start().strip_prefix('"')?;
    Some(r.split('"').next().unwrap_or("").to_string())
}

/// First numeric value of `"key": ...` inside `s` (skips keys whose value is a string or container).
fn number(s: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\"");
    let mut from = 0;
    while let Some(i) = s[from..].find(&pat) {
        let start = from + i + pat.len();
        from = start;
        let r = s[start..].trim_start();
        let Some(r) = r.strip_prefix(':') else { continue };
        let r = r.trim_start();
        let tok: String = r.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')).collect();
        if let Ok(v) = tok.parse::<f64>() {
            if v.is_finite() {
                return Some(v);
            }
        }
    }
    None
}

fn numbers_in(body: &str) -> Vec<Option<f64>> {
    body.split(',')
        .map(|p| p.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect()
}

fn strings_in(body: &str) -> Vec<String> {
    body.split(',')
        .map(|p| p.trim().trim_matches('"').to_string())
        .collect()
}

fn array_numbers(s: &str, key: &str) -> Vec<Option<f64>> {
    container(s, key).map(numbers_in).unwrap_or_default()
}

fn parse_date_weekday(date: &str) -> Option<u32> {
    let mut it = date.split('-');
    let y = it.next()?.parse::<i32>().ok()?;
    let m = it.next()?.parse::<i32>().ok()?;
    let d = it.next()?.parse::<i32>().ok()?;
    Some(timefmt::weekday(y, m, d))
}

pub fn parse_geo(text: &str) -> Option<(f64, f64)> {
    let (lat, lon) = (number(text, "latitude")?, number(text, "longitude")?);
    if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) && (lat != 0.0 || lon != 0.0) { Some((lat, lon)) } else { None }
}

pub fn parse_forecast(text: &str) -> Option<Now> {
    let cur = container(text, "current")?;
    let temp = number(cur, "temperature_2m")?;
    let code = number(cur, "weather_code").unwrap_or(0.0).clamp(0.0, 99.0) as u8;
    let daily = container(text, "daily").unwrap_or("");
    let dmax = array_numbers(daily, "temperature_2m_max");
    let dmin = array_numbers(daily, "temperature_2m_min");
    let dcode = array_numbers(daily, "weather_code");
    let dtimes = container(daily, "time").map(strings_in).unwrap_or_default();
    let count = dmax.len().max(dmin.len()).max(dtimes.len()).min(5);
    let days: Vec<DayForecast> = (0..count)
        .map(|i| DayForecast {
            max_c: dmax.get(i).and_then(|v| *v).unwrap_or(temp),
            min_c: dmin.get(i).and_then(|v| *v).unwrap_or(temp),
            code: dcode.get(i).and_then(|v| *v).map(|v| v.clamp(0.0, 99.0) as u8).unwrap_or(0),
            weekday: dtimes.get(i).and_then(|s| parse_date_weekday(s)).unwrap_or(0),
        })
        .collect();
    let hourly = container(text, "hourly").unwrap_or("");
    let htimes = container(hourly, "time").map(strings_in).unwrap_or_default();
    let htemps = array_numbers(hourly, "temperature_2m");
    let cur_time = json_string(cur, "time").unwrap_or_default();
    let key13 = |s: &str| s.get(..13).unwrap_or(s).to_string();
    let start = htimes.iter().position(|t| key13(t) >= key13(&cur_time)).unwrap_or(0);
    let mut hours: Vec<HourPoint> = Vec::new();
    for i in start..htimes.len().min(start + 6) {
        let Some(Some(t)) = htemps.get(i) else { continue };
        let hour = htimes[i].get(11..13).and_then(|h| h.parse::<u8>().ok()).unwrap_or(0);
        hours.push(HourPoint { hour, temp_c: *t });
    }
    Some(Now {
        temp_c: temp,
        feels_c: number(cur, "apparent_temperature").unwrap_or(temp),
        humidity: number(cur, "relative_humidity_2m").unwrap_or(0.0).clamp(0.0, 100.0),
        wind_kmh: number(cur, "wind_speed_10m").unwrap_or(0.0).max(0.0),
        code,
        is_day: number(cur, "is_day").unwrap_or(1.0) != 0.0,
        tmax_c: days.first().map(|d| d.max_c).unwrap_or(temp),
        tmin_c: days.first().map(|d| d.min_c).unwrap_or(temp),
        hourly: hours,
        days,
    })
}

/// Converts a Celsius value for display in `units`.
pub fn convert(c: f64, units: Units) -> f64 {
    match units {
        Units::Celsius => c,
        Units::Fahrenheit => c * 9.0 / 5.0 + 32.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORECAST: &str = r#"{"latitude":55.75,"longitude":37.62,"utc_offset_seconds":10800,"timezone":"Europe/Moscow",
"current":{"time":"2026-12-25T12:00","temperature_2m":-5.2,"relative_humidity_2m":82,"apparent_temperature":-9.1,"is_day":1,"weather_code":3,"wind_speed_10m":12.4},
"hourly":{"time":["2026-12-25T10:00","2026-12-25T11:00","2026-12-25T12:00","2026-12-25T13:00","2026-12-25T14:00","2026-12-25T15:00","2026-12-25T16:00","2026-12-25T17:00"],"temperature_2m":[-7.0,-6.1,-5.2,-4.8,-4.0,-3.2,-2.9,-3.1]},
"daily":{"time":["2026-12-25","2026-12-26","2026-12-27","2026-12-28","2026-12-29"],"weather_code":[3,71,0,45,95],"temperature_2m_max":[-2.1,-1.0,-3.5,-4.0,-2.5],"temperature_2m_min":[-8.4,-9.0,-11.2,-10.0,-7.5]}}"#;

    const LEGACY_FORECAST: &str = r#"{"current":{"time":"2026-12-25T12:00","temperature_2m":-5.2,"weather_code":3},
"hourly":{"time":[],"temperature_2m":[]},
"daily":{"time":["2026-12-25","2026-12-26","2026-12-27"],"temperature_2m_max":[-2.1,-1.0,-3.5],"temperature_2m_min":[-8.4,-9.0,-11.2]}}"#;

    const GEO: &str = r#"{"results":[{"id":524901,"name":"Moscow","latitude":55.75222,"longitude":37.61556}],"generationtime_ms":0.6}"#;

    #[test]
    fn parses_open_meteo_responses() {
        assert_eq!(parse_geo(GEO), Some((55.75222, 37.61556)));
        assert_eq!(parse_geo(r#"{"generationtime_ms":0.5}"#), None);
        assert_eq!(parse_geo(r#"{"results":[{"latitude":0,"longitude":0}]}"#), None);
        let n = parse_forecast(FORECAST).unwrap();
        assert_eq!((n.temp_c, n.feels_c, n.humidity, n.wind_kmh), (-5.2, -9.1, 82.0, 12.4));
        assert_eq!((n.code, n.is_day, n.tmax_c, n.tmin_c), (3, true, -2.1, -8.4));
        assert_eq!(n.hourly.len(), 6);
        assert_eq!((n.hourly[0].hour, n.hourly[0].temp_c, n.hourly[5].hour), (12, -5.2, 17));
        assert_eq!(n.days.len(), 5);
        assert_eq!((n.days[1].max_c, n.days[2].min_c, n.days[0].weekday), (-1.0, -11.2, 4));
        assert_eq!(n.days.iter().map(|d| d.code).collect::<Vec<_>>(), vec![3, 71, 0, 45, 95]);
        let legacy = parse_forecast(LEGACY_FORECAST).unwrap();
        assert_eq!(legacy.days.len(), 3);
        assert!(legacy.days.iter().all(|d| d.code == 0));
        assert_eq!(parse_forecast("{}"), None);
        assert_eq!(parse_forecast(r#"{"current":{"temperature_2m":"x"}}"#), None);
    }

    #[test]
    fn builds_encoded_urls_and_converts_units() {
        assert_eq!(pct("São Paulo"), "S%C3%A3o%20Paulo");
        assert!(geocode_url("New York").ends_with("name=New%20York&count=1&language=en&format=json"));
        let u = forecast_url(55.7522, 37.6156);
        assert!(u.contains("latitude=55.7522&longitude=37.6156") && u.contains("forecast_days=5") && u.contains("hourly=temperature_2m"));
        assert!(u.contains("daily=weather_code,temperature_2m_max,temperature_2m_min"));
        assert_eq!(convert(0.0, Units::Fahrenheit), 32.0);
        assert_eq!(convert(100.0, Units::Celsius), 100.0);
    }
}
