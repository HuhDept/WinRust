//! Which modules the bar shows and where: `veloce.toml`. Pure (no Windows call), tested.
//!
//! ```toml
//! [bar]
//! left = ["launcher"]
//! center = ["clock"]
//! right = ["cpu", "memory"]
//!
//! [clock]
//! seconds = true
//! ```
//!
//! An unknown module name is skipped with a warning; the other modules still show.

use crate::files::{self, Found};
use serde::Deserialize;

/// What one pill shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleKind {
    /// A label with the accent dot (the place for a launcher).
    Launcher,
    /// The time.
    Clock,
    /// Weekday, day and month in the user's locale.
    Date,
    /// Processor load.
    Cpu,
    /// Physical memory load.
    Memory,
    /// The connection in use: Wi-Fi signal or cable; red without internet.
    Network,
    /// Output volume: the wheel changes it, a click opens quick settings.
    Volume,
    /// Charge and charging; hidden on a PC without a battery.
    Battery,
    /// The apps' tray icons (the ones by the clock in the Windows taskbar); hidden while there are none.
    Tray,
    /// Network, volume and battery icons in one pill, as ChromeOS groups them; a click opens quick settings.
    Status,
    /// A bell with the number of notifications Windows keeps; a click lists them.
    Notifications,
}

impl ModuleKind {
    pub const ALL: [ModuleKind; 11] = [
        ModuleKind::Launcher,
        ModuleKind::Clock,
        ModuleKind::Date,
        ModuleKind::Cpu,
        ModuleKind::Memory,
        ModuleKind::Network,
        ModuleKind::Volume,
        ModuleKind::Battery,
        ModuleKind::Tray,
        ModuleKind::Status,
        ModuleKind::Notifications,
    ];

    /// The name used in `veloce.toml`.
    pub fn name(self) -> &'static str {
        match self {
            ModuleKind::Launcher => "launcher",
            ModuleKind::Clock => "clock",
            ModuleKind::Date => "date",
            ModuleKind::Cpu => "cpu",
            ModuleKind::Memory => "memory",
            ModuleKind::Network => "network",
            ModuleKind::Volume => "volume",
            ModuleKind::Battery => "battery",
            ModuleKind::Tray => "tray",
            ModuleKind::Status => "status",
            ModuleKind::Notifications => "notifications",
        }
    }

    /// Case and surrounding spaces are ignored; a few other words are accepted (`ram`, `wifi`, `sound`, `power`).
    pub fn from_name(s: &str) -> Option<ModuleKind> {
        let s = s.trim().to_ascii_lowercase();
        match s.as_str() {
            "ram" => return Some(ModuleKind::Memory),
            "wifi" | "net" => return Some(ModuleKind::Network),
            "sound" | "audio" => return Some(ModuleKind::Volume),
            "power" => return Some(ModuleKind::Battery),
            "systray" | "notify" => return Some(ModuleKind::Tray),
            "quick" | "quicksettings" | "statusarea" => return Some(ModuleKind::Status),
            "notif" | "notes" | "bell" => return Some(ModuleKind::Notifications),
            _ => {}
        }
        ModuleKind::ALL.into_iter().find(|k| k.name() == s)
    }
}

/// The three groups of the bar, modules in the order they appear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Groups {
    pub left: Vec<ModuleKind>,
    pub center: Vec<ModuleKind>,
    pub right: Vec<ModuleKind>,
}

impl Groups {
    pub fn as_array(&self) -> [&[ModuleKind]; 3] {
        [&self.left, &self.center, &self.right]
    }
}

impl Default for Groups {
    fn default() -> Self {
        Groups {
            left: vec![ModuleKind::Launcher],
            center: vec![ModuleKind::Clock],
            right: vec![ModuleKind::Tray, ModuleKind::Notifications, ModuleKind::Status, ModuleKind::Memory],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ClockConfig {
    pub seconds: bool,
    /// 12-hour time with AM/PM instead of 24-hour.
    pub hour12: bool,
}

impl Default for ClockConfig {
    fn default() -> Self {
        ClockConfig { seconds: true, hour12: false }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct DateConfig {
    /// A Windows date picture (`ddd` weekday, `d` day, `MMM` month, `yyyy` year); empty means `ddd d MMM`.
    pub format: String,
}

impl Default for DateConfig {
    fn default() -> Self {
        DateConfig { format: "ddd d MMM".into() }
    }
}

/// A load module (cpu, memory): the dot turns from `success` to `danger` at this percent.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct LoadConfig {
    pub danger_percent: u32,
}

impl Default for LoadConfig {
    fn default() -> Self {
        LoadConfig { danger_percent: 85 }
    }
}

/// The dock at the bottom (`[dock]`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DockConfig {
    pub enabled: bool,
    /// Pinned apps, in order: an exe name (`msedge.exe`), a full exe path, or a Store app id (`Family!App`).
    pub pinned: Vec<String>,
    /// Icon size in pixels at 100 % scale.
    pub icon_size: f32,
}

impl Default for DockConfig {
    fn default() -> Self {
        DockConfig { enabled: true, pinned: ["explorer.exe", "msedge.exe", "winrust:settings", "winrust:taskmgr"].map(String::from).to_vec(), icon_size: 40.0 }
    }
}

impl Eq for DockConfig {}

/// The pins after a "Pin to dock" (`pin`) or "Unpin from dock" of `spec`; names are compared without case. A new pin
/// goes last.
pub fn change_pins(pins: &[String], spec: &str, pin: bool) -> Vec<String> {
    let same = |p: &String| p.trim().eq_ignore_ascii_case(spec.trim());
    let mut out: Vec<String> = pins.iter().filter(|p| !same(p)).cloned().collect();
    if pin {
        out.push(spec.trim().to_string());
    }
    out
}

/// A TOML string for `s`: a literal one ('C:\path') when it has no quote of its own, else an escaped one.
fn toml_string(s: &str) -> String {
    if s.contains('\'') || s.contains('\n') {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', ""))
    } else {
        format!("'{s}'")
    }
}

/// The settings text with `[dock] pinned` set to `pins`, everything else (comments, order, other keys) left as it is:
/// the `pinned = [...]` entry (one line or several) is replaced, added under `[dock]`, or added with a `[dock]` section.
pub fn write_pins(text: &str, pins: &[String]) -> String {
    let line = format!("pinned = [{}]", pins.iter().map(|p| toml_string(p)).collect::<Vec<_>>().join(", "));
    let lines: Vec<&str> = text.lines().collect();
    let header = |l: &str| l.trim_start().starts_with('[') && !l.trim_start().starts_with("[[");
    let Some(dock) = lines.iter().position(|l| l.trim() == "[dock]") else {
        let mut out = text.trim_end().to_string();
        out.push_str(&format!("\n\n[dock]\n{line}\n"));
        return out;
    };
    let end = lines[dock + 1..].iter().position(|l| header(l)).map_or(lines.len(), |i| dock + 1 + i);
    let key = (dock + 1..end).find(|&i| {
        let t = lines[i].trim_start();
        t.strip_prefix("pinned").is_some_and(|r| r.trim_start().starts_with('='))
    });
    let mut out: Vec<String> = Vec::new();
    match key {
        Some(k) => {
            // The array may run over several lines: up to the line where its brackets close (outside strings).
            let mut depth = 0i32;
            let mut last = k;
            'scan: for (i, l) in lines.iter().enumerate().skip(k) {
                let mut quote: Option<char> = None;
                let mut escaped = false;
                for c in l.split_once('=').filter(|_| i == k).map_or(*l, |(_, r)| r).chars() {
                    match quote {
                        Some(q) => {
                            if q == '"' && c == '\\' && !escaped {
                                escaped = true;
                                continue;
                            }
                            if c == q && !escaped {
                                quote = None;
                            }
                            escaped = false;
                        }
                        None => match c {
                            '"' | '\'' => quote = Some(c),
                            '[' => depth += 1,
                            ']' => {
                                depth -= 1;
                                if depth == 0 {
                                    last = i;
                                    break 'scan;
                                }
                            }
                            '#' => break,
                            _ => {}
                        },
                    }
                }
                last = i;
            }
            out.extend(lines[..k].iter().map(|l| l.to_string()));
            out.push(line);
            out.extend(lines[last + 1..].iter().map(|l| l.to_string()));
        }
        None => {
            out.extend(lines[..=dock].iter().map(|l| l.to_string()));
            out.push(line);
            out.extend(lines[dock + 1..].iter().map(|l| l.to_string()));
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// The tray module (`[tray]`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TrayConfig {
    /// Icons shown on the bar; the others are behind "+N", which opens them in a flyout. 1 to 64.
    pub max_icons: usize,
}

impl Default for TrayConfig {
    fn default() -> Self {
        TrayConfig { max_icons: 8 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub groups: Groups,
    /// Hide the Windows taskbar while veloce runs and reserve the bar's strip, so maximized windows start below it.
    /// The taskbar comes back when veloce ends.
    pub hide_taskbar: bool,
    /// The Win key on its own opens veloce's launcher instead of the Start menu. Win+other keys stay Windows'.
    pub win_key: bool,
    /// The Win key and its shortcuts also work when a remote tool (TailRemote, RustDesk) sends them.
    pub remote_keys: bool,
    /// Who draws the desktop while veloce has the taskbar's place.
    pub desktop: Desktop,
    pub dock: DockConfig,
    pub tray: TrayConfig,
    pub clock: ClockConfig,
    pub date: DateConfig,
    pub cpu: LoadConfig,
    pub memory: LoadConfig,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            groups: Groups::default(),
            hide_taskbar: true,
            win_key: true,
            remote_keys: true,
            desktop: Desktop::Windows,
            dock: DockConfig::default(),
            tray: TrayConfig::default(),
            clock: ClockConfig::default(),
            date: DateConfig::default(),
            cpu: LoadConfig::default(),
            memory: LoadConfig::default(),
        }
    }
}

/// The file as written; module names are checked after reading.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawConfig {
    bar: RawBar,
    dock: DockConfig,
    tray: TrayConfig,
    clock: ClockConfig,
    date: DateConfig,
    cpu: LoadConfig,
    memory: LoadConfig,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawBar {
    left: Option<Vec<String>>,
    center: Option<Vec<String>>,
    right: Option<Vec<String>>,
    hide_taskbar: Option<bool>,
    win_key: Option<bool>,
    remote_keys: Option<bool>,
    desktop: Option<String>,
}

/// Who draws the desktop (`[bar] desktop`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Desktop {
    /// Windows Explorer's own desktop, left as it is.
    #[default]
    Windows,
    /// WinRust's desktop (`rust-explorer --desktop`), with WinRust's right-click menu. Veloce starts it and ends it
    /// again when it quits or switches to the Windows taskbar, so Windows' desktop comes back.
    WinRust,
}

impl Desktop {
    pub fn from_name(name: &str) -> Option<Desktop> {
        match name.trim().to_lowercase().as_str() {
            "windows" | "explorer" => Some(Desktop::Windows),
            "winrust" | "rust-explorer" => Some(Desktop::WinRust),
            _ => None,
        }
    }
}

impl Config {
    /// A `veloce.toml` text. A group left out keeps its default; `[]` empties it. Returns the config and the
    /// warnings about names it skipped.
    pub fn parse(text: &str) -> Result<(Config, Vec<String>), toml::de::Error> {
        let raw: RawConfig = toml::from_str(text)?;
        let mut warnings = Vec::new();
        let d = Groups::default();
        let mut group = |names: Option<Vec<String>>, default: Vec<ModuleKind>, side: &str| match names {
            None => default,
            Some(names) => names
                .iter()
                .filter_map(|n| {
                    let k = ModuleKind::from_name(n);
                    if k.is_none() {
                        warnings.push(format!("[bar] {side}: unknown module {n:?}"));
                    }
                    k
                })
                .collect(),
        };
        let groups = Groups {
            left: group(raw.bar.left, d.left, "left"),
            center: group(raw.bar.center, d.center, "center"),
            right: group(raw.bar.right, d.right, "right"),
        };
        let hide_taskbar = raw.bar.hide_taskbar.unwrap_or(true);
        let win_key = raw.bar.win_key.unwrap_or(true);
        let remote_keys = raw.bar.remote_keys.unwrap_or(true);
        let desktop = match raw.bar.desktop.as_deref() {
            None => Desktop::Windows,
            Some(n) => Desktop::from_name(n).unwrap_or_else(|| {
                warnings.push(format!("[bar] desktop: unknown value {n:?} (\"windows\" or \"winrust\")"));
                Desktop::Windows
            }),
        };
        let mut dock = raw.dock;
        if !(16.0..=128.0).contains(&dock.icon_size) {
            dock.icon_size = DockConfig::default().icon_size;
        }
        let mut tray = raw.tray;
        tray.max_icons = tray.max_icons.clamp(1, 64);
        let mut cfg = Config { groups, hide_taskbar, win_key, remote_keys, desktop, dock, tray, clock: raw.clock, date: raw.date, cpu: raw.cpu, memory: raw.memory };
        for load in [&mut cfg.cpu, &mut cfg.memory] {
            load.danger_percent = load.danger_percent.min(101);
        }
        if cfg.date.format.trim().is_empty() {
            cfg.date.format = DateConfig::default().format;
        }
        Ok((cfg, warnings))
    }

    /// The settings file: `veloce.toml` (see `files`).
    pub const FILE: &'static str = "veloce.toml";

    /// Reads the first existing `veloce.toml`.
    pub fn find() -> Found<Config> {
        files::find(&files::candidates(Self::FILE), |t| Config::parse(t).map_err(|e| e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ModuleKind::*;

    #[test]
    fn pins_are_written_back_keeping_the_rest() {
        let pins = |t: &str| Config::parse(t).unwrap().0.dock.pinned;
        let new = vec!["msedge.exe".to_string(), r"C:\Tools\it's.exe".to_string(), "Family_x!App".to_string()];
        // one line, comments kept
        let t = "# top\n[bar]\nwin_key = true\n\n[dock]\n# which apps\npinned = [\"explorer.exe\"] # trailing\nicon_size = 40.0\n";
        let w = write_pins(t, &new);
        assert_eq!(pins(&w), new);
        assert!(w.contains("# which apps") && w.contains("icon_size = 40.0") && w.contains("# top"));
        // several lines, a bracket inside a string
        let t = "[dock]\npinned = [\n  'a].exe',\n  \"b.exe\",\n]\nicon_size = 32.0\n[tray]\nmax_icons = 4\n";
        let w = write_pins(t, &new);
        assert_eq!(pins(&w), new);
        assert_eq!(Config::parse(&w).unwrap().0.dock.icon_size, 32.0);
        assert_eq!(Config::parse(&w).unwrap().0.tray.max_icons, 4);
        // no key, no section
        assert_eq!(pins(&write_pins("[dock]\nicon_size = 32.0\n", &new)), new);
        assert_eq!(pins(&write_pins("[bar]\nwin_key = false\n", &new)), new);
        assert_eq!(pins(&write_pins("", &[])), Vec::<String>::new());
    }

    #[test]
    fn pin_and_unpin() {
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(change_pins(&p(&["a.exe", "b.exe"]), "c.exe", true), p(&["a.exe", "b.exe", "c.exe"]));
        assert_eq!(change_pins(&p(&["a.exe", "B.EXE"]), "b.exe", true), p(&["a.exe", "b.exe"]), "no duplicate");
        assert_eq!(change_pins(&p(&["a.exe", "B.EXE"]), "b.exe", false), p(&["a.exe"]));
    }

    #[test]
    fn empty_file_is_default() {
        let (c, w) = Config::parse("").unwrap();
        assert_eq!(c, Config::default());
        assert!(w.is_empty());
    }

    #[test]
    fn repo_file_parses_without_warnings() {
        let (c, w) = Config::parse(include_str!("../../../veloce.toml")).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c, Config::default());
    }

    #[test]
    fn groups_in_order() {
        let (c, _) = Config::parse("[bar]\nleft = [\"clock\", \"date\"]\nright = [\"memory\", \"cpu\", \"launcher\"]").unwrap();
        assert_eq!(c.groups.left, [Clock, Date]);
        assert_eq!(c.groups.center, Groups::default().center, "a group left out keeps its default");
        assert_eq!(c.groups.right, [Memory, Cpu, Launcher]);
    }

    #[test]
    fn empty_group_stays_empty() {
        let (c, _) = Config::parse("[bar]\ncenter = []").unwrap();
        assert!(c.groups.center.is_empty());
    }

    #[test]
    fn names_are_forgiving() {
        assert_eq!(ModuleKind::from_name(" Clock "), Some(Clock));
        assert_eq!(ModuleKind::from_name("RAM"), Some(Memory));
        assert_eq!(ModuleKind::from_name("wifi"), Some(Network));
        assert_eq!(ModuleKind::from_name("Sound"), Some(Volume));
        for k in ModuleKind::ALL {
            assert_eq!(ModuleKind::from_name(k.name()), Some(k));
        }
    }

    #[test]
    fn unknown_module_is_skipped_with_a_warning() {
        let (c, w) = Config::parse("[bar]\nright = [\"weather\", \"cpu\"]").unwrap();
        assert_eq!(c.groups.right, [Cpu]);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("weather"), "{w:?}");
    }

    #[test]
    fn module_settings() {
        let text = "[clock]\nseconds = false\nhour12 = true\n[date]\nformat = \"d.MM\"\n[memory]\ndanger_percent = 70";
        let (c, _) = Config::parse(text).unwrap();
        assert_eq!(c.clock, ClockConfig { seconds: false, hour12: true });
        assert_eq!(c.date.format, "d.MM");
        assert_eq!(c.memory.danger_percent, 70);
        assert_eq!(c.cpu, LoadConfig::default());
    }

    #[test]
    fn blank_date_format_falls_back() {
        let (c, _) = Config::parse("[date]\nformat = \"  \"").unwrap();
        assert_eq!(c.date, DateConfig::default());
    }

    #[test]
    fn typos_in_keys_are_errors() {
        assert!(Config::parse("[bar]\nmiddle = [\"clock\"]").is_err());
        assert!(Config::parse("[clok]\nseconds = true").is_err());
        assert!(Config::parse("[bar]\nleft = \"clock\"").is_err());
    }

    #[test]
    fn the_taskbar_is_hidden_unless_asked_not_to() {
        assert!(Config::parse("").unwrap().0.hide_taskbar);
        assert!(!Config::parse("[bar]\nhide_taskbar = false").unwrap().0.hide_taskbar);
        assert!(Config::parse("").unwrap().0.win_key);
        assert!(!Config::parse("[bar]\nwin_key = false").unwrap().0.win_key);
        assert!(Config::parse("").unwrap().0.remote_keys);
        assert!(!Config::parse("[bar]\nremote_keys = false").unwrap().0.remote_keys);
    }

    #[test]
    fn desktop_is_windows_unless_asked() {
        assert_eq!(Config::parse("").unwrap().0.desktop, Desktop::Windows);
        assert_eq!(Config::parse("[bar]\ndesktop = \"winrust\"").unwrap().0.desktop, Desktop::WinRust);
        assert_eq!(Config::parse("[bar]\ndesktop = \" WinRust \"").unwrap().0.desktop, Desktop::WinRust);
        assert_eq!(Config::parse("[bar]\ndesktop = \"windows\"").unwrap().0.desktop, Desktop::Windows);
        let (cfg, warnings) = Config::parse("[bar]\ndesktop = \"kde\"").unwrap();
        assert_eq!(cfg.desktop, Desktop::Windows);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn the_dock_reads_its_pins_and_keeps_a_sane_icon_size() {
        let (c, _) = Config::parse("[dock]\npinned = [\"code.exe\"]\nicon_size = 4.0").unwrap();
        assert_eq!(c.dock.pinned, vec!["code.exe".to_string()]);
        assert_eq!(c.dock.icon_size, 40.0);
        assert!(c.dock.enabled);
        assert!(Config::parse("[dock]\npined = []").is_err(), "a typo in a dock key is an error");
    }
}
