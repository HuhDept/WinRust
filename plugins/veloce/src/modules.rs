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

#[cfg(windows)]
pub mod sys {
    use super::*;
    use crate::config::{Config, ModuleKind};
    use crate::palette::Palette;
    use crate::renderer::PillContent;
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Globalization::GetDateFormatEx;
    use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetSystemTimes;
    use windows::core::{HSTRING, PCWSTR};

    /// Reads what the modules show; keeps the previous processor sample for the load between two ticks.
    #[derive(Default)]
    pub struct Sampler {
        prev_cpu: Option<CpuTimes>,
        cpu: Option<u32>,
    }

    impl Sampler {
        /// One reading per tick, before the pills are built.
        pub fn tick(&mut self) {
            let now = cpu_times();
            self.cpu = match (self.prev_cpu, now) {
                (Some(p), Some(n)) => cpu_percent(p, n),
                _ => None,
            };
            self.prev_cpu = now;
        }

        pub fn pill(&self, kind: ModuleKind, cfg: &Config, palette: &Palette) -> PillContent {
            let s = &palette.surface;
            let load = |pct: Option<u32>, danger: u32, text: String, template: String| PillContent {
                text,
                dot: Some(match pct {
                    Some(p) if is_danger(p, danger) => s.danger,
                    _ => s.success,
                }),
                muted: true,
                width_template: Some(template),
            };
            match kind {
                ModuleKind::Launcher => PillContent {
                    text: t!("Пуск", "Start", ja: "スタート", pt: "Iniciar", zh: "开始", tw: "開始", ko: "시작",
                        cs: "Start", es: "Inicio", de: "Start", fr: "Démarrer", tr: "Başlat").to_string(),
                    dot: Some(s.accent),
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
            }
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

    fn memory_load() -> Option<u32> {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: `m` outlives the call and carries its size.
        unsafe { GlobalMemoryStatusEx(&mut m) }.ok().map(|()| m.dwMemoryLoad)
    }

    fn cpu_times() -> Option<CpuTimes> {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: the three FILETIMEs outlive the call.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let n = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        Some(CpuTimes { idle: n(idle), kernel: n(kernel), user: n(user) })
    }

    /// Today in the user's locale with a Windows date picture such as `ddd d MMM`.
    fn date_text(format: &str) -> String {
        let now = local_time();
        let picture = HSTRING::from(format);
        let mut buf = [0u16; 128];
        // SAFETY: `now`, `picture` and `buf` outlive the call; a null locale name is the user's default locale.
        let n = unsafe { GetDateFormatEx(PCWSTR::null(), Default::default(), Some(&now), &picture, Some(&mut buf), None) };
        if n <= 1 {
            return format!("{:02}.{:02}", now.wDay, now.wMonth);
        }
        String::from_utf16_lossy(&buf[..n as usize - 1])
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
    fn danger_threshold() {
        assert!(!is_danger(84, 85));
        assert!(is_danger(85, 85));
        assert!(!is_danger(100, 101), "101 never warns");
    }
}
