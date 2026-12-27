//! Lightweight native Windows telemetry sampler (CPU, RAM, drives, battery, network + WARP).

use crate::weather_api::{WeatherData, fetch_weather};
use std::collections::VecDeque;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub name: String,
    pub used_pct: f64,
    pub free_gb: f64,
}

#[derive(Clone, Debug, Default)]
pub struct TelemetrySnapshot {
    pub cpu_pct: f64,
    pub cpu_hist: Vec<f64>,
    pub ram_pct: f64,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub has_battery: bool,
    pub battery_pct: u8,
    pub is_charging: bool,
    pub battery_secs: i32,
    pub net_down_kbps: f64,
    pub net_up_kbps: f64,
    pub vpn_active: bool,
    pub drives: Vec<DriveInfo>,
    pub weather: WeatherData,
}

pub struct TelemetryService {
    prev_idle: u64,
    prev_kern: u64,
    prev_user: u64,
    prev_rx: u64,
    prev_tx: u64,
    prev_net_at: Instant,
    cpu_hist: VecDeque<f64>,
    weather: Arc<Mutex<WeatherData>>,
    last_weather_req: Option<Instant>,
    fetching: Arc<Mutex<bool>>,
    pub latest: TelemetrySnapshot,
}

impl TelemetryService {
    pub fn new() -> Self {
        let mut s = Self {
            prev_idle: 0,
            prev_kern: 0,
            prev_user: 0,
            prev_rx: 0,
            prev_tx: 0,
            prev_net_at: Instant::now(),
            cpu_hist: VecDeque::from(vec![0.0; 32]),
            weather: Arc::new(Mutex::new(WeatherData::default())),
            last_weather_req: None,
            fetching: Arc::new(Mutex::new(false)),
            latest: TelemetrySnapshot::default(),
        };
        let _ = s.sample_cpu();
        let _ = s.sample_net();
        s
    }

    pub fn sample(&mut self, city: &str) -> TelemetrySnapshot {
        let cpu = self.sample_cpu();
        self.cpu_hist.pop_front();
        self.cpu_hist.push_back(cpu);
        let (ram_pct, ram_used, ram_total) = sample_ram();
        let (has_bat, bat_pct, charging, bat_secs) = sample_battery();
        let (down, up, vpn) = self.sample_net();
        let drives = sample_drives();

        if self.last_weather_req.is_none_or(|t| t.elapsed() >= Duration::from_secs(900)) {
            self.request_weather(city, false);
        }
        let weather = self.weather.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.latest = TelemetrySnapshot {
            cpu_pct: cpu,
            cpu_hist: self.cpu_hist.iter().copied().collect(),
            ram_pct,
            ram_used_gb: ram_used,
            ram_total_gb: ram_total,
            has_battery: has_bat,
            battery_pct: bat_pct,
            is_charging: charging,
            battery_secs: bat_secs,
            net_down_kbps: down,
            net_up_kbps: up,
            vpn_active: vpn,
            drives,
            weather,
        };
        self.latest.clone()
    }

    pub fn request_weather(&mut self, city: &str, force: bool) {
        if !force && self.last_weather_req.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return;
        }
        let mut guard = self.fetching.lock().unwrap_or_else(|e| e.into_inner());
        if *guard { return; }
        *guard = true;
        drop(guard);
        self.last_weather_req = Some(Instant::now());

        let city_owned = city.trim().to_string();
        let out = self.weather.clone();
        let flag = self.fetching.clone();
        std::thread::spawn(move || {
            if let Some(mut data) = fetch_weather(&city_owned) {
                let mut w = out.lock().unwrap_or_else(|e| e.into_inner());
                data.rev = w.rev + 1;
                *w = data;
            }
            *flag.lock().unwrap_or_else(|e| e.into_inner()) = false;
        });
    }

    fn sample_cpu(&mut self) -> f64 {
        unsafe {
            let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
            let (mut idl, mut krn, mut usr) = (z, z, z);
            if GetSystemTimes(&mut idl, &mut krn, &mut usr) == 0 { return 0.0; }
            let i = ((idl.dwHighDateTime as u64) << 32) | idl.dwLowDateTime as u64;
            let k = ((krn.dwHighDateTime as u64) << 32) | krn.dwLowDateTime as u64;
            let u = ((usr.dwHighDateTime as u64) << 32) | usr.dwLowDateTime as u64;
            let di = i.saturating_sub(self.prev_idle);
            let dt = k.saturating_sub(self.prev_kern) + u.saturating_sub(self.prev_user);
            self.prev_idle = i; self.prev_kern = k; self.prev_user = u;
            if dt == 0 { 0.0 } else { (((dt.saturating_sub(di)) as f64 / dt as f64) * 100.0).clamp(0.0, 100.0) }
        }
    }

    fn sample_net(&mut self) -> (f64, f64, bool) {
        let (mut rx_sum, mut tx_sum, mut vpn) = (0u64, 0u64, false);
        unsafe {
            let mut tbl: *mut MIB_IF_TABLE2 = null_mut();
            if GetIfTable2(&mut tbl) == 0 && !tbl.is_null() {
                let rows = std::slice::from_raw_parts((*tbl).Table.as_ptr(), (*tbl).NumEntries as usize);
                for r in rows {
                    if r.OperStatus == 1 && r.Type != 24 {
                        rx_sum = rx_sum.saturating_add(r.InOctets);
                        tx_sum = tx_sum.saturating_add(r.OutOctets);
                        let desc = String::from_utf16_lossy(&r.Description).to_ascii_lowercase();
                        if desc.contains("cloudflare") || desc.contains("warp") || desc.contains("wireguard") || desc.contains("vpn") {
                            vpn = true;
                        }
                    }
                }
                FreeMibTable(tbl.cast());
            }
        }
        let dt = self.prev_net_at.elapsed().as_secs_f64().max(0.2);
        let down = if self.prev_rx == 0 { 0.0 } else { rx_sum.saturating_sub(self.prev_rx) as f64 / 1024.0 / dt };
        let up = if self.prev_tx == 0 { 0.0 } else { tx_sum.saturating_sub(self.prev_tx) as f64 / 1024.0 / dt };
        self.prev_rx = rx_sum; self.prev_tx = tx_sum; self.prev_net_at = Instant::now();
        (down, up, vpn)
    }
}

fn sample_ram() -> (f64, f64, f64) {
    unsafe {
        let mut st: MEMORYSTATUSEX = std::mem::zeroed();
        st.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut st) == 0 || st.ullTotalPhys == 0 { return (0.0, 0.0, 0.0); }
        let total = st.ullTotalPhys as f64 / 1073741824.0;
        let used = (st.ullTotalPhys.saturating_sub(st.ullAvailPhys)) as f64 / 1073741824.0;
        (st.dwMemoryLoad as f64, used, total)
    }
}

fn sample_battery() -> (bool, u8, bool, i32) {
    unsafe {
        let mut st: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut st) == 0 || (st.BatteryFlag & 128) != 0 || st.BatteryLifePercent > 100 {
            return (false, 100, true, -1);
        }
        (true, st.BatteryLifePercent, st.ACLineStatus == 1 || (st.BatteryFlag & 8) != 0, st.BatteryLifeTime as i32)
    }
}

fn sample_drives() -> Vec<DriveInfo> {
    let mut out = Vec::new();
    let mut buf = [0u16; 256];
    let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
    for chunk in buf[..len.min(buf.len())].split(|&c| c == 0) {
        if chunk.len() < 3 { continue; }
        let mut root = chunk.to_vec();
        root.push(0);
        if unsafe { GetDriveTypeW(root.as_ptr()) } != 3 { continue; }
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) } != 0 && total > 0 {
            out.push(DriveInfo {
                name: String::from_utf16_lossy(&chunk[..2]),
                used_pct: ((total - free) as f64 / total as f64) * 100.0,
                free_gb: free as f64 / 1073741824.0,
            });
        }
    }
    out
}
