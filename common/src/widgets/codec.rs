//! Text serialization and parsing of `widgets.txt` and saving with a broadcast.

use std::io;
use super::*;

impl Cfg {
    /// Serializes every setting in a stable order.
    pub fn text(&self) -> String {
        let mut s = String::from("# WinRust desktop widgets\n");
        s.push_str(&format!("labels.show={}\n", u8::from(self.show_labels)));
        for kind in ALL {
            let k = kind.key();
            let w = self.get(kind);
            s.push_str(&format!("{k}.on={}\n", u8::from(w.on)));
            s.push_str(&format!("{k}.size={}\n", w.size.name()));
            s.push_str(&format!("{k}.pos={},{}\n", w.col, w.row));
            s.push_str(&format!("{k}.free={}\n", u8::from(w.free)));
            s.push_str(&format!("{k}.fx={}\n", w.fx));
            s.push_str(&format!("{k}.fy={}\n", w.fy));
            s.push_str(&format!("{k}.monitor={}\n", self.monitor_key(kind)));
        }
        s.push_str(&format!("weather.location={}\n", self.weather_location.replace(['\r', '\n'], " ")));
        s.push_str(&format!("weather.units={}\n", self.weather_units.name()));
        s.push_str(&format!("focus.mode={}\n", self.focus_mode.name()));
        s.push_str(&format!("screentime.optin={}\n", u8::from(self.screen_time)));
        s.push_str(&format!("github.enabled={}\n", u8::from(self.github_enabled)));
        s.push_str(&format!("github.user={}\n", self.github_user));
        s.push_str(&format!("prayer.lat={}\n", self.prayer_lat_e4));
        s.push_str(&format!("prayer.lon={}\n", self.prayer_lon_e4));
        s.push_str(&format!("prayer.method={}\n", self.prayer_method.name()));
        s.push_str(&format!("clock.h24={}\n", u8::from(self.clock_24h)));
        s.push_str(&format!("calendar.hijri={}\n", u8::from(self.calendar_hijri)));
        s.push_str(&format!("calendar.week_numbers={}\n", u8::from(self.calendar_week_numbers)));
        s.push_str(&format!("boost.threshold_mb={}\n", self.boost_threshold_mb));
        s.push_str(&format!("boost.interval_min={}\n", self.boost_interval_min));
        s.push_str(&format!("boost.notify={}\n", u8::from(self.boost_notify)));
        s.push_str(&format!("boost.confirm={}\n", u8::from(self.boost_confirm)));
        s
    }

    /// Parses settings over the defaults: missing or malformed keys keep their defaults.
    pub fn parse(text: &str) -> Cfg {
        let mut cfg = Cfg::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else { continue };
            let (key, val) = (key.trim().to_ascii_lowercase(), val.trim());
            let Some((prefix, field)) = key.rsplit_once('.') else { continue };
            if prefix == "weather" && matches!(field, "location" | "units") {
                if field == "location" {
                    let loc: String = val.chars().filter(|c| !c.is_control()).take(80).collect();
                    if !loc.trim().is_empty() {
                        cfg.weather_location = loc.trim().to_string();
                    }
                } else {
                    cfg.weather_units = Units::parse(val);
                }
                continue;
            }
            let handled = match (prefix, field) {
                ("labels", "show") => {
                    if let Some(b) = bool_val(val) {
                        cfg.show_labels = b;
                    }
                    true
                }
                ("focus", "mode") => {
                    cfg.focus_mode = FocusMode::parse(val);
                    true
                }
                ("screentime", "optin") => {
                    if let Some(b) = bool_val(val) {
                        cfg.screen_time = b;
                    }
                    true
                }
                ("github", "enabled") => {
                    if let Some(b) = bool_val(val) {
                        cfg.github_enabled = b;
                    }
                    true
                }
                ("github", "user") => {
                    let u: String = val.chars().filter(|c| !c.is_control() && !c.is_whitespace()).take(39).collect();
                    cfg.github_user = u;
                    true
                }
                ("clock", "h24") => {
                    if let Some(b) = bool_val(val) {
                        cfg.clock_24h = b;
                    }
                    true
                }
                ("calendar", "hijri") => {
                    if let Some(b) = bool_val(val) {
                        cfg.calendar_hijri = b;
                    }
                    true
                }
                ("calendar", "week_numbers") => {
                    if let Some(b) = bool_val(val) {
                        cfg.calendar_week_numbers = b;
                    }
                    true
                }
                ("boost", "threshold_mb") => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.boost_threshold_mb = v.clamp(64, 65_536);
                    }
                    true
                }
                ("boost", "interval_min") => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.boost_interval_min = v.clamp(1, 1440);
                    }
                    true
                }
                ("boost", "notify") => {
                    if let Some(b) = bool_val(val) {
                        cfg.boost_notify = b;
                    }
                    true
                }
                ("boost", "confirm") => {
                    if let Some(b) = bool_val(val) {
                        cfg.boost_confirm = b;
                    }
                    true
                }
                ("prayer", "method") => {
                    cfg.prayer_method = PrayerMethod::parse(val);
                    true
                }
                ("prayer", "lat") => {
                    if let Ok(v) = val.parse::<i32>() {
                        cfg.prayer_lat_e4 = v.clamp(-900_000, 900_000);
                    }
                    true
                }
                ("prayer", "lon") => {
                    if let Ok(v) = val.parse::<i32>() {
                        cfg.prayer_lon_e4 = v.clamp(-1_800_000, 1_800_000);
                    }
                    true
                }
                _ => false,
            };
            if handled {
                continue;
            }
            let Some(kind) = Kind::parse(prefix) else { continue };
            if field == "monitor" {
                let key: String = val.chars().filter(|c| !c.is_control()).take(256).collect();
                cfg.monitor_keys[kind.index()] = key;
                continue;
            }
            let w = cfg.get_mut(kind);
            match field {
                "on" => if let Some(b) = bool_val(val) { w.on = b; },
                "size" => {
                    if let Some(sz) = Size::parse(val) {
                        w.size = sz;
                    }
                }
                "pos" => {
                    if let Some((c, r)) = pair(val) {
                        w.col = c.clamp(0, 64);
                        w.row = r.clamp(0, 64);
                    }
                }
                "free" => if let Some(b) = bool_val(val) { w.free = b; },
                "fx" => w.fx = val.parse::<i32>().unwrap_or(w.fx).clamp(-100_000, 100_000),
                "fy" => w.fy = val.parse::<i32>().unwrap_or(w.fy).clamp(-100_000, 100_000),
                _ => {}
            }
        }
        cfg
    }

    /// Writes `widgets.txt` atomically (ACL-preserving) and notifies running widgets and settings.
    pub fn save(&self) -> io::Result<()> {
        crate::style::write_file(FILE, &self.text())?;
        broadcast();
        Ok(())
    }
}

fn bool_val(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

fn pair(v: &str) -> Option<(i32, i32)> {
    let (a, b) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}
