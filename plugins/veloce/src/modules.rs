//! What each module shows. The arithmetic and formatting are pure and tested; reading the system and the translated
//! texts are in `sys` (Windows only).

use crate::config::ClockConfig;

/// The time as the clock module shows it: `HH:MM[:SS]`, or `H:MM[:SS] AM|PM` in 12-hour mode.
pub fn clock_text(h: u16, m: u16, s: u16, cfg: &ClockConfig) -> String {
    let (h, suffix) = if cfg.hour12 {
        let h12 = match h % 12 {
            0 => 12,
            r => r,
        };
        (format!("{h12}"), if h < 12 { " AM" } else { " PM" })
    } else {
        (format!("{h:02}"), "")
    };
    if cfg.seconds { format!("{h}:{m:02}:{s:02}{suffix}") } else { format!("{h}:{m:02}{suffix}") }
}

/// The widest text the clock can show, so its pill keeps one width as the time changes.
pub fn clock_template(cfg: &ClockConfig) -> String {
    let base = if cfg.seconds { "00:00:00" } else { "00:00" };
    if cfg.hour12 { format!("{base} PM") } else { base.to_string() }
}

/// Processor times since boot, in 100 ns units. `kernel` includes `idle`, as Windows reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// Busy percent between two samples, rounded; None when no time passed (or the counters went back).
pub fn cpu_percent(prev: CpuTimes, now: CpuTimes) -> Option<u32> {
    let idle = now.idle.checked_sub(prev.idle)?;
    let total = now.kernel.checked_sub(prev.kernel)?.checked_add(now.user.checked_sub(prev.user)?)?;
    if total == 0 || idle > total {
        return None;
    }
    Some((((total - idle) as u128 * 100 + total as u128 / 2) / total as u128) as u32)
}

/// A load at or above `danger_percent` shows the `danger` dot.
pub fn is_danger(percent: u32, danger_percent: u32) -> bool {
    percent >= danger_percent
}

/// The dot / meter color of a load: `Danger` at the threshold, else `Success` (also while unknown).
pub fn load_paint(percent: Option<u32>, danger_percent: u32) -> crate::scene::Paint {
    match percent {
        Some(p) if is_danger(p, danger_percent) => crate::scene::Paint::Danger,
        _ => crate::scene::Paint::Success,
    }
}

/// Bytes in GiB, as Windows Task Manager shows "GB".
pub fn gib(bytes: u64) -> f64 {
    bytes as f64 / (1u64 << 30) as f64
}

/// Whole days, hours and minutes of an uptime in milliseconds.
pub fn uptime_parts(ms: u64) -> (u64, u64, u64) {
    let min = ms / 60_000;
    (min / 1440, min / 60 % 24, min % 60)
}

#[cfg(windows)]
pub mod sys {
    use super::*;
    use crate::config::{Config, ModuleKind};
    use crate::bar::PillContent;
    use crate::flyout::{CalendarView, SystemRow};
    use crate::status::sys::{Devices, Status};
    use crate::status::{battery_icon, network_icon, percent_text, volume_icon};
    use crate::scene::Paint;
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Globalization::{GetDateFormatEx, GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK};
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetSystemTimes;
    use windows::core::{HSTRING, PCWSTR};

    /// Reads what the modules show; keeps the previous processor sample for the load between two ticks.
    #[derive(Default)]
    pub struct Sampler {
        prev_cpu: Option<CpuTimes>,
        cpu: Option<u32>,
        devices: Devices,
        status: Status,
    }

    impl Sampler {
        /// One reading per tick, before the pills are built. Reads only what `modules` show.
        pub fn tick(&mut self, modules: &[ModuleKind]) {
            let now = cpu_times();
            self.cpu = match (self.prev_cpu, now) {
                (Some(p), Some(n)) => cpu_percent(p, n),
                _ => None,
            };
            self.prev_cpu = now;
            self.read_status(modules);
        }

        /// Reads the network, volume and battery again (after a click or wheel on the volume pill, say).
        pub fn read_status(&mut self, modules: &[ModuleKind]) {
            let has = |k| modules.contains(&k);
            let all = has(ModuleKind::Status);
            self.status = self.devices.read(all || has(ModuleKind::Network), all || has(ModuleKind::Volume), all || has(ModuleKind::Battery));
        }

        /// The audio, network and power handles, for the volume pill's wheel and click.
        pub fn devices(&mut self) -> &mut Devices {
            &mut self.devices
        }

        /// The latest processor load, if two samples exist yet.
        pub fn cpu(&self) -> Option<u32> {
            self.cpu
        }

        /// The pill of module `kind`; None when it has nothing to show (battery on a desktop PC).
        pub fn pill(&self, kind: ModuleKind, cfg: &Config) -> Option<PillContent> {
            let load = |pct: Option<u32>, danger: u32, text: String, template: String| PillContent {
                text,
                dot: Some(load_paint(pct, danger)),
                muted: true,
                width_template: Some(template),
                ..Default::default()
            };
            let st = &self.status;
            Some(match kind {
                ModuleKind::Launcher => PillContent {
                    text: t!("Пуск", "Start", ja: "スタート", pt: "Iniciar", zh: "开始", tw: "開始", ko: "시작",
                        cs: "Start", es: "Inicio", de: "Start", fr: "Démarrer", tr: "Başlat").to_string(),
                    dot: Some(Paint::Accent),
                    ..Default::default()
                },
                ModuleKind::Clock => {
                    let now = local_time();
                    PillContent {
                        text: clock_text(now.wHour, now.wMinute, now.wSecond, &cfg.clock),
                        width_template: Some(clock_template(&cfg.clock)),
                        ..Default::default()
                    }
                }
                ModuleKind::Date => PillContent { text: date_text(&cfg.date.format), ..Default::default() },
                ModuleKind::Cpu => load(self.cpu, cfg.cpu.danger_percent, cpu_label(self.cpu), cpu_label(Some(100))),
                ModuleKind::Memory => {
                    let pct = memory_load();
                    load(pct, cfg.memory.danger_percent, memory_label(pct), memory_label(Some(100)))
                }
                ModuleKind::Network => PillContent { icon: st.network.map(network_icon), ..Default::default() },
                ModuleKind::Volume => {
                    let (level, muted) = st.volume.map_or((None, false), |(v, m)| (Some(v), m));
                    PillContent {
                        icon: Some(volume_icon(level, muted)),
                        text: level.map(percent_text).unwrap_or_default(),
                        width_template: level.map(|_| percent_text(100)),
                        muted: muted || level.is_none(),
                        ..Default::default()
                    }
                }
                ModuleKind::Battery => {
                    let (pct, charging) = st.battery?;
                    PillContent {
                        icon: Some(battery_icon(pct, charging)),
                        text: percent_text(pct),
                        width_template: Some(percent_text(100)),
                        ..Default::default()
                    }
                }
                ModuleKind::Status => {
                    let mut glyphs = Vec::new();
                    if let Some(l) = st.network {
                        glyphs.push(network_icon(l));
                    }
                    let (level, muted) = st.volume.map_or((None, false), |(v, m)| (Some(v), m));
                    glyphs.push(volume_icon(level, muted));
                    if let Some((pct, charging)) = st.battery {
                        glyphs.push(battery_icon(pct, charging));
                    }
                    PillContent { glyphs, ..Default::default() }
                }
                ModuleKind::Notifications => {
                    let count = match crate::notif::state() {
                        crate::notif::Notes::Unread => return None,
                        crate::notif::Notes::Denied => 0,
                        crate::notif::Notes::Read(v) => v.len(),
                    };
                    PillContent {
                        icon: Some((crate::notes::BELL_GLYPH, if count > 0 { crate::scene::Paint::Primary } else { crate::scene::Paint::Muted })),
                        text: if count > 0 { count.to_string() } else { String::new() },
                        width_template: (count > 0).then(|| "00".to_string()),
                        ..Default::default()
                    }
                }
                ModuleKind::Tray => {
                    let mut images = crate::traywin::image_keys();
                    if images.is_empty() {
                        return None;
                    }
                    let (bar, over) = crate::tray::split(images.len(), cfg.tray.max_icons);
                    images.truncate(bar);
                    PillContent {
                        images,
                        text: if over > 0 { format!("+{over}") } else { String::new() },
                        muted: true,
                        ..Default::default()
                    }
                }
            })
        }
    }

    fn cpu_label(pct: Option<u32>) -> String {
        match pct {
            Some(p) => tf!("ЦП {}%", "CPU {}%", tr: "CPU %{}", p),
            None => t!("ЦП –", "CPU –").to_string(),
        }
    }

    fn memory_label(pct: Option<u32>) -> String {
        match pct {
            Some(p) => tf!("ОЗУ {}%", "RAM {}%", ja: "メモリ {}%", zh: "内存 {}%", tw: "記憶體 {}%", ko: "메모리 {}%",
                tr: "RAM %{}", p),
            None => t!("ОЗУ –", "RAM –", ja: "メモリ –", zh: "内存 –", tw: "記憶體 –", ko: "메모리 –").to_string(),
        }
    }

    pub fn local_time() -> SYSTEMTIME {
        // SAFETY: plain value out.
        unsafe { GetLocalTime() }
    }

    fn memory_status() -> Option<MEMORYSTATUSEX> {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: `m` outlives the call and carries its size.
        unsafe { GlobalMemoryStatusEx(&mut m) }.ok().map(|()| m)
    }

    fn memory_load() -> Option<u32> {
        memory_status().map(|m| m.dwMemoryLoad)
    }

    fn cpu_times() -> Option<CpuTimes> {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: the three FILETIMEs outlive the call.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let n = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        Some(CpuTimes { idle: n(idle), kernel: n(kernel), user: n(user) })
    }

    /// `st` with a Windows date picture such as `ddd d MMM`, in the user's locale.
    fn format_date(st: &SYSTEMTIME, picture: &str) -> Option<String> {
        let picture = HSTRING::from(picture);
        let mut buf = [0u16; 128];
        // SAFETY: `st`, `picture` and `buf` outlive the call; a null locale name is the user's default locale.
        let n = unsafe { GetDateFormatEx(PCWSTR::null(), Default::default(), Some(st), &picture, Some(&mut buf), None) };
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    }

    /// Today with the date module's picture.
    fn date_text(format: &str) -> String {
        let now = local_time();
        format_date(&now, format).unwrap_or_else(|| format!("{:02}.{:02}", now.wDay, now.wMonth))
    }

    fn day(year: i32, month: u32, day: u32) -> SYSTEMTIME {
        SYSTEMTIME { wYear: year as u16, wMonth: month as u16, wDay: day as u16, ..Default::default() }
    }

    /// The user's first day of the week, 0 = Monday .. 6 = Sunday.
    fn first_weekday() -> u32 {
        let mut buf = [0u16; 4];
        // SAFETY: `buf` outlives the call; a null locale name is the user's default locale.
        let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut buf)) };
        if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]).trim().parse().unwrap_or(0) % 7 } else { 0 }
    }

    /// The calendar flyout's month, with today, names and week start from the user's locale.
    pub fn calendar_view(year: i32, month: u32) -> CalendarView {
        let now = local_time();
        // 1 January 2024 was a Monday: its week gives the names, Monday first.
        let weekday_names = std::array::from_fn(|i| format_date(&day(2024, 1, 1 + i as u32), "ddd").unwrap_or_default());
        CalendarView {
            year,
            month,
            today: (i32::from(now.wYear), u32::from(now.wMonth), u32::from(now.wDay)),
            first_weekday: first_weekday(),
            title: format_date(&day(year, month, 1), "MMMM yyyy").unwrap_or_else(|| format!("{month:02}.{year}")),
            weekday_names,
        }
    }

    /// The system flyout's lines.
    pub fn system_rows(sampler: &Sampler, cfg: &Config) -> Vec<SystemRow> {
        let mut rows = Vec::new();
        let cpu = sampler.cpu();
        rows.push(SystemRow {
            label: t!("Процессор", "Processor", ja: "プロセッサ", zh: "处理器", tw: "處理器", ko: "프로세서", de: "Prozessor",
                fr: "Processeur", es: "Procesador", pt: "Processador", cs: "Procesor", tr: "İşlemci").to_string(),
            value: cpu.map_or("–".to_string(), |p| format!("{p}%")),
            meter: Some((cpu.unwrap_or(0) as f32 / 100.0, load_paint(cpu, cfg.cpu.danger_percent))),
        });
        if let Some(m) = memory_status() {
            let used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
            let pct = Some(m.dwMemoryLoad);
            rows.push(SystemRow {
                label: t!("Память", "Memory", ja: "メモリ", zh: "内存", tw: "記憶體", ko: "메모리", de: "Arbeitsspeicher",
                    fr: "Mémoire", es: "Memoria", pt: "Memória", cs: "Paměť", tr: "Bellek").to_string(),
                value: tf!("{:.1} / {:.1} ГБ", "{:.1} / {:.1} GB", gib(used), gib(m.ullTotalPhys)),
                meter: Some((m.dwMemoryLoad as f32 / 100.0, load_paint(pct, cfg.memory.danger_percent))),
            });
        }
        // SAFETY: plain value out.
        let (d, h, min) = uptime_parts(unsafe { GetTickCount64() });
        rows.push(SystemRow {
            label: t!("Время работы", "Uptime", ja: "稼働時間", zh: "运行时间", tw: "運行時間", ko: "작동 시간",
                de: "Betriebszeit", fr: "Disponibilité", es: "Tiempo activo", pt: "Tempo ativo", cs: "Doba provozu",
                tr: "Çalışma süresi").to_string(),
            value: if d > 0 {
                tf!("{} д {} ч", "{}d {}h", d, h)
            } else {
                tf!("{} ч {} мин", "{}h {}m", h, min)
            },
            meter: None,
        });
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(seconds: bool, hour12: bool) -> ClockConfig {
        ClockConfig { seconds, hour12 }
    }

    #[test]
    fn clock_24h() {
        assert_eq!(clock_text(7, 5, 9, &clock(true, false)), "07:05:09");
        assert_eq!(clock_text(23, 59, 0, &clock(false, false)), "23:59");
    }

    #[test]
    fn clock_12h() {
        assert_eq!(clock_text(0, 5, 0, &clock(false, true)), "12:05 AM");
        assert_eq!(clock_text(12, 0, 7, &clock(true, true)), "12:00:07 PM");
        assert_eq!(clock_text(15, 30, 0, &clock(false, true)), "3:30 PM");
    }

    #[test]
    fn clock_template_is_widest_shape() {
        assert_eq!(clock_template(&clock(true, false)), "00:00:00");
        assert_eq!(clock_template(&clock(false, false)), "00:00");
        assert_eq!(clock_template(&clock(true, true)), "00:00:00 PM");
        assert_eq!(clock_template(&clock(false, true)), "00:00 PM");
    }

    #[test]
    fn cpu_load_between_samples() {
        let a = CpuTimes { idle: 1000, kernel: 1500, user: 500 };
        // kernel +600 (of which idle +250) and user +400: 1000 units passed, 750 of them busy
        let b = CpuTimes { idle: 1250, kernel: 2100, user: 900 };
        assert_eq!(cpu_percent(a, b), Some(75));
        assert_eq!(cpu_percent(a, a), None, "no time passed");
        assert_eq!(cpu_percent(b, a), None, "counters went back");
        let idle_all = CpuTimes { idle: 2000, kernel: 2500, user: 500 };
        assert_eq!(cpu_percent(a, idle_all), Some(0));
    }

    #[test]
    fn sizes_and_uptime() {
        assert_eq!(gib(16 << 30), 16.0);
        assert_eq!(uptime_parts(0), (0, 0, 0));
        assert_eq!(uptime_parts(((3 * 24 + 4) * 60 + 5) * 60_000 + 59_999), (3, 4, 5));
    }

    #[test]
    fn load_colors() {
        use crate::scene::Paint;
        assert_eq!(load_paint(Some(90), 85), Paint::Danger);
        assert_eq!(load_paint(Some(10), 85), Paint::Success);
        assert_eq!(load_paint(None, 85), Paint::Success);
    }

    #[test]
    fn danger_threshold() {
        assert!(!is_danger(84, 85));
        assert!(is_danger(85, 85));
        assert!(!is_danger(100, 101), "101 never warns");
    }
}
