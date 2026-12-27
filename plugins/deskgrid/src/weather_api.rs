//! Background Open-Meteo weather + IP auto-location fetcher over native WinHTTP.

use crate::gdi::wide;
use crate::json::{self, Json};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;

#[derive(Clone, Debug)]
pub struct ForecastDay {
    pub day_name: String,
    pub code: i32,
    pub max_c: f64,
    pub min_c: f64,
}

#[derive(Clone, Debug)]
pub struct WeatherData {
    pub loaded: bool,
    pub city: String,
    pub condition: String,
    pub code: i32,
    pub temp_c: f64,
    pub feels_c: f64,
    pub humidity: i32,
    pub wind_kmh: f64,
    pub forecast: Vec<ForecastDay>,
    pub rev: u64,
}

impl Default for WeatherData {
    fn default() -> Self {
        Self {
            loaded: false,
            city: "Weather".into(),
            condition: "Updating...".into(),
            code: 1,
            temp_c: 0.0,
            feels_c: 0.0,
            humidity: 0,
            wind_kmh: 0.0,
            forecast: Vec::new(),
            rev: 0,
        }
    }
}

fn http_get(host: &str, path: &str, https: bool) -> Option<String> {
    unsafe {
        let ua = wide("DeskGrid/1.0");
        let sess = WinHttpOpen(ua.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
        if sess.is_null() { return None; }
        let h_w = wide(host);
        let conn = WinHttpConnect(sess, h_w.as_ptr(), if https { 443 } else { 80 }, 0);
        if conn.is_null() { WinHttpCloseHandle(sess); return None; }
        let verb = wide("GET");
        let p_w = wide(path);
        let flags = if https { WINHTTP_FLAG_SECURE } else { 0 };
        let req = WinHttpOpenRequest(conn, verb.as_ptr(), p_w.as_ptr(), null(), null(), null(), flags);
        let mut body = Vec::new();
        if !req.is_null() {
            if WinHttpSendRequest(req, null(), 0, null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(req, null_mut()) != 0 {
                let mut avail = 0u32;
                while WinHttpQueryDataAvailable(req, &mut avail) != 0 && avail > 0 {
                    let mut tmp = vec![0u8; avail.min(16384) as usize];
                    let mut read = 0u32;
                    if WinHttpReadData(req, tmp.as_mut_ptr().cast(), tmp.len() as u32, &mut read) == 0 || read == 0 { break; }
                    body.extend_from_slice(&tmp[..read as usize]);
                    if body.len() > 262_144 { break; }
                }
            }
            WinHttpCloseHandle(req);
        }
        WinHttpCloseHandle(conn);
        WinHttpCloseHandle(sess);
        (!body.is_empty()).then(|| String::from_utf8_lossy(&body).into_owned())
    }
}

pub fn fetch_weather(city: &str) -> Option<WeatherData> {
    let (lat, lon, name) = if !city.is_empty() {
        let q: String = city.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        let raw = http_get("geocoding-api.open-meteo.com", &format!("/v1/search?name={q}&count=1&format=json"), true)?;
        let j = json::parse(&raw)?;
        let first = j.get("results")?.as_arr()?.first()?;
        (first.get("latitude")?.as_f64()?, first.get("longitude")?.as_f64()?, first.get("name")?.as_str()?.to_string())
    } else {
        let raw = http_get("ipwho.is", "/", true)?;
        let j = json::parse(&raw)?;
        (j.get("latitude")?.as_f64()?, j.get("longitude")?.as_f64()?, j.get("city")?.as_str().unwrap_or("Local").to_string())
    };
    let path = format!("/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=5");
    let raw = http_get("api.open-meteo.com", &path, true)?;
    let j = json::parse(&raw)?;
    let cur = j.get("current")?;
    let code = cur.get("weather_code").and_then(Json::as_i64).unwrap_or(1) as i32;
    let mut forecast = Vec::new();
    if let Some(daily) = j.get("daily") {
        let times = daily.get("time").and_then(Json::as_arr).unwrap_or(&[]);
        let codes = daily.get("weather_code").and_then(Json::as_arr).unwrap_or(&[]);
        let maxs = daily.get("temperature_2m_max").and_then(Json::as_arr).unwrap_or(&[]);
        let mins = daily.get("temperature_2m_min").and_then(Json::as_arr).unwrap_or(&[]);
        for i in 0..times.len().min(codes.len()).min(maxs.len()).min(mins.len()).min(4) {
            let day_name = if i == 0 { "Today".into() } else { weekday_short(times[i].as_str().unwrap_or("")) };
            forecast.push(ForecastDay {
                day_name,
                code: codes[i].as_i64().unwrap_or(1) as i32,
                max_c: maxs[i].as_f64().unwrap_or(0.0),
                min_c: mins[i].as_f64().unwrap_or(0.0),
            });
        }
    }
    Some(WeatherData {
        loaded: true,
        city: name,
        condition: wmo_label(code).into(),
        code,
        temp_c: cur.get("temperature_2m").and_then(Json::as_f64).unwrap_or(0.0),
        feels_c: cur.get("apparent_temperature").and_then(Json::as_f64).unwrap_or(0.0),
        humidity: cur.get("relative_humidity_2m").and_then(Json::as_i64).unwrap_or(0) as i32,
        wind_kmh: cur.get("wind_speed_10m").and_then(Json::as_f64).unwrap_or(0.0),
        forecast,
        rev: 0,
    })
}

fn wmo_label(code: i32) -> &'static str {
    match code {
        0 => "Clear",
        1 | 2 => "Partly Cloudy",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 | 80..=82 => "Rain",
        71..=77 => "Snow",
        95..=99 => "Thunderstorm",
        _ => "Cloudy",
    }
}

fn weekday_short(ymd: &str) -> String {
    let p: Vec<i32> = ymd.split('-').filter_map(|s| s.parse().ok()).collect();
    if p.len() != 3 { return "Day".into(); }
    let (mut y, mut m, d) = (p[0], p[1], p[2]);
    if m < 3 { m += 12; y -= 1; }
    let dow = (d + (13 * (m + 1)) / 5 + y + y / 4 - y / 100 + y / 400) % 7;
    ["Sat", "Sun", "Mon", "Tue", "Wed", "Thu", "Fri"][dow.rem_euclid(7) as usize].into()
}
