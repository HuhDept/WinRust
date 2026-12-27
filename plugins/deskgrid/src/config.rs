//! Widget definitions, layout configuration, and JSON persistence in %LOCALAPPDATA%\DeskGrid\layout.json.

use crate::grid::{DesktopGrid, WidgetSize};
use crate::json::{self, Json};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn new_id() -> String {
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    format!("{t:016x}{n:04x}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskItem {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LaunchItem {
    pub label: String,
    pub target: String,
    pub icon_glyph: String,
    pub color_hex: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WidgetInstance {
    pub id: String,
    pub kind: String,
    pub size: WidgetSize,
    pub x: f64,
    pub y: f64,
    pub city: String,
    pub use_fahrenheit: bool,
}

#[derive(Clone, Debug)]
pub struct DeskGridConfig {
    pub grid_snap: bool,
    pub grid_size: i32,
    pub default_city: String,
    pub use_fahrenheit: bool,
    pub widgets: Vec<WidgetInstance>,
    pub tasks: Vec<TaskItem>,
    pub launch_items: Vec<LaunchItem>,
}

impl DeskGridConfig {
    pub fn config_dir() -> PathBuf {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
        PathBuf::from(local).join("DeskGrid")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("layout.json")
    }

    pub fn create_default() -> Self {
        let m = DesktopGrid::metrics();
        let sw = DesktopGrid::make_slot(m, 0, 0, WidgetSize::Medium);
        let sc = DesktopGrid::make_slot(m, 0, 1, WidgetSize::Small);
        let sl = DesktopGrid::make_slot(m, 1, 1, WidgetSize::Small);
        let sb = if m.rows >= 3 {
            DesktopGrid::make_slot(m, 0, 2, WidgetSize::Medium)
        } else {
            DesktopGrid::make_slot(m, 2, 0, WidgetSize::Medium)
        };

        Self {
            grid_snap: true,
            grid_size: 16,
            default_city: String::new(),
            use_fahrenheit: false,
            widgets: vec![
                WidgetInstance { id: new_id(), kind: "weather".into(), size: WidgetSize::Medium, x: sw.x, y: sw.y, city: String::new(), use_fahrenheit: false },
                WidgetInstance { id: new_id(), kind: "clock".into(), size: WidgetSize::Small, x: sc.x, y: sc.y, city: String::new(), use_fahrenheit: false },
                WidgetInstance { id: new_id(), kind: "calendar".into(), size: WidgetSize::Small, x: sl.x, y: sl.y, city: String::new(), use_fahrenheit: false },
                WidgetInstance { id: new_id(), kind: "battery".into(), size: WidgetSize::Medium, x: sb.x, y: sb.y, city: String::new(), use_fahrenheit: false },
            ],
            tasks: vec![
                TaskItem { id: "r1".into(), text: "Right-click desktop -> Widgets to customize".into(), done: false },
                TaskItem { id: "r2".into(), text: "Adjust tint & roundness in Oxid Settings".into(), done: false },
                TaskItem { id: "r3".into(), text: "Drag widgets anywhere on your desktop".into(), done: false },
            ],
            launch_items: default_launch_items(),
        }
    }

    pub fn load() -> Self {
        if let Ok(raw) = fs::read_to_string(Self::config_path()) {
            if let Some(cfg) = Self::from_json(&raw) {
                return cfg;
            }
        }
        let def = Self::create_default();
        def.save();
        def
    }

    pub fn from_json(raw: &str) -> Option<Self> {
        let j = json::parse(raw)?;
        let grid_snap = j.get("GridSnap").and_then(Json::as_bool).unwrap_or(true);
        let grid_size = j.get("GridSize").and_then(Json::as_i64).unwrap_or(16).clamp(8, 64) as i32;
        let default_city = j.get("DefaultCity").and_then(Json::as_str).unwrap_or("").to_string();
        let use_fahrenheit = j.get("UseFahrenheit").and_then(Json::as_bool).unwrap_or(false);

        let mut widgets = Vec::new();
        if let Some(arr) = j.get("Widgets").and_then(Json::as_arr) {
            for item in arr {
                let kind = item.get("Type").and_then(Json::as_str).unwrap_or("weather").to_string();
                let id = item.get("Id").and_then(Json::as_str).map(String::from).unwrap_or_else(new_id);
                let size = WidgetSize::from_i32(item.get("Size").and_then(Json::as_i64).unwrap_or(0) as i32);
                let x = item.get("X").and_then(Json::as_f64).unwrap_or(18.0);
                let y = item.get("Y").and_then(Json::as_f64).unwrap_or(20.0);
                let city = item.get("City").and_then(Json::as_str).unwrap_or("").to_string();
                let uf = item.get("UseFahrenheit").and_then(Json::as_bool).unwrap_or(false);
                widgets.push(WidgetInstance { id, kind, size, x, y, city, use_fahrenheit: uf });
            }
        }

        let mut tasks = Vec::new();
        if let Some(arr) = j.get("Tasks").and_then(Json::as_arr) {
            for item in arr {
                let id = item.get("Id").and_then(Json::as_str).map(String::from).unwrap_or_else(new_id);
                let text = item.get("Text").and_then(Json::as_str).unwrap_or("").to_string();
                let done = item.get("Done").and_then(Json::as_bool).unwrap_or(false);
                if !text.is_empty() {
                    tasks.push(TaskItem { id, text, done });
                }
            }
        }

        let mut launch_items = Vec::new();
        if let Some(arr) = j.get("LaunchItems").and_then(Json::as_arr) {
            for item in arr {
                let label = item.get("Label").and_then(Json::as_str).unwrap_or("").to_string();
                let target = item.get("Target").and_then(Json::as_str).unwrap_or("").to_string();
                let icon_glyph = item.get("IconGlyph").and_then(Json::as_str).unwrap_or("\u{E737}").to_string();
                let color_hex = item.get("ColorHex").and_then(Json::as_str).unwrap_or("0A84FF").to_string();
                if !label.is_empty() && !target.is_empty() {
                    launch_items.push(LaunchItem { label, target, icon_glyph, color_hex });
                }
            }
        }
        if launch_items.is_empty() {
            launch_items = default_launch_items();
        }

        Some(Self { grid_snap, grid_size, default_city, use_fahrenheit, widgets, tasks, launch_items })
    }

    pub fn to_json(&self) -> String {
        let mut s = String::from("{");
        s.push_str(&format!("\"DefaultCity\":{},", json::escape_str(&self.default_city)));
        s.push_str(&format!("\"GridSize\":{},", self.grid_size));
        s.push_str(&format!("\"GridSnap\":{},", self.grid_snap));
        s.push_str(&format!("\"UseFahrenheit\":{},", self.use_fahrenheit));

        s.push_str("\"LaunchItems\":[");
        for (i, it) in self.launch_items.iter().enumerate() {
            if i > 0 { s.push(','); }
            s.push_str(&format!(
                "{{\"ColorHex\":{},\"IconGlyph\":{},\"Label\":{},\"Target\":{}}}",
                json::escape_str(&it.color_hex),
                json::escape_str(&it.icon_glyph),
                json::escape_str(&it.label),
                json::escape_str(&it.target),
            ));
        }
        s.push_str("],\"Tasks\":[");
        for (i, t) in self.tasks.iter().enumerate() {
            if i > 0 { s.push(','); }
            s.push_str(&format!(
                "{{\"Done\":{},\"Id\":{},\"Text\":{}}}",
                t.done, json::escape_str(&t.id), json::escape_str(&t.text)
            ));
        }
        s.push_str("],\"Widgets\":[");
        for (i, w) in self.widgets.iter().enumerate() {
            if i > 0 { s.push(','); }
            s.push_str(&format!(
                "{{\"City\":{},\"Id\":{},\"Size\":{},\"Type\":{},\"UseFahrenheit\":{},\"X\":{:.1},\"Y\":{:.1}}}",
                json::escape_str(&w.city),
                json::escape_str(&w.id),
                w.size as i32,
                json::escape_str(&w.kind),
                w.use_fahrenheit,
                w.x,
                w.y,
            ));
        }
        s.push_str("]}");
        s
    }

    pub fn save(&self) {
        let dir = Self::config_dir();
        let _ = fs::create_dir_all(&dir);
        let path = Self::config_path();
        let tmp = dir.join("layout.json.tmp");
        if fs::write(&tmp, self.to_json()).is_ok() {
            let _ = fs::rename(&tmp, &path).or_else(|_| fs::copy(&tmp, &path).map(|_| ()));
            let _ = fs::remove_file(&tmp);
        }
    }
}

fn default_launch_items() -> Vec<LaunchItem> {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let mut items = Vec::new();
    let candidates = [
        ("Settings", format!(r"{pf}\rust-settings\rust-settings.exe"), "\u{E713}", "0A84FF"),
        ("Oxid", format!(r"{pf}\topbar\oxid-settings.exe"), "\u{E790}", "BF5AF2"),
        ("Files", format!(r"{pf}\rust-explorer\rust-explorer.exe"), "\u{E8B7}", "30D158"),
        ("Activity", format!(r"{pf}\rtaskmgr\rtaskmgr-win32.exe"), "\u{E9D9}", "FF9F0A"),
        ("Disk", format!(r"{pf}\winrust-disk\wiztree.exe"), "\u{EDA2}", "FF375F"),
        ("VS Code", format!(r"{local}\Programs\Microsoft VS Code\Code.exe"), "\u{E943}", "5E5CE6"),
    ];
    for (label, path, glyph, hex) in candidates {
        if PathBuf::from(&path).is_file() {
            items.push(LaunchItem {
                label: label.into(),
                target: path,
                icon_glyph: glyph.into(),
                color_hex: hex.into(),
            });
        }
    }
    items.push(LaunchItem {
        label: "Terminal".into(),
        target: "wt.exe".into(),
        icon_glyph: "\u{E756}".into(),
        color_hex: "64D2FF".into(),
    });
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_json_roundtrip() {
        let mut cfg = DeskGridConfig::create_default();
        cfg.default_city = "Chennai".into();
        let text = cfg.to_json();
        let parsed = DeskGridConfig::from_json(&text).unwrap();
        assert_eq!(parsed.default_city, "Chennai");
        assert_eq!(parsed.widgets.len(), cfg.widgets.len());
        assert_eq!(parsed.widgets[0].kind, "weather");
    }
}
