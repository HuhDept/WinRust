//! Per-component transparency toggles and opacity overrides (%APPDATA%\WinRust\transparency.txt).
//! Uncustomized parts keep their legacy behavior so existing setups stay unchanged.
use super::atmos::MAX_TRANSPARENCY;
use std::{
    io,
    path::PathBuf,
    sync::{OnceLock, atomic::{AtomicU64, Ordering::Relaxed}},
};

pub const TASKBAR_OPACITIES: [u8; 9] = [95, 90, 85, 80, 70, 55, 40, 20, 0];
pub const POPUPS_OPACITIES: [u8; 9] = [95, 90, 85, 80, 75, 70, 60, 50, 40];
pub const NOTIFICATIONS_OPACITIES: [u8; 9] = POPUPS_OPACITIES;
pub const SETTINGS_OPACITIES: [u8; 7] = [95, 90, 85, 80, 75, 70, 65];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part { Taskbar, Popups, Notifications, Settings }

impl Part {
    pub const ALL: [Part; 4] = [Part::Taskbar, Part::Popups, Part::Notifications, Part::Settings];

    pub const fn min_opacity(self) -> u8 {
        match self { Part::Taskbar => 0, Part::Popups | Part::Notifications => 40, Part::Settings => 65 }
    }

    pub const fn default_opacity(self) -> u8 {
        match self { Part::Taskbar => 85, Part::Popups | Part::Notifications | Part::Settings => 90 }
    }

    pub const fn opacities(self) -> &'static [u8] {
        match self {
            Part::Taskbar => &TASKBAR_OPACITIES,
            Part::Popups => &POPUPS_OPACITIES,
            Part::Notifications => &NOTIFICATIONS_OPACITIES,
            Part::Settings => &SETTINGS_OPACITIES,
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Part::Taskbar => "taskbar",
            Part::Popups => "popups",
            Part::Notifications => "notifications",
            Part::Settings => "settings",
        }
    }

    pub fn nearest_choice(self, opacity: u8) -> usize {
        self.opacities().iter().enumerate().min_by_key(|&(_, &v)| v.abs_diff(opacity)).map_or(0, |(i, _)| i)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PartState {
    pub custom: bool,
    pub enabled: bool,
    pub opacity: u8,
}

impl PartState {
    const fn default_for(part: Part) -> Self {
        Self { custom: false, enabled: false, opacity: part.default_opacity() }
    }
    fn valid(self, part: Part) -> bool { self.opacity >= part.min_opacity() && self.opacity <= 100 }
    fn pack(self) -> u16 {
        u16::from(self.custom) | (u16::from(self.enabled) << 1) | (u16::from(self.opacity.min(100)) << 2)
    }
    fn unpack(v: u16, part: Part) -> Self {
        let s = Self { custom: v & 1 != 0, enabled: v & 2 != 0, opacity: ((v >> 2) & 0x7F) as u8 };
        if s.valid(part) { s } else { Self::default_for(part) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TransparencyCfg {
    pub taskbar: PartState,
    pub popups: PartState,
    pub notifications: PartState,
    pub settings: PartState,
}

impl Default for TransparencyCfg {
    fn default() -> Self {
        Self {
            taskbar: PartState::default_for(Part::Taskbar),
            popups: PartState::default_for(Part::Popups),
            notifications: PartState::default_for(Part::Notifications),
            settings: PartState::default_for(Part::Settings),
        }
    }
}

impl TransparencyCfg {
    pub fn part(self, part: Part) -> PartState {
        match part {
            Part::Taskbar => self.taskbar,
            Part::Popups => self.popups,
            Part::Notifications => self.notifications,
            Part::Settings => self.settings,
        }
    }

    pub fn part_mut(&mut self, part: Part) -> &mut PartState {
        match part {
            Part::Taskbar => &mut self.taskbar,
            Part::Popups => &mut self.popups,
            Part::Notifications => &mut self.notifications,
            Part::Settings => &mut self.settings,
        }
    }

    fn valid(self) -> bool { Part::ALL.into_iter().all(|p| self.part(p).valid(p)) }

    fn pack(self) -> u64 {
        u64::from(self.taskbar.pack())
            | (u64::from(self.popups.pack()) << 16)
            | (u64::from(self.notifications.pack()) << 32)
            | (u64::from(self.settings.pack()) << 48)
    }

    fn unpack(v: u64) -> Self {
        Self {
            taskbar: PartState::unpack(v as u16, Part::Taskbar),
            popups: PartState::unpack((v >> 16) as u16, Part::Popups),
            notifications: PartState::unpack((v >> 32) as u16, Part::Notifications),
            settings: PartState::unpack((v >> 48) as u16, Part::Settings),
        }
    }

    fn text(self) -> String {
        let mut out = String::new();
        for p in Part::ALL {
            let (s, k) = (self.part(p), p.key());
            out.push_str(&format!("{k}_custom={}\n{k}_on={}\n{k}_opacity={}\n", s.custom, s.enabled, s.opacity));
        }
        out
    }

    fn parse(s: &str) -> Option<Self> {
        let mut c = Self::default();
        for line in s.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty()) {
            let (k, v) = line.split_once('=')?;
            let (key, val) = (k.trim(), v.trim());
            for p in Part::ALL {
                if let Some(field) = key.strip_prefix(p.key()).and_then(|rest| rest.strip_prefix('_')) {
                    let st = c.part_mut(p);
                    match field {
                        "custom" => st.custom = val.parse().ok()?,
                        "on" => st.enabled = val.parse().ok()?,
                        "opacity" => st.opacity = val.parse().ok()?,
                        _ => {}
                    }
                    break;
                }
            }
        }
        c.valid().then_some(c)
    }

    /// Whether transparency is currently active for `part`, respecting legacy defaults when uncustomized.
    pub fn effective_enabled(self, part: Part, legacy_bar_opacity: u8, themed: bool, atmos_transparency: u8, is_mac: bool) -> bool {
        let s = self.part(part);
        if s.custom { return s.enabled; }
        let atmos = if themed { atmos_transparency.min(MAX_TRANSPARENCY) } else { 0 };
        match part {
            Part::Taskbar => legacy_bar_opacity < 100 || atmos > 0,
            Part::Popups | Part::Settings => atmos > 0,
            Part::Notifications => is_mac || legacy_bar_opacity < 100,
        }
    }

    /// Effective opacity percentage shown in UI when `part` transparency is enabled.
    pub fn effective_opacity(self, part: Part, legacy_bar_opacity: u8, themed: bool, atmos_transparency: u8, is_mac: bool) -> u8 {
        let s = self.part(part);
        if s.custom { return s.opacity.clamp(part.min_opacity(), 100); }
        let atmos = if themed { atmos_transparency.min(MAX_TRANSPARENCY) } else { 0 };
        let pct = match part {
            Part::Taskbar if atmos == 0 => legacy_bar_opacity.min(100),
            Part::Taskbar => (u32::from(legacy_bar_opacity.min(100)) * u32::from(100 - atmos) / 100) as u8,
            Part::Popups | Part::Settings => 100 - atmos,
            Part::Notifications => if is_mac { 92 } else { legacy_bar_opacity.min(100) },
        };
        if pct >= 100 { part.default_opacity() } else { pct.clamp(part.min_opacity(), 99) }
    }

    pub fn effective_taskbar_alpha(self, legacy_bar_opacity: u8, atmos_transparency: u8) -> u8 {
        if self.taskbar.custom {
            return if !self.taskbar.enabled { 255 } else { ((255 * u32::from(self.taskbar.opacity.min(100)) / 100) as u8).max(1) };
        }
        let through = atmos_transparency.min(MAX_TRANSPARENCY);
        if through == 0 {
            return ((255 * u32::from(legacy_bar_opacity.min(100)) / 100) as u8).max(1);
        }
        ((255 * u32::from(legacy_bar_opacity.min(100)) * u32::from(100 - through) / 10_000) as u8).max(1)
    }

    pub fn effective_popups_alpha(self, atmos_transparency: u8) -> u8 {
        if self.popups.custom {
            if !self.popups.enabled { return 255; }
            return ((255 * u32::from(self.popups.opacity.clamp(Part::Popups.min_opacity(), 100)) / 100) as u8).max(1);
        }
        let through = atmos_transparency.min(MAX_TRANSPARENCY);
        if through == 0 { 255 } else { ((255 * u32::from(100 - through) / 100) as u8).max(1) }
    }

    pub fn effective_notifications_opacity(self, is_mac: bool, legacy_bar_opacity: u8) -> u8 {
        if self.notifications.custom {
            if !self.notifications.enabled { return 100; }
            return self.notifications.opacity.clamp(Part::Notifications.min_opacity(), 100);
        }
        if is_mac { 92 } else { legacy_bar_opacity.min(100) }
    }

    pub fn effective_settings_alpha(self, themed: bool, atmos_transparency: u8) -> u8 {
        if self.settings.custom {
            if !self.settings.enabled { return 255; }
            return (255 * u32::from(self.settings.opacity.clamp(Part::Settings.min_opacity(), 100)) / 100) as u8;
        }
        if !themed { return 255; }
        (255 * u32::from(100 - atmos_transparency.min(MAX_TRANSPARENCY)) / 100) as u8
    }
}

fn path() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("APPDATA")?);
    root.is_absolute().then(|| root.join("WinRust").join("transparency.txt"))
}

fn read() -> TransparencyCfg {
    use std::io::Read;
    let load = || {
        let mut s = String::new();
        std::fs::File::open(path()?).ok()?.take(1025).read_to_string(&mut s).ok()?;
        (s.len() <= 1024).then(|| TransparencyCfg::parse(&s)).flatten()
    };
    load().unwrap_or_default()
}

fn slot() -> &'static AtomicU64 {
    static CFG: OnceLock<AtomicU64> = OnceLock::new();
    CFG.get_or_init(|| AtomicU64::new(read().pack()))
}

pub fn config() -> TransparencyCfg { TransparencyCfg::unpack(slot().load(Relaxed)) }
pub(super) fn reload() { slot().store(read().pack(), Relaxed); }
pub(super) fn disk_changed() -> bool { read() != config() }

fn save_config(c: TransparencyCfg, notify: bool) -> io::Result<()> {
    if !c.valid() { return Err(io::Error::from(io::ErrorKind::InvalidInput)); }
    let file = path().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    super::write_atomic_bytes(&file, c.text().as_bytes())?;
    slot().store(c.pack(), Relaxed);
    if notify { super::broadcast(); }
    Ok(())
}

pub fn set_config(c: TransparencyCfg) -> io::Result<()> {
    save_config(c, true)
}

/// Keeps a customized taskbar override aligned with legacy Bar opacity without shifting Notifications
/// or emitting a duplicate broadcast (callers of `try_set_bar_opacity` broadcast once).
pub(super) fn sync_taskbar_from_bar_opacity(opacity: u8, prev_bar_opacity: u8) -> io::Result<()> {
    let mut c = config();
    let mut changed = false;
    if c.taskbar.custom {
        if opacity >= 100 {
            c.taskbar.enabled = false;
        } else {
            c.taskbar.enabled = true;
            c.taskbar.opacity = opacity;
        }
        changed = true;
    }
    if !c.notifications.custom && prev_bar_opacity != opacity {
        let prev = prev_bar_opacity.min(100);
        c.notifications.custom = true;
        c.notifications.enabled = prev < 100;
        c.notifications.opacity = if prev >= 100 { Part::Notifications.default_opacity() } else { prev.clamp(Part::Notifications.min_opacity(), 99) };
        changed = true;
    }
    if changed { save_config(c, false)?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_unpack_and_text_round_trip() {
        let c = TransparencyCfg {
            taskbar: PartState { custom: true, enabled: true, opacity: 0 },
            popups: PartState { custom: true, enabled: false, opacity: 60 },
            notifications: PartState { custom: true, enabled: true, opacity: 75 },
            settings: PartState { custom: true, enabled: true, opacity: 65 },
        };
        assert_eq!(TransparencyCfg::unpack(c.pack()), c);
        assert_eq!(TransparencyCfg::parse(&c.text()), Some(c));
        assert_eq!(TransparencyCfg::parse(&format!("\u{feff}{}", c.text())), Some(c));
    }

    #[test]
    fn invalid_or_out_of_range_values_are_rejected() {
        for bad in [
            "taskbar_opacity=101\n",
            "popups_opacity=39\n",
            "notifications_opacity=30\n",
            "settings_opacity=64\n",
            "taskbar_on=maybe\n",
            "broken_line\n",
        ] {
            assert!(TransparencyCfg::parse(bad).is_none(), "expected rejection for {bad:?}");
        }
        let spaced = TransparencyCfg::parse("taskbar_custom = true\ntaskbar_on = true\ntaskbar_opacity = 80\n").unwrap();
        assert_eq!(spaced.taskbar, PartState { custom: true, enabled: true, opacity: 80 });
    }

    #[test]
    fn uncustomized_parts_preserve_legacy_behavior() {
        let c = TransparencyCfg::default();
        assert_eq!(c.effective_taskbar_alpha(85, 0), 216);
        assert_eq!(c.effective_taskbar_alpha(80, 25), 153);
        assert_eq!(c.effective_taskbar_alpha(0, 0), 1);
        assert_eq!(c.effective_popups_alpha(0), 255);
        assert_eq!(c.effective_popups_alpha(35), 165);
        assert_eq!(c.effective_notifications_opacity(false, 70), 70);
        assert_eq!(c.effective_notifications_opacity(true, 70), 92);
        assert_eq!(c.effective_settings_alpha(false, 20), 255);
        assert_eq!(c.effective_settings_alpha(true, 20), 204);
    }

    #[test]
    fn custom_parts_are_independent_and_respect_floors() {
        let mut c = TransparencyCfg::default();
        c.taskbar = PartState { custom: true, enabled: false, opacity: 55 };
        c.notifications = PartState { custom: true, enabled: true, opacity: 70 };
        c.popups = PartState { custom: true, enabled: true, opacity: 50 };
        c.settings = PartState { custom: true, enabled: true, opacity: 80 };

        assert_eq!(c.effective_taskbar_alpha(40, 35), 255);
        assert_eq!(c.effective_popups_alpha(0), 127);
        assert_eq!(c.effective_notifications_opacity(true, 100), 70);
        assert_eq!(c.effective_settings_alpha(false, 0), 204);

        c.taskbar = PartState { custom: true, enabled: true, opacity: 0 };
        assert_eq!(c.effective_taskbar_alpha(100, 0), 1);
        c.popups.opacity = 10;
        assert_eq!(c.effective_popups_alpha(0), 102);
        c.notifications.opacity = 10;
        assert_eq!(c.effective_notifications_opacity(false, 100), 40);
        c.settings.opacity = 10;
        assert_eq!(c.effective_settings_alpha(false, 0), 165);
    }
}
