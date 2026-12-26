//! Opt-in local screen-time tracker: a foreground-window hook on its own message-loop thread, daily totals in
//! %LOCALAPPDATA%\WinRust\desktop-widgets\screentime-YYYYMMDD.txt. Nothing is tracked while the opt-in is off.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, PostThreadMessageW, TranslateMessage, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, MSG,
};
use winrust_common::widgets::Kind;
use super::{lock, notify};

const WM_SAMPLE: u32 = 0x8000 + 10;
const WM_RESET: u32 = 0x8000 + 11;

#[derive(Clone, Default)]
pub struct Snap {
    pub enabled: bool,
    pub apps: Vec<(String, u64)>,
    pub total: u64,
}

struct Inner {
    totals: HashMap<String, u64>,
    current: String,
    since: Option<Instant>,
}

static INNER: std::sync::LazyLock<Mutex<Inner>> = std::sync::LazyLock::new(|| Mutex::new(Inner { totals: HashMap::new(), current: String::new(), since: None }));
static RUNNING: AtomicBool = AtomicBool::new(false);
static THREAD_ID: AtomicU32 = AtomicU32::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);

fn day_key() -> u32 {
    let st = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    let mut st = st;
    unsafe { GetLocalTime(&mut st) };
    st.wYear as u32 * 10_000 + st.wMonth as u32 * 100 + st.wDay as u32
}

fn file_for(day: u32) -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join(r"WinRust\desktop-widgets")
            .join(format!("screentime-{day:08}.txt"))
    })
}

fn load_day(day: u32) -> HashMap<String, u64> {
    let mut map = HashMap::new();
    let Some(path) = file_for(day) else { return map };
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            if let Some((name, secs)) = line.split_once('\t') {
                if let Ok(v) = secs.trim().parse::<u64>() {
                    if !name.trim().is_empty() && v > 0 {
                        *map.entry(name.trim().to_string()).or_insert(0) += v;
                    }
                }
            }
        }
    }
    map
}

fn persist(day: u32, totals: &HashMap<String, u64>) {
    let Some(path) = file_for(day) else { return };
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let mut lines: Vec<String> = totals.iter().filter(|(_, v)| **v > 0).map(|(k, v)| format!("{k}\t{v}")).collect();
    lines.sort();
    let _ = std::fs::write(path, lines.join("\n"));
}

/// Snapshot for painting: finalized totals plus the time elapsed in the current foreground app.
pub fn snapshot() -> Snap {
    let inner = lock(&INNER);
    let mut apps: Vec<(String, u64)> = inner.totals.iter().map(|(k, &v)| (k.clone(), v)).collect();
    if !inner.current.is_empty() {
        let live = inner.since.map_or(0, |t| t.elapsed().as_secs());
        if live > 0 {
            if let Some(e) = apps.iter_mut().find(|(n, _)| *n == inner.current) {
                e.1 += live;
            } else {
                apps.push((inner.current.clone(), live));
            }
        }
    }
    apps.retain(|(_, v)| *v > 0);
    apps.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let total = apps.iter().map(|(_, v)| *v).sum();
    Snap { enabled: ENABLED.load(Acquire), apps, total }
}

fn exe_name() -> String {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return String::new();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let Some(path) = winrust_common::proc::exe_path(pid) else { return String::new() };
        let p = std::path::Path::new(&path);
        let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if name.eq_ignore_ascii_case("desktop-widgets") || name.is_empty() { String::new() } else { name }
    }
}

fn commit(inner: &mut Inner) {
    let now = Instant::now();
    if let Some(t) = inner.since.take() {
        let secs = t.elapsed().as_secs();
        if secs > 0 && !inner.current.is_empty() {
            let name = inner.current.clone();
            *inner.totals.entry(name).or_insert(0) += secs;
        }
    }
    inner.since = Some(now);
    inner.current = exe_name();
}

unsafe extern "system" fn on_foreground(_hook: *mut core::ffi::c_void, _event: u32, _hwnd: HWND, _object: i32, _child: i32, _thread: u32, _time: u32) {
    let tid = THREAD_ID.load(Acquire);
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_SAMPLE, 0, 0) };
    }
}

fn worker() {
    unsafe {
        let tid = windows_sys::Win32::System::Threading::GetCurrentThreadId();
        THREAD_ID.store(tid, Release);
        let day = day_key();
        {
            let mut inner = lock(&INNER);
            inner.totals = load_day(day);
            inner.current.clear();
            inner.since = Some(Instant::now());
        }
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let mut day_now = day;
        {
            let mut inner = lock(&INNER);
            commit(&mut inner);
        }
        notify(Kind::ScreenTime);
        let mut msg: MSG = std::mem::zeroed();
        loop {
            let r = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if r <= 0 {
                break;
            }
            match msg.message {
                WM_SAMPLE => {
                    let mut inner = lock(&INNER);
                    let new_day = day_key();
                    if new_day != day_now {
                        if let Some(t) = inner.since.take() {
                            let secs = t.elapsed().as_secs();
                            if secs > 0 && !inner.current.is_empty() {
                                let name = inner.current.clone();
                                *inner.totals.entry(name).or_insert(0) += secs;
                            }
                        }
                        persist(day_now, &inner.totals);
                        day_now = new_day;
                        inner.totals = load_day(new_day);
                        inner.current.clear();
                    }
                    commit(&mut inner);
                    persist(day_now, &inner.totals);
                    drop(inner);
                    notify(Kind::ScreenTime);
                }
                WM_RESET => {
                    let mut inner = lock(&INNER);
                    inner.totals.clear();
                    inner.current.clear();
                    inner.since = Some(Instant::now());
                    persist(day_now, &inner.totals);
                    drop(inner);
                    notify(Kind::ScreenTime);
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        {
            let mut inner = lock(&INNER);
            if let Some(t) = inner.since.take() {
                let secs = t.elapsed().as_secs();
                if secs > 0 && !inner.current.is_empty() {
                    let name = inner.current.clone();
                    *inner.totals.entry(name).or_insert(0) += secs;
                }
            }
            persist(day_now, &inner.totals);
        }
        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
        THREAD_ID.store(0, Release);
        RUNNING.store(false, Release);
        notify(Kind::ScreenTime);
    }
}

/// Called by the host when the opt-in setting changes or on startup.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Release);
    if on {
        if !RUNNING.swap(true, AcqRel) {
            let _ = std::thread::Builder::new().name("widgets-screentime".into()).spawn(worker);
        }
    } else if RUNNING.load(Acquire) {
        let tid = THREAD_ID.load(Acquire);
        if tid != 0 {
            unsafe { PostThreadMessageW(tid, 0x0012 /* WM_QUIT */, 0, 0) };
        }
    }
    notify(Kind::ScreenTime);
}

/// Clears today's totals (the worker also removes the day file).
pub fn reset_today() {
    let tid = THREAD_ID.load(Acquire);
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_RESET, 0, 0) };
    } else {
        let mut inner = lock(&INNER);
        inner.totals.clear();
        inner.current.clear();
        inner.since = None;
        drop(inner);
        if let Some(p) = file_for(day_key()) {
            let _ = std::fs::remove_file(p);
        }
        notify(Kind::ScreenTime);
    }
}

/// `1 h 05 min`, `12 min` or `<1 min`.
pub fn fmt_duration(secs: u64) -> String {
    let m = secs / 60;
    if m >= 60 {
        format!("{} h {:02} min", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations() {
        assert_eq!(fmt_duration(30), "0 min");
        assert_eq!(fmt_duration(12 * 60), "12 min");
        assert_eq!(fmt_duration(65 * 60), "1 h 05 min");
    }
}
