//! Open-Meteo data model, URL builders and pure JSON parsing (current conditions, next 6 hours,
//! 5-day min/max with sunrise/sunset, and backward-compatible defaults for older responses).

use winrust_common::widgets::Units;
use super::timefmt;

#[derive(Clone, Debug, PartialEq)]
pub struct HourPoint {
    pub hour: u8,
    pub temp_c: f64,
    pub code: u8,
    pub is_day: bool,
    pub uv_index: f64,
    pub precip_prob: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayForecast {
    pub max_c: f64,
    pub min_c: f64,
    /// WMO weather code for the day; 0 when an older response omitted it.
    pub code: u8,
    /// 0 = Monday .. 6 = Sunday.
    pub weekday: u32,
    /// Local sunrise/sunset minutes from midnight when the response included them.
    pub sunrise_min: Option<u16>,
    pub sunset_min: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ClockTime {
    pub hour: u8,
    pub minute: u8,
}

impl ClockTime {
    pub fn now() -> Self {
        let st = timefmt::now();
        ClockTime { hour: (st.wHour % 24) as u8, minute: (st.wMinute % 60) as u8 }
    }

    pub fn parse_hm(s: &str) -> Option<Self> {
        let mut it = s.trim().split(':');
        let hour: u8 = it.next()?.parse().ok()?;
        let minute: u8 = it.next()?.parse().ok()?;
        if hour < 24 && minute < 60 { Some(ClockTime { hour, minute }) } else { None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub temp_c: f64,
    pub feels_c: f64,
    pub humidity: f64,
    pub wind_kmh: f64,
    pub uv_index: f64,
    pub precip_prob: f64,
    pub code: u8,
    pub is_day: bool,
    pub tmax_c: f64,
    pub tmin_c: f64,
    /// Local current time from the response, for choosing sunrise or sunset.
    pub cur_min: Option<u16>,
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
    /// Local `HH:MM` when the last live fetch succeeded.
    pub updated: Option<ClockTime>,
    /// Whether the card is showing a cached snapshot while the network is unavailable.
    pub offline: bool,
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
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m,uv_index&hourly=temperature_2m,weather_code,is_day,uv_index,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset&timezone=auto&forecast_days=5"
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

/// Minutes from midnight for an ISO local timestamp (`YYYY-MM-DDTHH:MM`) or `HH:MM`.
fn minute_of_day(s: &str) -> Option<u16> {
    let time = s.rsplit_once('T').map_or(s, |(_, t)| t);
    let mut it = time.split(':');
    let h: u16 = it.next()?.parse().ok()?;
    let m: u16 = it.next()?.parse().ok()?;
    if h < 24 && m < 60 { Some(h * 60 + m) } else { None }
}

pub fn parse_geo(text: &str) -> Option<(f64, f64)> {
    let (lat, lon) = (number(text, "latitude")?, number(text, "longitude")?);
    if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) && (lat != 0.0 || lon != 0.0) { Some((lat, lon)) } else { None }
}

pub fn parse_forecast(text: &str) -> Option<Now> {
    let cur = container(text, "current")?;
    let temp = number(cur, "temperature_2m")?;
    let code = number(cur, "weather_code").unwrap_or(0.0).clamp(0.0, 99.0) as u8;
    let is_day = number(cur, "is_day").unwrap_or(1.0) != 0.0;
    let daily = container(text, "daily").unwrap_or("");
    let dmax = array_numbers(daily, "temperature_2m_max");
    let dmin = array_numbers(daily, "temperature_2m_min");
    let dcode = array_numbers(daily, "weather_code");
    let dtimes = container(daily, "time").map(strings_in).unwrap_or_default();
    let dsunrise = container(daily, "sunrise").map(strings_in).unwrap_or_default();
    let dsunset = container(daily, "sunset").map(strings_in).unwrap_or_default();
    let count = dmax.len().max(dmin.len()).max(dtimes.len()).min(5);
    let days: Vec<DayForecast> = (0..count)
        .map(|i| DayForecast {
            max_c: dmax.get(i).and_then(|v| *v).unwrap_or(temp),
            min_c: dmin.get(i).and_then(|v| *v).unwrap_or(temp),
            code: dcode.get(i).and_then(|v| *v).map(|v| v.clamp(0.0, 99.0) as u8).unwrap_or(0),
            weekday: dtimes.get(i).and_then(|s| parse_date_weekday(s)).unwrap_or(0),
            sunrise_min: dsunrise.get(i).and_then(|s| minute_of_day(s)),
            sunset_min: dsunset.get(i).and_then(|s| minute_of_day(s)),
        })
        .collect();
    let hourly = container(text, "hourly").unwrap_or("");
    let htimes = container(hourly, "time").map(strings_in).unwrap_or_default();
    let htemps = array_numbers(hourly, "temperature_2m");
    let hcode = array_numbers(hourly, "weather_code");
    let hday = array_numbers(hourly, "is_day");
    let huv = array_numbers(hourly, "uv_index");
    let hprecip = array_numbers(hourly, "precipitation_probability");
    let cur_time = json_string(cur, "time").unwrap_or_default();
    let key13 = |s: &str| s.get(..13).unwrap_or(s).to_string();
    let start = htimes.iter().position(|t| key13(t) >= key13(&cur_time)).unwrap_or(0);
    let mut hours: Vec<HourPoint> = Vec::new();
    for i in start..htimes.len().min(start + 6) {
        let Some(Some(t)) = htemps.get(i) else { continue };
        let hour = htimes[i].get(11..13).and_then(|h| h.parse::<u8>().ok()).unwrap_or(0);
        let hc = hcode.get(i).and_then(|v| *v).map(|v| v.clamp(0.0, 99.0) as u8).unwrap_or(code);
        let hd = hday.get(i).and_then(|v| *v).map(|v| v != 0.0).unwrap_or(is_day);
        let uv = huv.get(i).and_then(|v| *v).unwrap_or(0.0).max(0.0);
        let precip = hprecip.get(i).and_then(|v| *v).unwrap_or(0.0).clamp(0.0, 100.0);
        hours.push(HourPoint { hour, temp_c: *t, code: hc, is_day: hd, uv_index: uv, precip_prob: precip });
    }
    let uv_index = number(cur, "uv_index")
        .unwrap_or_else(|| huv.get(start).and_then(|v| *v).unwrap_or(0.0))
        .max(0.0);
    let precip_prob = hprecip.get(start).and_then(|v| *v).unwrap_or_else(|| {
        (start..htimes.len().min(start + 6))
            .filter_map(|i| hprecip.get(i).and_then(|v| *v))
            .fold(0.0, f64::max)
    }).clamp(0.0, 100.0);
    Some(Now {
        temp_c: temp,
        feels_c: number(cur, "apparent_temperature").unwrap_or(temp),
        humidity: number(cur, "relative_humidity_2m").unwrap_or(0.0).clamp(0.0, 100.0),
        wind_kmh: number(cur, "wind_speed_10m").unwrap_or(0.0).max(0.0),
        uv_index,
        precip_prob,
        code,
        is_day,
        tmax_c: days.first().map(|d| d.max_c).unwrap_or(temp),
        tmin_c: days.first().map(|d| d.min_c).unwrap_or(temp),
        cur_min: minute_of_day(&cur_time),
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
"current":{"time":"2026-12-25T12:00","temperature_2m":-5.2,"relative_humidity_2m":82,"apparent_temperature":-9.1,"is_day":1,"weather_code":3,"wind_speed_10m":12.4,"uv_index":4.6},
"hourly":{"time":["2026-12-25T10:00","2026-12-25T11:00","2026-12-25T12:00","2026-12-25T13:00","2026-12-25T14:00","2026-12-25T15:00","2026-12-25T16:00","2026-12-25T17:00"],"temperature_2m":[-7.0,-6.1,-5.2,-4.8,-4.0,-3.2,-2.9,-3.1],"weather_code":[3,3,3,2,1,0,0,0],"is_day":[1,1,1,1,1,1,0,0],"uv_index":[4.2,4.5,4.6,4.0,2.1,0.5,0,0],"precipitation_probability":[10,20,35,30,15,5,0,0]},
"daily":{"time":["2026-12-25","2026-12-26","2026-12-27","2026-12-28","2026-12-29"],"weather_code":[3,71,0,45,95],"temperature_2m_max":[-2.1,-1.0,-3.5,-4.0,-2.5],"temperature_2m_min":[-8.4,-9.0,-11.2,-10.0,-7.5],"sunrise":["2026-12-25T08:52","2026-12-26T08:53","2026-12-27T08:54","2026-12-28T08:55","2026-12-29T08:56"],"sunset":["2026-12-25T16:40","2026-12-26T16:41","2026-12-27T16:42","2026-12-28T16:43","2026-12-29T16:44"]}}"#;

    const LEGACY_FORECAST: &str = r#"{"current":{"time":"2026-12-25T12:00","temperature_2m":-5.2,"weather_code":3},
"hourly":{"time":["2026-12-25T12:00","2026-12-25T13:00"],"temperature_2m":[-5.2,-4.8]},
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
        assert_eq!((n.uv_index, n.precip_prob, n.cur_min), (4.6, 35.0, Some(720)));
        assert_eq!(n.hourly.len(), 6);
        assert_eq!((n.hourly[0].hour, n.hourly[0].temp_c, n.hourly[5].hour), (12, -5.2, 17));
        assert_eq!((n.hourly[0].code, n.hourly[0].is_day, n.hourly[0].uv_index, n.hourly[0].precip_prob), (3, true, 4.6, 35.0));
        assert_eq!((n.hourly[4].is_day, n.hourly[5].is_day), (false, false));
        assert_eq!(n.days.len(), 5);
        assert_eq!((n.days[1].max_c, n.days[2].min_c, n.days[0].weekday), (-1.0, -11.2, 4));
        assert_eq!(n.days.iter().map(|d| d.code).collect::<Vec<_>>(), vec![3, 71, 0, 45, 95]);
        assert_eq!((n.days[0].sunrise_min, n.days[0].sunset_min), (Some(532), Some(1000)));
        assert_eq!((n.days[4].sunrise_min, n.days[4].sunset_min), (Some(536), Some(1004)));
        let legacy = parse_forecast(LEGACY_FORECAST).unwrap();
        assert_eq!(legacy.days.len(), 3);
        assert!(legacy.days.iter().all(|d| d.code == 0 && d.sunrise_min.is_none() && d.sunset_min.is_none()));
        assert_eq!((legacy.uv_index, legacy.precip_prob), (0.0, 0.0));
        assert_eq!(legacy.hourly.len(), 2);
        assert!(legacy.hourly.iter().all(|h| h.code == 3 && h.is_day && h.uv_index == 0.0 && h.precip_prob == 0.0));
        assert_eq!(parse_forecast("{}"), None);
        assert_eq!(parse_forecast(r#"{"current":{"temperature_2m":"x"}}"#), None);
    }

    #[test]
    fn derives_current_uv_and_rain_when_current_block_omits_them() {
        let j = r#"{"current":{"time":"2026-12-25T12:00","temperature_2m":10.0,"is_day":1,"weather_code":1},
"hourly":{"time":["2026-12-25T12:00","2026-12-25T13:00"],"temperature_2m":[10.0,11.0],"weather_code":[1,2],"is_day":[1,1],"uv_index":[3.5,4.0],"precipitation_probability":[5,55]},"daily":{}}"#;
        let n = parse_forecast(j).unwrap();
        assert_eq!((n.uv_index, n.precip_prob), (3.5, 5.0));
        assert_eq!((n.hourly[0].code, n.hourly[1].code), (1, 2));
    }

    #[test]
    fn builds_encoded_urls_and_converts_units() {
        assert_eq!(pct("São Paulo"), "S%C3%A3o%20Paulo");
        assert!(geocode_url("New York").ends_with("name=New%20York&count=1&language=en&format=json"));
        let u = forecast_url(55.7522, 37.6156);
        assert!(u.contains("latitude=55.7522&longitude=37.6156") && u.contains("forecast_days=5"));
        assert!(u.contains("current=temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m,uv_index"));
        assert!(u.contains("hourly=temperature_2m,weather_code,is_day,uv_index,precipitation_probability"));
        assert!(u.contains("daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset"));
        assert_eq!(convert(0.0, Units::Fahrenheit), 32.0);
        assert_eq!(convert(100.0, Units::Celsius), 100.0);
        assert_eq!(ClockTime::parse_hm("14:05"), Some(ClockTime { hour: 14, minute: 5 }));
        assert_eq!(ClockTime::parse_hm("25:00"), None);
    }
}
