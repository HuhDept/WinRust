//! System monitor, storage and battery snapshots from a single low-frequency worker thread.

use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::{FILETIME, MAX_PATH};
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;
use winrust_common::widgets::Kind;
use super::sysio::{self, IoBytes};
use super::{lock, notify};

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// Drive letter with a colon, such as `"C:"`.
    pub letter: String,
    pub total: u64,
    pub free: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Batt {
    pub pct: u8,
    pub ac: bool,
    pub charging: bool,
    /// Seconds left while discharging, when Windows knows.
    pub secs: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sys {
    pub cpu: f32,
    /// The last 60 CPU samples (oldest first).
    pub cpu_hist: Vec<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub drives: Vec<Drive>,
    pub battery: Option<Batt>,
    /// Network and disk throughput in bytes per second.
    pub net_in: f32,
    pub net_out: f32,
    pub disk_read: f32,
    pub disk_write: f32,
}

static SNAP: Mutex<Option<Sys>> = Mutex::new(None);

pub fn snapshot() -> Option<Sys> {
    lock(&SNAP).clone()
}

pub fn start() {
    // Fill memory, drives and battery right away so the first frame never shows a blank RAM value;
    // CPU and rates settle after the worker's first two-second sample.
    let (mem_used, mem_total) = mem();
    let first = Sys {
        cpu: 0.0,
        cpu_hist: Vec::new(),
        mem_used,
        mem_total,
        drives: drives(),
        battery: battery(),
        net_in: 0.0,
        net_out: 0.0,
        disk_read: 0.0,
        disk_write: 0.0,
    };
    *lock(&SNAP) = Some(first);
    let _ = std::thread::Builder::new().name("widgets-sys".into()).spawn(run);
}

fn ft_u64(f: &FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

fn cpu_sample() -> (u64, u64) {
    let mut idle: FILETIME = unsafe { std::mem::zeroed() };
    let mut kernel: FILETIME = unsafe { std::mem::zeroed() };
    let mut user: FILETIME = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return (0, 0);
    }
    let total = ft_u64(&kernel) + ft_u64(&user);
    (ft_u64(&idle), total)
}

fn mem() -> (u64, u64) {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return (0, 0);
    }
    (m.ullTotalPhys.saturating_sub(m.ullAvailPhys), m.ullTotalPhys)
}

/// A fresh memory reading for the Boost card and post-clean feedback.
pub fn mem_now() -> (u64, u64) {
    mem()
}

fn drives() -> Vec<Drive> {
    const DRIVE_FIXED: u32 = 3;
    let mut out = Vec::new();
    let mut buf = [0u16; MAX_PATH as usize];
    let n = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
    if n == 0 || n as usize >= buf.len() {
        return out;
    }
    let mut start = 0usize;
    let mut i = 0usize;
    while i < n as usize {
        if buf[i] == 0 {
            if i > start {
                let root = &buf[start..=i];
                if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED {
                    let mut avail: u64 = 0;
                    let mut total: u64 = 0;
                    let mut free: u64 = 0;
                    if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) } != 0 && total > 0 {
                        let s = String::from_utf16_lossy(&buf[start..i]);
                        let s = s.trim_end_matches('\\');
                        out.push(Drive { letter: s.to_string(), total, free });
                    }
                }
            }
            start = i + 1;
        }
        i += 1;
    }
    out
}

fn battery() -> Option<Batt> {
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
        return None;
    }
    // 128: no system battery, 255: unknown
    if s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100 {
        return None;
    }
    let secs = (s.ACLineStatus == 0 && s.BatteryLifeTime != u32::MAX && s.BatteryLifeTime > 0).then_some(s.BatteryLifeTime);
    Some(Batt { pct: s.BatteryLifePercent, ac: s.ACLineStatus == 1, charging: s.BatteryFlag & 8 != 0, secs })
}

fn run() {
    let mut prev = cpu_sample();
    let mut last_drives = drives();
    let mut last_batt: Option<Batt> = None; // first sample notifies so the Battery widget hides/shows to match
    let mut posted: Option<(f32, u64, u64, usize)> = None; // cpu, mem used, mem total, drive count
    let mut posted_mem: Option<(u64, u64)> = None;
    let mut posted_io: Option<(f32, f32, f32, f32)> = None;
    let mut last_cpu = 0.0f32;
    let mut cpu_hist: Vec<f32> = Vec::new();
    let mut prev_io: IoBytes = sysio::io_sample();
    let mut prev_io_at = Instant::now();
    let mut first = true;
    let mut tick: u32 = 0;
    loop {
        super::idle_sleep(2000);
        if crate::app::paused() {
            prev = cpu_sample();
            prev_io = sysio::io_sample();
            prev_io_at = Instant::now();
            tick = 0;
            continue;
        }
        let (idle, total) = cpu_sample();
        let d_total = total.saturating_sub(prev.1);
        let d_idle = idle.saturating_sub(prev.0);
        prev = (idle, total);
        if d_total > 0 {
            let busy = d_total.saturating_sub(d_idle).min(d_total);
            let sample = (busy as f64 * 100.0 / d_total as f64) as f32;
            // light exponential smoothing so the ring does not jump between single samples
            last_cpu = if first { sample } else { last_cpu * 0.45 + sample * 0.55 };
        }
        last_cpu = last_cpu.clamp(0.0, 100.0);
        if cpu_hist.is_empty() {
            cpu_hist = vec![last_cpu; 60];
        } else {
            cpu_hist.push(last_cpu);
            if cpu_hist.len() > 60 {
                cpu_hist.remove(0);
            }
        }
        let (used, total_mem) = mem();
        let cur_io = sysio::io_sample();
        let dt = prev_io_at.elapsed().as_secs_f32();
        prev_io_at = Instant::now();
        let net_in = sysio::rate(cur_io.net_in, prev_io.net_in, dt);
        let net_out = sysio::rate(cur_io.net_out, prev_io.net_out, dt);
        let disk_read = sysio::rate(cur_io.disk_read, prev_io.disk_read, dt);
        let disk_write = sysio::rate(cur_io.disk_write, prev_io.disk_write, dt);
        prev_io = cur_io;
        tick += 1;
        let mut storage_changed = false;
        if tick.is_multiple_of(15) {
            let d = drives();
            if d != last_drives {
                last_drives = d;
                storage_changed = true;
            }
        }
        let batt = battery();
        let batt_changed = batt != last_batt;
        let io_changed = match posted_io {
            None => true,
            Some((ni, no, dr, dw)) => {
                (ni - net_in).abs() > 4096.0 || (no - net_out).abs() > 4096.0 || (dr - disk_read).abs() > 4096.0 || (dw - disk_write).abs() > 4096.0
            }
        };
        let sys_changed = match posted {
            None => true,
            Some((cpu, mu, mt, dn)) => {
                (cpu - last_cpu).abs() >= 1.0 || mu != used || mt != total_mem || dn != last_drives.len() || storage_changed || io_changed
            }
        };
        let out = Sys {
            cpu: last_cpu,
            cpu_hist: cpu_hist.clone(),
            mem_used: used,
            mem_total: total_mem,
            drives: last_drives.clone(),
            battery: batt,
            net_in,
            net_out,
            disk_read,
            disk_write,
        };
        *lock(&SNAP) = Some(out);
        first = false;
        if sys_changed {
            posted = Some((last_cpu, used, total_mem, last_drives.len()));
            posted_io = Some((net_in, net_out, disk_read, disk_write));
            notify(Kind::System);
        }
        if posted_mem != Some((used, total_mem)) {
            posted_mem = Some((used, total_mem));
            notify(Kind::Cleanup);
        }
        if storage_changed || tick == 1 {
            notify(Kind::Storage);
        }
        if batt_changed {
            last_batt = batt;
            notify(Kind::Battery);
        }
    }
}

/// Formats bytes as GB (or TB above 1000 GB) with a sensible number of decimals.
pub fn fmt_size(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1000.0 {
        format!("{:.2} TB", gb / 1024.0)
    } else if gb >= 100.0 {
        format!("{gb:.0} GB")
    } else {
        format!("{gb:.1} GB")
    }
}

/// Splits seconds into whole hours and minutes (rounded down).
pub fn hm(secs: u32) -> (u32, u32) {
    (secs / 3600, (secs % 3600) / 60)
}

/// Whole percent of `part` in `whole` (0 when `whole` is 0).
pub fn pct(part: u64, whole: u64) -> f32 {
    if whole == 0 { 0.0 } else { (part as f64 * 100.0 / whole as f64).clamp(0.0, 100.0) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_and_percents() {
        assert_eq!(fmt_size(512 * 1024 * 1024 * 1024), "512 GB");
        assert_eq!(fmt_size(120 * 1024 * 1024 * 1024), "120 GB");
        assert_eq!(fmt_size(16 * 1024 * 1024 * 1024), "16.0 GB");
        assert_eq!(fmt_size(2 * 1024 * 1024 * 1024 * 1024), "2.00 TB");
        assert_eq!(pct(1, 4), 25.0);
        assert_eq!(pct(1, 0), 0.0);
        assert_eq!((hm(0), hm(59), hm(3600), hm(7325)), ((0, 0), (0, 0), (1, 0), (2, 2)));
    }
}
