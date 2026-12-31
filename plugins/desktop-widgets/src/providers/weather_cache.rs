//! On-disk weather snapshot cache: stores the last good Open-Meteo response with its fetch metadata and
//! tolerates legacy raw responses or older key/value files that omit the newer fields.

use std::path::PathBuf;
use super::weather_parse::{parse_forecast, ClockTime, Now};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub location: String,
    pub fetched: u64,
    pub updated: ClockTime,
    pub data: Now,
}

fn cache_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"WinRust\desktop-widgets\weather.txt"))
}

fn clean(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

/// Serializes the raw Open-Meteo body together with metadata in one line per field.
pub fn serialize(location: &str, fetched: u64, updated: ClockTime, raw: &str) -> String {
    format!(
        "version=2\nlocation={}\nfetched={fetched}\nupdated={:02}:{:02}\njson={}\n",
        clean(location),
        updated.hour,
        updated.minute,
        clean(raw)
    )
}

fn clock_from_min(min: Option<u16>) -> Option<ClockTime> {
    let min = min?;
    Some(ClockTime { hour: (min / 60) as u8, minute: (min % 60) as u8 })
}

/// Byte offset just after the `=` of a `json=` or `payload=` line, when the file carries one.
fn payload_offset(text: &str) -> Option<usize> {
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("json=") || trimmed.starts_with("payload=") {
            return Some(pos + line.find('=')? + 1);
        }
        pos += line.len();
    }
    None
}

/// The `{...}` object from a cache payload, tolerating a multi-line legacy JSON body.
fn payload_json(text: &str, offset: Option<usize>) -> Option<&str> {
    let from = offset.unwrap_or(0);
    let body = &text[from..];
    let start = from + body.find('{')?;
    let end = from + text[from..].rfind('}')? + 1;
    text.get(start..end)
}

/// Parses a cache file body. Accepts the current `key=value` form, older `payload=`/`json=` files
/// without the new metadata fields, and a legacy bare Open-Meteo JSON response.
pub fn load_text(text: &str, location: &str) -> Option<Entry> {
    let raw_offset = payload_offset(text);
    let meta = raw_offset.map_or(text, |off| text.get(..off.saturating_sub(1)).unwrap_or(text));
    let mut fields = std::collections::HashMap::new();
    for line in meta.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            if matches!(k, "location" | "fetched" | "updated") {
                fields.insert(k, v.trim());
            }
        }
    }
    if let Some(place) = fields.get("location") {
        if clean(place) != clean(location) {
            return None;
        }
    }
    let raw = payload_json(text, raw_offset)?;
    let data = parse_forecast(raw)?;
    let fetched = fields.get("fetched").and_then(|v| v.parse().ok()).unwrap_or(0);
    let updated = fields
        .get("updated")
        .and_then(|v| ClockTime::parse_hm(v))
        .or_else(|| clock_from_min(data.cur_min))
        .unwrap_or(ClockTime { hour: 0, minute: 0 });
    Some(Entry { location: location.to_string(), fetched, updated, data })
}

pub fn load_for(location: &str) -> Option<Entry> {
    let text = std::fs::read_to_string(cache_file()?).ok()?;
    load_text(&text, location)
}

pub fn save_for(location: &str, fetched: u64, updated: ClockTime, raw: &str) {
    let Some(path) = cache_file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, serialize(location, fetched, updated, raw));
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY_JSON: &str = r#"{"current":{"time":"2026-12-25T12:00","temperature_2m":-5.2,"weather_code":3},
"hourly":{"time":["2026-12-25T12:00"],"temperature_2m":[-5.2]},
"daily":{"time":["2026-12-25","2026-12-26"],"temperature_2m_max":[-2.1,-1.0],"temperature_2m_min":[-8.4,-9.0]}}"#;

    #[test]
    fn round_trips_current_cache_format() {
        let raw = r#"{"current":{"time":"2026-12-25T12:00","temperature_2m":-5.2,"weather_code":3},"hourly":{"time":[],"temperature_2m":[]},"daily":{}}"#;
        let updated = ClockTime { hour: 14, minute: 5 };
        let text = serialize("Moscow", 1_700_000_000, updated, raw);
        assert!(text.contains("version=2") && text.contains("updated=14:05"));
        let entry = load_text(&text, "Moscow").unwrap();
        assert_eq!((entry.location.as_str(), entry.fetched, entry.updated), ("Moscow", 1_700_000_000, updated));
        assert_eq!(entry.data.temp_c, -5.2);
        assert_eq!(entry.data.uv_index, 0.0);
        assert!(load_text(&text, "London").is_none());
    }

    #[test]
    fn loads_older_cache_files_without_new_fields() {
        // An older key/value cache: no version, fetched or updated, and an older forecast payload.
        let old_kv = format!("location=Moscow\npayload={LEGACY_JSON}\n");
        let entry = load_text(&old_kv, "Moscow").unwrap();
        assert_eq!(entry.fetched, 0);
        assert_eq!(entry.updated, ClockTime { hour: 12, minute: 0 });
        assert_eq!(entry.data.temp_c, -5.2);
        assert_eq!(entry.data.uv_index, 0.0);
        assert_eq!(entry.data.precip_prob, 0.0);
        assert_eq!(entry.data.hourly.len(), 1);
        assert_eq!(entry.data.hourly[0].temp_c, -5.2);
        assert!(entry.data.days.iter().all(|d| d.sunrise_min.is_none() && d.sunset_min.is_none()));
        assert_eq!(entry.data.days.len(), 2);
        assert_eq!(entry.data.days[1].min_c, -9.0);
        assert!(load_text(&old_kv, "  Moscow ").is_some());
        // A bare legacy JSON response is still accepted and marked stale via fetched = 0.
        let raw = load_text(LEGACY_JSON, "Moscow").unwrap();
        assert_eq!((raw.fetched, raw.updated, raw.data.temp_c), (0, ClockTime { hour: 12, minute: 0 }, -5.2));
        assert!(load_text("not a cache", "Moscow").is_none());
    }
}
