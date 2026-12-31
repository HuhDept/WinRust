//! The Win32 side of the mod language (script.rs decides what a mod may do; this only does it). Lives in rs-launcher,
//! which runs with the user's normal rights: a mod can never reach more than the user's own programs.
use super::*;
use script::{Host, Win};
use std::time::Duration;
use windows_sys::Win32::System::{
    Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
    SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    Threading::GetSystemTimes,
};

pub struct WinHost;

fn win_of(h: HWND) -> Option<Win> {
    unsafe {
        if h.is_null() || IsWindow(h) == 0 {
            return None;
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        let exe = winrust_common::proc::exe_name(pid).unwrap_or_default();
        let app = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(&exe).to_string();
        Some(Win { hwnd: h as i64, title: String::from_utf16_lossy(&buf[..n]), app, pid: pid as i64 })
    }
}

/// A window someone would call "a window": visible, top level, has a title, not a tool window, not cloaked (other
/// desktops, suspended Store apps), not one of ours.
unsafe fn real_window(h: HWND) -> bool {
    let mut cloaked = 0u32;
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    let hidden = windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute(h, 14, &mut cloaked as *mut _ as _, 4) == 0 && cloaked != 0; // DWMWA_CLOAKED
    IsWindowVisible(h) != 0
        && !hidden
        && GetWindow(h, GW_OWNER).is_null()
        && GetWindowTextLengthW(h) > 0
        && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
        && pid != std::process::id()
}

pub fn is_real_window(h: HWND) -> bool {
    unsafe { real_window(h) }
}

unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> windows_sys::core::BOOL {
    if real_window(h) {
        (*(lp as *mut Vec<HWND>)).push(h);
    }
    1
}

/// "Win+Shift+D", "Ctrl+V", "Alt+F4", "Enter": modifiers then one key.
fn combo_keys(s: &str) -> Option<Vec<u16>> {
    let mut v = vec![];
    for p in s.split('+').map(str::trim) {
        v.push(match p.to_ascii_lowercase().as_str() {
            "win" => VK_LWIN,
            "ctrl" | "control" => VK_CONTROL,
            "alt" => VK_MENU,
            "shift" => VK_SHIFT,
            k => winrust_common::mods::combo(&format!("ctrl+{k}"))?.1 as u16, // the key names mods already know
        });
    }
    (!v.is_empty()).then_some(v)
}

fn send(keys: &[(u16, bool)]) {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&(vk, up)| {
            let mut i: INPUT = unsafe { zeroed() };
            i.r#type = INPUT_KEYBOARD;
            i.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
            i
        })
        .collect();
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
}

pub fn type_unicode(text: &str) {
    let mut inputs = vec![];
    for u in text.encode_utf16() {
        for up in [false, true] {
            let mut i: INPUT = unsafe { zeroed() };
            i.r#type = INPUT_KEYBOARD;
            i.Anonymous.ki = KEYBDINPUT { wVk: 0, wScan: u, dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
            inputs.push(i);
        }
    }
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
}

pub fn backspaces(n: usize) {
    let keys: Vec<(u16, bool)> = (0..n).flat_map(|_| [(VK_BACK, false), (VK_BACK, true)]).collect();
    send(&keys);
}

fn ft(f: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

/// What `cpu()` measured last: the counters then, when that was, and the percentage.
struct CpuSample {
    idle: u64,
    total: u64,
    at: Instant,
    share: f64,
}

/// Percent busy since the last sample (the first one compares with the boot). A call within 250 ms of it gets the same
/// number: blocks run at the same moment, and the counters have hardly moved in between.
fn busy_share(last: &mut Option<CpuSample>, idle: u64, total: u64, now: Instant) -> f64 {
    if let Some(s) = last.as_ref().filter(|s| now.duration_since(s.at) < Duration::from_millis(250)) {
        return s.share;
    }
    let (idle0, total0) = last.as_ref().map_or((0, 0), |s| (s.idle, s.total));
    let (di, dt) = (idle.saturating_sub(idle0), total.saturating_sub(total0));
    let share = if dt == 0 { 0.0 } else { 100.0 * (1.0 - di as f64 / dt as f64) };
    *last = Some(CpuSample { idle, total, at: now, share });
    share
}

/// Extracts the first `NN%` percentage from an alert string, or -1 if none is present.
fn extract_pct(s: &str) -> i32 {
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'%' && i > 0 {
            let mut start = i;
            while start > 0 && bytes[start - 1].is_ascii_digit() {
                start -= 1;
            }
            if start < i {
                if let Ok(v) = s[start..i].parse::<i32>() {
                    return v.clamp(0, 100);
                }
            }
        }
    }
    -1
}

/// Routes single-line mod alerts to topbar's animated Dynamic Island HUD instead of a modal popup.
fn try_island_say(_title: &str, text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.contains('\n') {
        return false;
    }
    let has_island = unsafe { !FindWindowW(wide("topbar_island").as_ptr(), null()).is_null() };
    if !has_island {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    let pct = extract_pct(trimmed);
    let (icon, accent_rgb, level, ms) = if low.contains("charger connected") || low.contains("charging") || low.contains("charge limit") {
        ("charging", 0x34C759, pct, 3200)
    } else if low.contains("critical battery") {
        ("battery_crit", 0xFF453A, pct, 4500)
    } else if low.contains("battery is low") || low.contains("low battery") {
        ("battery_low", 0xFF9F0A, pct, 4000)
    } else if low.contains("charger disconnected") || low.contains("on battery") || low.contains("battery") {
        ("battery", 0x64D2FF, pct, 3200)
    } else if low.contains("cpu") {
        ("cpu", 0xFF9F0A, pct, 3600)
    } else if low.contains("gpu") {
        ("gpu", 0xBF5AF2, pct, 3600)
    } else if low.contains("download") || low.contains("network") {
        ("net", 0x0A84FF, -1, 3200)
    } else {
        ("bell", 0, pct, 3000)
    };
    let seq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_millis() as u64);
    let alert = winrust_common::mods::IslandAlert {
        seq,
        icon: icon.to_string(),
        accent_rgb,
        level,
        ms,
        text: trimmed.to_string(),
    };
    winrust_common::mods::write_island_alert(&alert).is_ok()
}

impl Host for WinHost {
    fn open(&self, t: &str) {
        unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(t).as_ptr(), null(), null(), SW_SHOWNORMAL) };
    }
    fn say(&self, title: &str, text: &str) {
        if try_island_say(title, text) {
            return;
        }
        unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND) };
    }
    fn copy(&self, t: &str) {
        unsafe { set_clip(t) }
    }
    fn paste(&self) -> String {
        unsafe { get_clip() }
    }
    fn now(&self) -> String {
        let mut t: SYSTEMTIME = unsafe { zeroed() };
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    fn windows(&self) -> Vec<Win> {
        let mut v: Vec<HWND> = vec![];
        unsafe { EnumWindows(Some(collect), &mut v as *mut _ as LPARAM) };
        v.into_iter().filter_map(win_of).collect()
    }
    fn active(&self) -> Option<Win> {
        win_of(unsafe { GetForegroundWindow() })
    }
    fn win_op(&self, hwnd: i64, op: &str, arg: &str, n: [i64; 4]) -> bool {
        let h = hwnd as HWND;
        unsafe {
            if IsWindow(h) == 0 {
                return false;
            }
            let place = |x: i32, y: i32, w: i32, ht: i32| {
                ShowWindow(h, SW_RESTORE); // a maximized window ignores a new position
                SetWindowPos(h, null_mut(), x, y, w, ht, SWP_NOZORDER | SWP_NOACTIVATE) != 0
            };
            match op {
                "focus" => {
                    if IsIconic(h) != 0 {
                        ShowWindow(h, SW_RESTORE);
                    }
                    winrust_common::fg::force(h);
                    true
                }
                "close" => PostMessageW(h, WM_CLOSE, 0, 0) != 0,
                "minimize" => ShowWindow(h, SW_MINIMIZE) != 0,
                "maximize" => ShowWindow(h, SW_MAXIMIZE) != 0,
                "restore" => ShowWindow(h, SW_RESTORE) != 0,
                "move" => place(n[0] as i32, n[1] as i32, n[2] as i32, n[3] as i32),
                "snap" => {
                    let mut mi: MONITORINFO = zeroed();
                    mi.cbSize = size_of::<MONITORINFO>() as u32;
                    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
                    let r = mi.rcWork;
                    let (w, ht) = (r.right - r.left, r.bottom - r.top);
                    match arg {
                        "left" => place(r.left, r.top, w / 2, ht),
                        "right" => place(r.left + w / 2, r.top, w - w / 2, ht),
                        "top" => place(r.left, r.top, w, ht / 2),
                        "bottom" => place(r.left, r.top + ht / 2, w, ht - ht / 2),
                        _ => ShowWindow(h, SW_MAXIMIZE) != 0,
                    }
                }
                _ => false,
            }
        }
    }
    fn cpu(&self) -> f64 {
        static LAST: std::sync::Mutex<Option<CpuSample>> = std::sync::Mutex::new(None);
        let (mut idle, mut kernel, mut user) = unsafe { (zeroed(), zeroed(), zeroed()) };
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return 0.0;
        }
        busy_share(&mut LAST.lock().unwrap(), ft(idle), ft(kernel) + ft(user), Instant::now())
    }
    fn ram(&self) -> f64 {
        let mut m: MEMORYSTATUSEX = unsafe { zeroed() };
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 { 0.0 } else { m.dwMemoryLoad as f64 }
    }
    fn battery(&self) -> i64 {
        let mut p: SYSTEM_POWER_STATUS = unsafe { zeroed() };
        if unsafe { GetSystemPowerStatus(&mut p) } == 0 || p.BatteryLifePercent == 255 { -1 } else { p.BatteryLifePercent as i64 }
    }
    fn charging(&self) -> bool {
        let mut p: SYSTEM_POWER_STATUS = unsafe { zeroed() };
        unsafe { GetSystemPowerStatus(&mut p) != 0 && p.BatteryLifePercent != 255 && p.ACLineStatus == 1 }
    }
    fn gpu(&self) -> i64 {
        sys_metrics::gpu_load()
    }
    fn vram(&self) -> i64 {
        sys_metrics::vram_load()
    }
    fn net_down(&self) -> i64 {
        sys_metrics::net_rates().0
    }
    fn net_up(&self) -> i64 {
        sys_metrics::net_rates().1
    }
    fn ram_used_mb(&self) -> i64 {
        let mut m: MEMORYSTATUSEX = unsafe { zeroed() };
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 { 0 } else { (m.ullTotalPhys.saturating_sub(m.ullAvailPhys) / 1_048_576) as i64 }
    }
    fn ram_total_mb(&self) -> i64 {
        let mut m: MEMORYSTATUSEX = unsafe { zeroed() };
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 { 0 } else { (m.ullTotalPhys / 1_048_576) as i64 }
    }
    fn vram_used_mb(&self) -> i64 {
        sys_metrics::vram_info().1
    }
    fn vram_total_mb(&self) -> i64 {
        sys_metrics::vram_info().2
    }
    fn gpu_name(&self) -> String {
        sys_metrics::primary_gpu_name()
    }
    fn net_total_rx(&self) -> i64 {
        sys_metrics::net_totals().0
    }
    fn net_total_tx(&self) -> i64 {
        sys_metrics::net_totals().1
    }
    fn uptime_secs(&self) -> i64 {
        (unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } / 1000) as i64
    }
    fn theme_dark(&self) -> bool {
        !winrust_common::style::style().light()
    }
    fn disk_busy(&self) -> i64 {
        sys_metrics::disk_load()
    }
    fn gpu_temp(&self) -> i64 {
        sys_metrics::thermal_power().gpu_temp
    }
    fn cpu_temp(&self) -> i64 {
        sys_metrics::thermal_power().cpu_temp
    }
    fn cpu_power_mw(&self) -> i64 {
        sys_metrics::thermal_power().cpu_power_mw
    }
    fn gpu_power_mw(&self) -> i64 {
        sys_metrics::thermal_power().gpu_power_mw
    }
    fn mobo_temp(&self) -> i64 {
        sys_metrics::thermal_power().mobo_temp
    }
    fn mobo_power_mw(&self) -> i64 {
        sys_metrics::thermal_power().mobo_power_mw
    }
    fn sys_temp(&self) -> i64 {
        sys_metrics::thermal_power().sys_temp
    }
    fn sys_power_mw(&self) -> i64 {
        sys_metrics::thermal_power().sys_power_mw
    }
    fn battery_eta_mins(&self) -> i64 {
        let mut p: SYSTEM_POWER_STATUS = unsafe { zeroed() };
        if unsafe { GetSystemPowerStatus(&mut p) } == 0 || p.BatteryLifePercent == 255 || p.ACLineStatus == 1 || p.BatteryLifeTime == u32::MAX {
            -1
        } else {
            (p.BatteryLifeTime / 60) as i64
        }
    }
    fn net_adapter(&self) -> String {
        sys_metrics::net_meta().0
    }
    fn net_link_speed_mbps(&self) -> i64 {
        sys_metrics::net_meta().1
    }
    fn media(&self, op: &str) {
        let vk = match op {
            "play_pause" => VK_MEDIA_PLAY_PAUSE,
            "next_track" => VK_MEDIA_NEXT_TRACK,
            "previous_track" => VK_MEDIA_PREV_TRACK,
            "volume_up" => VK_VOLUME_UP,
            "volume_down" => VK_VOLUME_DOWN,
            _ => VK_VOLUME_MUTE,
        };
        send(&[(vk, false), (vk, true)]);
    }
    fn keys(&self, combo: &str) -> bool {
        let Some(k) = combo_keys(combo) else { return false };
        let mut seq: Vec<(u16, bool)> = k.iter().map(|&v| (v, false)).collect();
        seq.extend(k.iter().rev().map(|&v| (v, true)));
        send(&seq);
        true
    }
    fn type_text(&self, text: &str) {
        type_unicode(text);
    }
    fn fetch(&self, url: &str) -> Option<String> {
        winrust_common::mods::fetch(url)
    }
}

/// Lightweight off-thread cached samplers for GPU, VRAM and network speed so widget ticks never block.
mod sys_metrics {
    use super::wide;
    use std::collections::HashMap;
    use std::ptr::{null, null_mut};
    use std::sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::{Duration, Instant};

    const REFRESH_MS: u64 = 900;
    const REAL_VRAM_MIN: u64 = 256 * 1024 * 1024;

    #[derive(Clone)]
    struct AdapterMem {
        luid: (u32, i32),
        name: String,
        dedicated: u64,
        shared: u64,
    }

    fn spawn_refresh(busy: &'static AtomicBool, f: impl FnOnce() + Send + 'static) {
        if busy.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
            let _ = std::thread::Builder::new().name("mod-metrics".into()).spawn(move || {
                struct Reset(&'static AtomicBool);
                impl Drop for Reset {
                    fn drop(&mut self) {
                        self.0.store(false, Ordering::Release);
                    }
                }
                let _reset = Reset(busy);
                f();
            });
        }
    }

    unsafe fn pdh_array(counter: usize) -> Vec<(String, f64)> {
        use windows_sys::Win32::System::Performance::*;
        let (mut size, mut count) = (0u32, 0u32);
        if PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut size, &mut count, null_mut()) != PDH_MORE_DATA || size == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u64; size as usize / 8 + 8];
        let buf_bytes = buf.len() * std::mem::size_of::<u64>();
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
            return Vec::new();
        }
        let max_items = buf_bytes / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let buf_start = buf.as_ptr() as usize;
        let buf_end = buf_start + buf_bytes;
        (0..(count as usize).min(max_items))
            .filter_map(|i| {
                let it = &*items.add(i);
                if it.szName.is_null() || (it.FmtValue.CStatus != 0 && it.FmtValue.CStatus != 1) {
                    return None;
                }
                let name_addr = it.szName as usize;
                if name_addr < buf_start || name_addr >= buf_end {
                    return None;
                }
                let max_u16 = (buf_end - name_addr) / 2;
                let n = (0..max_u16).take_while(|&n| *it.szName.add(n) != 0).count();
                Some((String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, n)), it.FmtValue.Anonymous.doubleValue))
            })
            .collect()
    }

    fn busiest_engine(items: impl Iterator<Item = (String, f64)>) -> i64 {
        let mut sum = HashMap::new();
        for (name, v) in items {
            if !v.is_finite() || v < 0.0 {
                continue;
            }
            let engine = name.find("luid_").map_or(name.as_str(), |i| &name[i..]).to_string();
            *sum.entry(engine).or_insert(0.0) += v;
        }
        sum.into_values().fold(0.0, f64::max).clamp(0.0, 100.0).round() as i64
    }

    fn gpu_sample() -> i64 {
        use windows_sys::Win32::System::Performance::*;
        static QUERY: OnceLock<Option<(usize, usize)>> = OnceLock::new();
        let &Some((query, counter)) = QUERY.get_or_init(|| unsafe {
            let (mut q, mut c) = (null_mut(), null_mut());
            let path = wide(r"\GPU Engine(*)\Utilization Percentage");
            if PdhOpenQueryW(null(), 0, &mut q) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) != 0 {
                PdhCloseQuery(q);
                return None;
            }
            let _ = PdhCollectQueryData(q); // prime delta counter
            Some((q as usize, c as usize))
        }) else {
            return -1;
        };
        unsafe {
            if PdhCollectQueryData(query as _) != 0 {
                return -1;
            }
            busiest_engine(pdh_array(counter).into_iter())
        }
    }

    pub(super) fn gpu_load() -> i64 {
        static CACHE: Mutex<Option<(Instant, i64)>> = Mutex::new(None);
        static BUSY: AtomicBool = AtomicBool::new(false);
        let cur = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let stale = cur.is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(REFRESH_MS));
        if stale {
            spawn_refresh(&BUSY, || {
                let v = gpu_sample();
                *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
            });
        }
        cur.map_or(0, |(_, v)| v)
    }

    fn dxgi_adapters() -> Vec<AdapterMem> {
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_REMOTE, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
        let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return Vec::new() };
        let skip_flags = DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 | DXGI_ADAPTER_FLAG_REMOTE.0 as u32;
        let mut out = Vec::new();
        for i in 0.. {
            let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
            let Ok(d) = (unsafe { adapter.GetDesc1() }) else { continue };
            if d.Flags & skip_flags != 0 {
                continue;
            }
            let luid = (d.AdapterLuid.LowPart, d.AdapterLuid.HighPart);
            if out.iter().any(|a: &AdapterMem| a.luid == luid) {
                continue;
            }
            let end = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
            let name = String::from_utf16_lossy(&d.Description[..end]).trim().to_string();
            out.push(AdapterMem { luid, name, dedicated: d.DedicatedVideoMemory as u64, shared: d.SharedSystemMemory as u64 });
        }
        out
    }

    fn cached_adapters() -> Vec<AdapterMem> {
        static CACHE: Mutex<Vec<AdapterMem>> = Mutex::new(Vec::new());
        let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_empty() {
            *guard = dxgi_adapters();
        }
        guard.clone()
    }

    fn parse_luid(name: &str) -> Option<(u32, i32)> {
        let rest = name.split("luid_").nth(1)?;
        let mut it = rest.split('_');
        fn strip_hex(s: &str) -> Option<&str> {
            s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
        }
        let high = u32::from_str_radix(strip_hex(it.next()?)?, 16).ok()?;
        let low = u32::from_str_radix(strip_hex(it.next()?)?, 16).ok()?;
        Some((low, high as i32))
    }

    fn luid_bytes(items: impl IntoIterator<Item = (String, f64)>) -> HashMap<(u32, i32), u64> {
        let mut out = HashMap::new();
        for (name, v) in items {
            if !v.is_finite() || v <= 0.0 {
                continue;
            }
            if let Some(luid) = parse_luid(&name) {
                let entry = out.entry(luid).or_insert(0u64);
                *entry = entry.saturating_add(v.round() as u64);
            }
        }
        out
    }

    fn pct(used: u64, total: u64) -> i64 {
        if total == 0 {
            return 0;
        }
        ((used as u128 * 100 + total as u128 / 2) / total as u128).min(100) as i64
    }

    fn vram_sample_info() -> (i64, i64, i64) {
        use windows_sys::Win32::System::Performance::*;
        static QUERY: OnceLock<Option<(usize, usize, Option<usize>)>> = OnceLock::new();
        let &Some((query, ded_c, shr_c)) = QUERY.get_or_init(|| unsafe {
            let (mut q, mut ded, mut shr) = (null_mut(), null_mut(), null_mut());
            let ded_path = wide(r"\GPU Adapter Memory(*)\Dedicated Usage");
            let shr_path = wide(r"\GPU Adapter Memory(*)\Shared Usage");
            if PdhOpenQueryW(null(), 0, &mut q) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(q, ded_path.as_ptr(), 0, &mut ded) != 0 {
                PdhCloseQuery(q);
                return None;
            }
            let shr_opt = (PdhAddEnglishCounterW(q, shr_path.as_ptr(), 0, &mut shr) == 0).then_some(shr as usize);
            Some((q as usize, ded as usize, shr_opt))
        }) else {
            return (-1, 0, 0);
        };
        let adapters = cached_adapters();
        if adapters.is_empty() {
            return (-1, 0, 0);
        }
        unsafe {
            if PdhCollectQueryData(query as _) != 0 {
                return (-1, 0, 0);
            }
            let ded = luid_bytes(pdh_array(ded_c));
            let max_ded = adapters.iter().map(|a| a.dedicated).max().unwrap_or(0);
            if max_ded >= REAL_VRAM_MIN {
                let min_ded = max_ded / 2;
                adapters
                    .iter()
                    .filter(|a| a.dedicated >= min_ded)
                    .map(|a| {
                        let used = ded.get(&a.luid).copied().unwrap_or(0);
                        (pct(used, a.dedicated), (used / 1_048_576) as i64, (a.dedicated / 1_048_576) as i64)
                    })
                    .max_by_key(|x| x.0)
                    .unwrap_or((0, 0, 0))
            } else {
                let shr = shr_c.map(|c| luid_bytes(pdh_array(c))).unwrap_or_default();
                adapters
                    .iter()
                    .filter(|a| a.shared > 0)
                    .map(|a| {
                        let used = shr.get(&a.luid).copied().unwrap_or(0);
                        (pct(used, a.shared), (used / 1_048_576) as i64, (a.shared / 1_048_576) as i64)
                    })
                    .max_by_key(|x| x.0)
                    .unwrap_or((0, 0, 0))
            }
        }
    }

    pub(super) fn vram_info() -> (i64, i64, i64) {
        static CACHE: Mutex<Option<(Instant, (i64, i64, i64))>> = Mutex::new(None);
        static BUSY: AtomicBool = AtomicBool::new(false);
        let cur = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let stale = cur.is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(REFRESH_MS));
        if stale {
            spawn_refresh(&BUSY, || {
                let v = vram_sample_info();
                *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
            });
        }
        cur.map_or((0, 0, 0), |(_, v)| v)
    }

    pub(super) fn vram_load() -> i64 {
        vram_info().0
    }

    pub(super) fn primary_gpu_name() -> String {
        let adapters = cached_adapters();
        adapters
            .into_iter()
            .max_by_key(|a| (a.dedicated, a.shared))
            .map(|a| a.name)
            .unwrap_or_default()
    }

    fn read_octets() -> (u64, u64, String, i64) {
        use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
        let mut t: *mut MIB_IF_TABLE2 = null_mut();
        let (mut rx, mut tx) = (0u64, 0u64);
        let mut best_name = String::new();
        let mut best_link = 0u64;
        let mut best_traffic = 0u64;
        unsafe {
            if GetIfTable2(&mut t) != 0 || t.is_null() {
                return (0, 0, String::new(), 0);
            }
            let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
            for r in rows.iter().filter(|r| r.OperStatus == 1 && r.InterfaceAndOperStatusFlags._bitfield & 1 != 0) {
                rx += r.InOctets;
                tx += r.OutOctets;
                let tot = r.InOctets.saturating_add(r.OutOctets);
                let link = r.ReceiveLinkSpeed.max(r.TransmitLinkSpeed);
                if tot > best_traffic || (best_name.is_empty() && link > 0) {
                    best_traffic = tot;
                    best_link = link;
                    let end = r.Alias.iter().position(|&c| c == 0).unwrap_or(r.Alias.len());
                    best_name = String::from_utf16_lossy(&r.Alias[..end]).trim().to_string();
                }
            }
            FreeMibTable(t as _);
        }
        (rx, tx, best_name, (best_link / 1_000_000) as i64)
    }

    struct NetCache {
        at: Instant,
        start_rx: u64,
        start_tx: u64,
        rx: u64,
        tx: u64,
        down: i64,
        up: i64,
        adapter: String,
        link_mbps: i64,
    }

    static NET_CACHE: Mutex<Option<NetCache>> = Mutex::new(None);

    pub(super) fn net_rates() -> (i64, i64) {
        static BUSY: AtomicBool = AtomicBool::new(false);
        let (cur, stale) = {
            let g = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            match g.as_ref() {
                Some(c) => ((c.down, c.up), c.at.elapsed() >= Duration::from_millis(REFRESH_MS)),
                None => ((0, 0), true),
            }
        };
        if stale {
            spawn_refresh(&BUSY, || {
                let (rx, tx, adapter, link_mbps) = read_octets();
                let now = Instant::now();
                let mut g = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
                let (start_rx, start_tx, down, up) = match g.as_ref() {
                    Some(prev) if now > prev.at => {
                        let dt = (now - prev.at).as_secs_f64();
                        let rate = |a: u64, b: u64| ((a.saturating_sub(b) as f64 / dt).round() as i64).max(0);
                        (prev.start_rx, prev.start_tx, rate(rx, prev.rx), rate(tx, prev.tx))
                    }
                    Some(prev) => (prev.start_rx, prev.start_tx, prev.down, prev.up),
                    None => (rx, tx, 0, 0),
                };
                *g = Some(NetCache { at: now, start_rx, start_tx, rx, tx, down, up, adapter, link_mbps });
            });
        }
        cur
    }

    pub(super) fn net_totals() -> (i64, i64) {
        let _ = net_rates();
        let g = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref() {
            Some(c) => (c.rx.saturating_sub(c.start_rx) as i64, c.tx.saturating_sub(c.start_tx) as i64),
            None => (0, 0),
        }
    }

    pub(super) fn net_meta() -> (String, i64) {
        let _ = net_rates();
        let g = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref() {
            Some(c) => (c.adapter.clone(), c.link_mbps),
            None => (String::new(), 0),
        }
    }

    fn disk_sample() -> i64 {
        use windows_sys::Win32::System::Performance::*;
        static QUERY: OnceLock<Option<(usize, usize)>> = OnceLock::new();
        let &Some((query, counter)) = QUERY.get_or_init(|| unsafe {
            let (mut q, mut c) = (null_mut(), null_mut());
            let path = wide(r"\PhysicalDisk(_Total)\% Disk Time");
            if PdhOpenQueryW(null(), 0, &mut q) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) != 0 {
                PdhCloseQuery(q);
                return None;
            }
            let _ = PdhCollectQueryData(q);
            Some((q as usize, c as usize))
        }) else {
            return -1;
        };
        unsafe {
            if PdhCollectQueryData(query as _) != 0 {
                return -1;
            }
            let mut val: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            if PdhGetFormattedCounterValue(counter as _, PDH_FMT_DOUBLE, null_mut(), &mut val) != 0 {
                return -1;
            }
            let v = val.Anonymous.doubleValue;
            if !v.is_finite() { -1 } else { v.clamp(0.0, 100.0).round() as i64 }
        }
    }

    pub(super) fn disk_load() -> i64 {
        static CACHE: Mutex<Option<(Instant, i64)>> = Mutex::new(None);
        static BUSY: AtomicBool = AtomicBool::new(false);
        let cur = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let stale = cur.is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(REFRESH_MS));
        if stale {
            spawn_refresh(&BUSY, || {
                let v = disk_sample();
                *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
            });
        }
        cur.map_or(0, |(_, v)| v)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct ThermalPower {
        pub(super) cpu_temp: i64,
        pub(super) cpu_power_mw: i64,
        pub(super) gpu_temp: i64,
        pub(super) gpu_power_mw: i64,
        pub(super) mobo_temp: i64,
        pub(super) mobo_power_mw: i64,
        pub(super) sys_temp: i64,
        pub(super) sys_power_mw: i64,
    }

    impl Default for ThermalPower {
        fn default() -> Self {
            Self {
                cpu_temp: -1,
                cpu_power_mw: -1,
                gpu_temp: -1,
                gpu_power_mw: -1,
                mobo_temp: -1,
                mobo_power_mw: -1,
                sys_temp: -1,
                sys_power_mw: -1,
            }
        }
    }

    /// Reads primary NVIDIA GPU temperature (°C) and power (mW) via dynamic `nvml.dll` load (zero hard dependency).
    fn nvml_sample() -> (i64, i64) {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        type InitFn = unsafe extern "C" fn() -> i32;
        type DevFn = unsafe extern "C" fn(u32, *mut *mut std::ffi::c_void) -> i32;
        type TempFn = unsafe extern "C" fn(*mut std::ffi::c_void, u32, *mut u32) -> i32;
        type PowerFn = unsafe extern "C" fn(*mut std::ffi::c_void, *mut u32) -> i32;
        struct Nvml {
            dev: usize,
            get_temp: TempFn,
            get_power: Option<PowerFn>,
        }
        static NVML: OnceLock<Option<Nvml>> = OnceLock::new();
        let Some(n) = NVML.get_or_init(|| unsafe {
            let h = LoadLibraryW(wide("nvml.dll").as_ptr());
            if h.is_null() {
                return None;
            }
            let p_init = GetProcAddress(h, b"nvmlInit_v2\0".as_ptr())?;
            let p_dev = GetProcAddress(h, b"nvmlDeviceGetHandleByIndex_v2\0".as_ptr())?;
            let p_temp = GetProcAddress(h, b"nvmlDeviceGetTemperature\0".as_ptr())?;
            let p_power = GetProcAddress(h, b"nvmlDeviceGetPowerUsage\0".as_ptr());
            let init: InitFn = std::mem::transmute(p_init);
            let get_dev: DevFn = std::mem::transmute(p_dev);
            let get_temp: TempFn = std::mem::transmute(p_temp);
            let get_power: Option<PowerFn> = p_power.map(|p| std::mem::transmute(p));
            if init() != 0 {
                return None;
            }
            let mut dev = null_mut();
            if get_dev(0, &mut dev) != 0 || dev.is_null() {
                return None;
            }
            Some(Nvml { dev: dev as usize, get_temp, get_power })
        }) else {
            return (-1, -1);
        };
        let mut temp = 0u32;
        let t_ok = unsafe { (n.get_temp)(n.dev as *mut std::ffi::c_void, 0, &mut temp) == 0 && (1..=125).contains(&temp) };
        let mut mw = 0u32;
        let p_ok = n.get_power.is_some_and(|f| unsafe { f(n.dev as *mut std::ffi::c_void, &mut mw) == 0 && mw > 0 && mw < 2_000_000 });
        (if t_ok { temp as i64 } else { -1 }, if p_ok { mw as i64 } else { -1 })
    }

    /// Parses PDH `\Energy Meter(*)\Power` (milliwatts) into `(cpu_mw, igpu_mw, mobo_mw, psys_mw)`.
    fn parse_energy_meter(items: impl IntoIterator<Item = (String, f64)>) -> (i64, i64, i64, i64) {
        let (mut pkg, mut pp0, mut pp1, mut dram, mut psys) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for (name, v) in items {
            if !v.is_finite() || v <= 0.0 || v > 2_000_000.0 {
                continue;
            }
            let low = name.to_ascii_lowercase();
            if low.contains("psys") || low.contains("platform") {
                psys += v;
            } else if low.contains("_pkg") || low.ends_with("pkg") || low.contains("package") && !low.contains("pp0") && !low.contains("pp1") && !low.contains("dram") {
                pkg += v;
            } else if low.contains("pp0") || low.contains("core") {
                pp0 += v;
            } else if low.contains("pp1") || low.contains("gfx") || low.contains("gpu") {
                pp1 += v;
            } else if low.contains("dram") || low.contains("mem") {
                dram += v;
            }
        }
        let cpu = if pkg > 0.0 { pkg } else { pp0 };
        let mobo = if dram > 0.0 {
            dram
        } else if psys > cpu && cpu > 0.0 {
            psys - cpu
        } else {
            0.0
        };
        let to_mw = |x: f64| if x > 0.0 { x.round() as i64 } else { -1 };
        (to_mw(cpu), to_mw(pp1), to_mw(mobo), to_mw(psys))
    }

    fn energy_meter_sample() -> (i64, i64, i64, i64) {
        use windows_sys::Win32::System::Performance::*;
        static QUERY: OnceLock<Option<(usize, usize)>> = OnceLock::new();
        let &Some((query, counter)) = QUERY.get_or_init(|| unsafe {
            let (mut q, mut c) = (null_mut(), null_mut());
            let path = wide(r"\Energy Meter(*)\Power");
            if PdhOpenQueryW(null(), 0, &mut q) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) != 0 {
                PdhCloseQuery(q);
                return None;
            }
            let _ = PdhCollectQueryData(q);
            Some((q as usize, c as usize))
        }) else {
            return (-1, -1, -1, -1);
        };
        unsafe {
            if PdhCollectQueryData(query as _) != 0 {
                return (-1, -1, -1, -1);
            }
            parse_energy_meter(pdh_array(counter))
        }
    }

    fn acpi_power_meter_mw() -> i64 {
        use windows_sys::Win32::System::Performance::*;
        static QUERY: OnceLock<Option<(usize, usize)>> = OnceLock::new();
        let &Some((query, counter)) = QUERY.get_or_init(|| unsafe {
            let (mut q, mut c) = (null_mut(), null_mut());
            let path = wide(r"\Power Meter(*)\Power");
            if PdhOpenQueryW(null(), 0, &mut q) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) != 0 {
                PdhCloseQuery(q);
                return None;
            }
            let _ = PdhCollectQueryData(q);
            Some((q as usize, c as usize))
        }) else {
            return -1;
        };
        unsafe {
            if PdhCollectQueryData(query as _) != 0 {
                return -1;
            }
            let mut total = 0.0f64;
            let mut best = 0.0f64;
            for (name, v) in pdh_array(counter) {
                if !v.is_finite() || v <= 0.0 || v > 5_000_000.0 {
                    continue;
                }
                if name.eq_ignore_ascii_case("_total") {
                    total = v;
                } else if v > best {
                    best = v;
                }
            }
            let pick = if total > 0.0 { total } else { best };
            if pick > 0.0 { pick.round() as i64 } else { -1 }
        }
    }

    fn parse_thermal_zones(items: impl IntoIterator<Item = (String, f64)>, decikelvin: bool) -> (i64, i64, i64, i64) {
        let (mut cpu, mut gpu, mut mobo, mut sys) = (-1i64, -1i64, -1i64, -1i64);
        let mut fallback = Vec::new();
        for (name, raw) in items {
            if !raw.is_finite() || raw <= 0.0 {
                continue;
            }
            let c = if decikelvin { raw / 10.0 - 273.15 } else { raw - 273.15 };
            if !(10.0..=125.0).contains(&c) {
                continue;
            }
            let t = c.round() as i64;
            if t > sys {
                sys = t;
            }
            let low = name.to_ascii_lowercase();
            if low.contains("gpu") || low.contains("gfx") || low.contains("vga") {
                gpu = gpu.max(t);
            } else if low.contains("cpu") || low.contains("pkg") || low.contains("core") || low.contains("tz0") || low.contains("thrm") {
                cpu = cpu.max(t);
            } else if low.contains("mb") || low.contains("mobo") || low.contains("pch") || low.contains("sys") || low.contains("vrm") || low.contains("tz1") {
                mobo = mobo.max(t);
            } else {
                fallback.push(t);
            }
        }
        if cpu < 0 {
            if let Some(&first) = fallback.first() {
                cpu = first;
            }
        }
        if mobo < 0 {
            if let Some(&second) = fallback.get(1) {
                mobo = second;
            }
        }
        (cpu, gpu, mobo, sys)
    }

    fn pdh_thermal_sample() -> (i64, i64, i64, i64) {
        use windows_sys::Win32::System::Performance::*;
        static QUERY: OnceLock<Option<(usize, usize, Option<usize>)>> = OnceLock::new();
        let &Some((query, hi_c, lo_c)) = QUERY.get_or_init(|| unsafe {
            let (mut q, mut hi, mut lo) = (null_mut(), null_mut(), null_mut());
            let p_hi = wide(r"\Thermal Zone Information(*)\High Precision Temperature");
            let p_lo = wide(r"\Thermal Zone Information(*)\Temperature");
            if PdhOpenQueryW(null(), 0, &mut q) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(q, p_hi.as_ptr(), 0, &mut hi) != 0 {
                if PdhAddEnglishCounterW(q, p_lo.as_ptr(), 0, &mut lo) != 0 {
                    PdhCloseQuery(q);
                    return None;
                }
                let _ = PdhCollectQueryData(q);
                return Some((q as usize, 0, Some(lo as usize)));
            }
            let lo_opt = (PdhAddEnglishCounterW(q, p_lo.as_ptr(), 0, &mut lo) == 0).then_some(lo as usize);
            let _ = PdhCollectQueryData(q);
            Some((q as usize, hi as usize, lo_opt))
        }) else {
            return (-1, -1, -1, -1);
        };
        unsafe {
            if PdhCollectQueryData(query as _) != 0 {
                return (-1, -1, -1, -1);
            }
            if hi_c != 0 {
                let res = parse_thermal_zones(pdh_array(hi_c), true);
                if res.3 >= 0 {
                    return res;
                }
            }
            if let Some(c) = lo_c {
                return parse_thermal_zones(pdh_array(c), false);
            }
            (-1, -1, -1, -1)
        }
    }

    fn classify_hwinfo_reading(sensor: &str, label: &str, kind: u32, val: f64, out: &mut ThermalPower) {
        if !val.is_finite() {
            return;
        }
        let s = sensor.to_ascii_lowercase();
        let l = label.to_ascii_lowercase();
        if kind == 1 && (10.0..=125.0).contains(&val) {
            let t = val.round() as i64;
            if (s.contains("cpu") || l.contains("cpu")) && (l.contains("package") || l.contains("tctl") || l.contains("tdie") || l.contains("core max") || out.cpu_temp < 0) {
                out.cpu_temp = t;
            } else if (s.contains("gpu") || l.contains("gpu")) && (l.contains("gpu temperature") || l.contains("core") || out.gpu_temp < 0) && !l.contains("hot spot") {
                out.gpu_temp = t;
            } else if l.contains("motherboard") || l.contains("mainboard") || l.contains("pch") || l.contains("chipset") || l.contains("vrm") || (s.contains("motherboard") && l.contains("system")) {
                if out.mobo_temp < 0 || l.contains("motherboard") || l.contains("mainboard") {
                    out.mobo_temp = t;
                }
            } else if l.contains("system") || l.contains("chassis") || l.contains("ambient") {
                if out.sys_temp < 0 {
                    out.sys_temp = t;
                }
            }
        } else if kind == 5 && val > 0.0 && val < 2500.0 {
            let mw = (val * 1000.0).round() as i64;
            if l.contains("total system power") || l.contains("platform power") || l.contains("psys") {
                out.sys_power_mw = mw;
            } else if (s.contains("cpu") || l.contains("cpu")) && (l.contains("package") || l.contains("ppt") || l.contains("cpu power") || out.cpu_power_mw < 0) {
                out.cpu_power_mw = mw;
            } else if (s.contains("gpu") || l.contains("gpu")) && (l.contains("gpu power") || l.contains("chip power") || l.contains("board power") || out.gpu_power_mw < 0) {
                out.gpu_power_mw = mw;
            } else if l.contains("motherboard") || l.contains("vrm") || l.contains("dram") || l.contains("soc") || l.contains("chipset") {
                if out.mobo_power_mw < 0 || l.contains("motherboard") || l.contains("dram") {
                    out.mobo_power_mw = mw;
                }
            }
        }
    }

    fn cstr_slice(bytes: &[u8]) -> String {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).trim().to_string()
    }

    /// Optional zero-dependency read-only HWiNFO64 shared memory reader (`Global\HWiNFO_SENS_SM2`).
    fn hwinfo_sample() -> ThermalPower {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery};
        let mut out = ThermalPower::default();
        unsafe {
            let h = OpenFileMappingW(FILE_MAP_READ, 0, wide(r"Global\HWiNFO_SENS_SM2").as_ptr());
            if h.is_null() {
                return out;
            }
            let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
            if !view.Value.is_null() {
                let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
                if VirtualQuery(view.Value, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) != 0 && mbi.RegionSize >= 44 {
                    let bytes = std::slice::from_raw_parts(view.Value as *const u8, mbi.RegionSize);
                    let u32_at = |off: usize| -> u32 { u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap_or([0; 4])) };
                    if u32_at(0) == 0x53695748 {
                        let s_off = u32_at(20) as usize;
                        let s_sz = u32_at(24) as usize;
                        let s_num = (u32_at(28) as usize).min(256);
                        let r_off = u32_at(32) as usize;
                        let r_sz = u32_at(36) as usize;
                        let r_num = (u32_at(40) as usize).min(4096);
                        let mut sensors = Vec::with_capacity(s_num);
                        if s_sz >= 264 && s_off.saturating_add(s_num.saturating_mul(s_sz)) <= bytes.len() {
                            for i in 0..s_num {
                                let base = s_off + i * s_sz;
                                let user = cstr_slice(&bytes[base + 136..base + 264]);
                                let orig = cstr_slice(&bytes[base + 8..base + 136]);
                                sensors.push(if !user.is_empty() { user } else { orig });
                            }
                        }
                        if r_sz >= 292 && r_off.saturating_add(r_num.saturating_mul(r_sz)) <= bytes.len() {
                            for i in 0..r_num {
                                let base = r_off + i * r_sz;
                                let kind = u32_at(base);
                                if kind != 1 && kind != 5 {
                                    continue;
                                }
                                let s_idx = u32_at(base + 4) as usize;
                                let sensor = sensors.get(s_idx).map(String::as_str).unwrap_or("");
                                let label_orig = cstr_slice(&bytes[base + 12..base + 140]);
                                let label_user = cstr_slice(&bytes[base + 140..base + 268]);
                                let label = if !label_user.is_empty() { label_user } else { label_orig };
                                let val = f64::from_le_bytes(bytes[base + 284..base + 292].try_into().unwrap_or([0; 8]));
                                classify_hwinfo_reading(sensor, &label, kind, val, &mut out);
                            }
                        }
                    }
                }
                UnmapViewOfFile(view);
            }
            CloseHandle(h);
        }
        out
    }

    fn thermal_power_sample() -> ThermalPower {
        let hw = hwinfo_sample();
        let (nv_temp, nv_mw) = nvml_sample();
        let (rapl_cpu, rapl_igpu, rapl_mobo, rapl_psys) = energy_meter_sample();
        let acpi_sys_mw = acpi_power_meter_mw();
        let (tz_cpu, tz_gpu, tz_mobo, tz_sys) = pdh_thermal_sample();

        let pick = |a: i64, b: i64| if a >= 0 { a } else { b };
        let cpu_temp = pick(hw.cpu_temp, tz_cpu);
        let gpu_temp = pick(nv_temp, pick(hw.gpu_temp, tz_gpu));
        let mobo_temp = pick(hw.mobo_temp, tz_mobo);
        let sys_temp = pick(hw.sys_temp, pick(tz_sys, [cpu_temp, gpu_temp, mobo_temp].into_iter().max().unwrap_or(-1)));

        let cpu_power_mw = pick(rapl_cpu, hw.cpu_power_mw);
        let gpu_power_mw = pick(nv_mw, pick(hw.gpu_power_mw, rapl_igpu));
        let mobo_power_mw = pick(hw.mobo_power_mw, rapl_mobo);
        let derived_sys_mw = {
            // Intel RAPL PKG already includes PP0/PP1, so only add DRAM + discrete NVML GPU power.
            let mut sum = 0i64;
            let mut any = false;
            for v in [cpu_power_mw, mobo_power_mw, nv_mw] {
                if v > 0 {
                    sum = sum.saturating_add(v);
                    any = true;
                }
            }
            if any { sum } else { -1 }
        };
        let sys_power_mw = pick(acpi_sys_mw, pick(hw.sys_power_mw, pick(rapl_psys, derived_sys_mw)));

        ThermalPower { cpu_temp, cpu_power_mw, gpu_temp, gpu_power_mw, mobo_temp, mobo_power_mw, sys_temp, sys_power_mw }
    }

    pub(super) fn thermal_power() -> ThermalPower {
        static CACHE: Mutex<Option<(Instant, ThermalPower)>> = Mutex::new(None);
        static BUSY: AtomicBool = AtomicBool::new(false);
        let cur = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let stale = cur.is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(1500));
        if stale {
            spawn_refresh(&BUSY, || {
                let v = thermal_power_sample();
                *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
            });
        }
        cur.map_or_else(ThermalPower::default, |(_, v)| v)
    }

    #[cfg(test)]
    pub(super) mod sampler_tests {
        use super::*;

        #[test]
        fn parses_luid_and_sums_busiest_engine() {
            assert_eq!(parse_luid("pid_123_luid_0x00000000_0x0001234A_phys_0_eng_0_engtype_3D"), Some((0x0001234A, 0)));
            assert_eq!(parse_luid("bad_name"), None);
            let load = busiest_engine(
                vec![
                    ("pid_1_luid_0x0_0x1_eng_0_engtype_3D".into(), 22.4),
                    ("pid_2_luid_0x0_0x1_eng_0_engtype_3D".into(), 31.6),
                    ("pid_3_luid_0x0_0x1_eng_1_engtype_Copy".into(), 12.0),
                    ("pid_4_nan".into(), f64::NAN),
                ]
                .into_iter(),
            );
            assert_eq!(load, 54);
            let mem = luid_bytes(vec![
                ("luid_0x0_0x00010000_phys_0".into(), 1024.0),
                ("luid_0x0_0x00010000_phys_0".into(), 2048.0),
                ("luid_0x0_0x00010000_phys_0".into(), -5.0),
            ]);
            assert_eq!(mem.get(&(0x00010000, 0)), Some(&3072));
            assert_eq!(pct(512, 1024), 50);
            assert_eq!(pct(2048, 1024), 100);
            assert_eq!(pct(10, 0), 0);
        }

        #[test]
        fn parses_rapl_energy_thermal_and_hwinfo() {
            let (cpu, igpu, mobo, psys) = parse_energy_meter(vec![
                ("RAPL_Package0_PKG".into(), 6450.4),
                ("RAPL_Package0_PP0".into(), 4053.2),
                ("RAPL_Package0_PP1".into(), 81.4),
                ("RAPL_Package0_DRAM".into(), 944.6),
                ("_Total".into(), 0.0),
            ]);
            assert_eq!((cpu, igpu, mobo, psys), (6450, 81, 945, -1));

            let (tc, tg, tm, ts) = parse_thermal_zones(
                vec![
                    ("\\_TZ.TZ00".into(), 3312.0), // 58.05 °C
                    ("\\_TZ.TZ10".into(), 3152.0), // 42.05 °C
                    ("bogus".into(), 0.0),
                ],
                true,
            );
            assert_eq!((tc, tg, tm, ts), (58, -1, 42, 58));

            let mut hw = ThermalPower::default();
            classify_hwinfo_reading("CPU [#0]: Intel", "CPU Package", 1, 64.2, &mut hw);
            classify_hwinfo_reading("CPU [#0]: Intel", "CPU Package Power", 5, 28.5, &mut hw);
            classify_hwinfo_reading("GPU [#0]: NVIDIA", "GPU Temperature", 1, 71.0, &mut hw);
            classify_hwinfo_reading("GPU [#0]: NVIDIA", "GPU Power", 5, 115.2, &mut hw);
            classify_hwinfo_reading("ASUS Motherboard", "Motherboard", 1, 39.0, &mut hw);
            classify_hwinfo_reading("ASUS Motherboard", "DRAM Power", 5, 4.5, &mut hw);
            classify_hwinfo_reading("System", "Total System Power", 5, 168.0, &mut hw);
            assert_eq!(hw.cpu_temp, 64);
            assert_eq!(hw.cpu_power_mw, 28500);
            assert_eq!(hw.gpu_temp, 71);
            assert_eq!(hw.gpu_power_mw, 115200);
            assert_eq!(hw.mobo_temp, 39);
            assert_eq!(hw.mobo_power_mw, 4500);
            assert_eq!(hw.sys_power_mw, 168000);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn combos() {
        assert_eq!(super::combo_keys("Ctrl+V"), Some(vec![0x11, b'V' as u16]));
        assert_eq!(super::combo_keys("Alt+F4"), Some(vec![0x12, 0x73]));
        assert_eq!(super::combo_keys("Enter"), Some(vec![0x0D]));
        assert_eq!(super::combo_keys("Ctrl+Nope"), None);
    }

    #[test]
    fn cpu_asked_twice_at_once_gives_the_same_number() {
        use std::time::{Duration, Instant};
        let (start, mut last) = (Instant::now(), None);
        let mut ask = |idle, total, ms| super::busy_share(&mut last, idle, total, start + Duration::from_millis(ms)).round();
        assert_eq!(ask(900, 1000, 0), 10.0, "the first call: since the boot");
        assert_eq!(ask(900, 1000, 1), 10.0);
        assert_eq!(ask(1500, 2000, 5000), 40.0);
        assert_eq!(ask(1500, 2000, 5001), 40.0, "a second mod in the same moment");
        assert_eq!(ask(1500, 2010, 5016), 40.0, "a few milliseconds say nothing");
        assert_eq!(ask(1700, 3000, 10_000), 80.0, "since the sample at 5 s");
    }
}
