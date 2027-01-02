//! rust-settings: the brightness of the display the rows act on. A laptop's own panel answers through its driver
//! (`winrust_common::brightness`), a monitor on a cable through DDC/CI (dxva2). DDC/CI takes tens of milliseconds a call,
//! so reads and writes run in a thread and a drag only sends the newest level. The last level of each display is kept in
//! `%APPDATA%\WinRust\brightness.txt`, so the overview can show it without a DDC/CI read when the window opens (#5716).

use super::display;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Mutex, Once,
        atomic::{AtomicI32, AtomicU8, Ordering, Ordering::Relaxed},
    },
};
use windows_sys::Win32::{Devices::Display::*, Graphics::Gdi::HMONITOR};
use winrust_common::brightness;

static LEVEL: AtomicI32 = AtomicI32::new(-1); // percent; -1: this display has no brightness to set
static SENSOR: AtomicU8 = AtomicU8::new(0); // 0: unknown, 1: absent, 2: present, 3: probing

/// Cached ambient light sensor presence: `Some(true)` present, `Some(false)` absent, `None` while probing.
pub fn has_light_sensor() -> Option<bool> {
    match SENSOR.load(Ordering::Acquire) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

/// Probes `Windows.Devices.Sensors.LightSensor::GetDefault()` once on a background thread and calls `done` when finished.
pub fn probe_light_sensor(done: impl FnOnce() + Send + 'static) {
    if SENSOR.compare_exchange(0, 3, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return;
    }
    std::thread::spawn(move || {
        if !crate::com::hold_mta() {
            SENSOR.store(0, Ordering::Release);
            return;
        }
        let present = windows::Devices::Sensors::LightSensor::GetDefault().is_ok();
        SENSOR.store(if present { 2 } else { 1 }, Ordering::Release);
        done();
    });
}
/// (the writer is running, the level it has to write next)
static NEXT: Mutex<(bool, Option<(Screen, u8)>)> = Mutex::new((false, None));

#[derive(Clone, Copy)]
enum Screen {
    Panel,
    Monitor(isize),
}

fn screen() -> Screen {
    if display::internal() { Screen::Panel } else { Screen::Monitor(display::handle() as isize) }
}

/// The last level of each display, one `display<TAB>percent` line per display in `%APPDATA%\WinRust\brightness.txt`.
/// Only a level a read or a set actually saw is kept. A monitor on a cable is then not asked over DDC/CI just to paint
/// the overview when the window opens (#5716); a laptop's own panel is read at once as before.
const CACHE_FILE: &str = "brightness.txt";

/// The key a display is remembered under: "panel", or its GDI name (`\\.\DISPLAY1`). None when there is no name.
fn screen_key(s: Screen) -> Option<String> {
    match s {
        Screen::Panel => Some("panel".into()),
        Screen::Monitor(_) => display::selected_name().filter(|n| !n.is_empty()),
    }
}

/// Parses the cache: a `display<TAB>percent` line per display, 0..=100. Anything else is skipped.
fn parse_cache(text: &str) -> BTreeMap<String, u8> {
    text.lines()
        .filter_map(|l| {
            let (key, value) = l.split_once('\t')?;
            let value = value.trim().parse::<u8>().ok().filter(|v| *v <= 100)?;
            (!key.is_empty()).then(|| (key.to_string(), value))
        })
        .collect()
}

/// `text` with one display's level set (`Some`) or removed (`None`).
fn with_cached(text: &str, key: &str, value: Option<u8>) -> String {
    let mut levels = parse_cache(text);
    match value {
        Some(v) => { levels.insert(key.to_string(), v); }
        None => { levels.remove(key); }
    }
    levels.into_iter().map(|(k, v)| format!("{k}\t{v}\n")).collect()
}

fn cache_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("WinRust").join(CACHE_FILE))
}

fn cached(key: &str) -> Option<u8> {
    parse_cache(&std::fs::read_to_string(cache_path()?).ok()?).remove(key)
}

/// Writes one display's level into the cache file (`None` forgets it). A failing disk write only loses the cache.
fn remember(key: &str, value: Option<u8>) {
    let Some(path) = cache_path() else { return };
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let bytes = with_cached(&text, key, value);
    let _ = winrust_common::style::write_atomic_bytes(&path, bytes.as_bytes());
}

/// Loads the current display's remembered level once, so the overview shows it without asking DDC/CI.
fn ensure_cached() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let s = screen();
        if let Some(v) = screen_key(s).and_then(|k| cached(&k)) {
            // a read or a set that already finished is newer than the file
            if LEVEL.load(Relaxed) == -1 {
                LEVEL.store(i32::from(v), Relaxed);
            }
        }
    });
}

/// The level in percent of (min, current, max) as a monitor reports them.
fn percent(min: u32, cur: u32, max: u32) -> Option<u8> {
    (max > min).then(|| ((cur.clamp(min, max) - min) * 100 / (max - min)) as u8)
}

/// Runs `f` with the first physical monitor behind `m` that answers, and its brightness range.
fn ddc<T>(m: isize, f: impl Fn(&PHYSICAL_MONITOR, (u32, u32, u32)) -> Option<T>) -> Option<T> {
    unsafe {
        let (m, mut n) = (m as HMONITOR, 0);
        if GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n) == 0 || n == 0 {
            return None;
        }
        let mut all = vec![std::mem::zeroed::<PHYSICAL_MONITOR>(); n as usize];
        if GetPhysicalMonitorsFromHMONITOR(m, n, all.as_mut_ptr()) == 0 {
            return None;
        }
        let r = all.iter().find_map(|pm| {
            let (mut min, mut cur, mut max) = (0, 0, 0);
            let h = std::ptr::addr_of!(pm.hPhysicalMonitor).read_unaligned();
            (GetMonitorBrightness(h, &mut min, &mut cur, &mut max) != 0).then(|| f(pm, (min, cur, max))).flatten()
        });
        DestroyPhysicalMonitors(n, all.as_ptr());
        r
    }
}

fn read(s: Screen) -> Option<u8> {
    match s {
        Screen::Panel => brightness::panel(),
        Screen::Monitor(m) => ddc(m, |_, (min, cur, max)| percent(min, cur, max)),
    }
}

fn write(s: Screen, v: u8) {
    match s {
        Screen::Panel => _ = brightness::set_panel(v),
        Screen::Monitor(m) => {
            ddc(m, |pm, (min, _, max)| unsafe {
                let h = std::ptr::addr_of!(pm.hPhysicalMonitor).read_unaligned();
                (SetMonitorBrightness(h, min + (max - min) * u32::from(v) / 100) != 0).then_some(())
            });
        }
    }
}

/// 0.0..=1.0 as last read or set; None: no such control.
pub fn level() -> Option<f32> {
    ensure_cached();
    u8::try_from(LEVEL.load(Relaxed)).ok().map(|v| f32::from(v) / 100.0)
}

/// Reads the level again in a thread; `done` runs only when it changed.
pub fn refresh(done: impl FnOnce() + Send + 'static) {
    let s = screen();
    let key = screen_key(s);
    std::thread::spawn(move || {
        let v = read(s).map_or(-1, i32::from);
        if let Some(k) = key.as_deref() {
            remember(k, u8::try_from(v).ok());
        }
        // a level being written right now is newer than the one read
        if !NEXT.lock().is_ok_and(|n| n.0) && LEVEL.swap(v, Relaxed) != v {
            done();
        }
    });
}

pub fn set(v: f32) {
    let v = (v * 100.0).round().clamp(1.0, 100.0) as u8; // never a black screen
    if LEVEL.swap(i32::from(v), Relaxed) == i32::from(v) {
        return;
    }
    let s = screen();
    if let Some(k) = screen_key(s) {
        remember(&k, Some(v));
    }
    let Ok(mut n) = NEXT.lock() else { return };
    n.1 = Some((s, v));
    if !std::mem::replace(&mut n.0, true) {
        std::thread::spawn(|| {
            loop {
                let job = NEXT.lock().ok().and_then(|mut n| {
                    n.0 = n.1.is_some();
                    n.1.take()
                });
                let Some((s, v)) = job else { return };
                write(s, v);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_cache, percent, with_cached};

    #[test]
    fn a_monitors_own_range_reads_in_percent() {
        assert_eq!(percent(0, 72, 100), Some(72));
        assert_eq!(percent(10, 60, 110), Some(50));
        assert_eq!(percent(0, 999, 255), Some(100));
        assert_eq!(percent(0, 0, 0), None); // a monitor that answers nonsense has no slider
    }

    #[test]
    fn the_cache_keeps_one_level_per_display_and_skips_junk() {
        let text = "panel\t45\n\\\\.\\DISPLAY1\t70\n\\\\.\\DISPLAY2\t101\nno tab\n\t50\n\\\\.\\DISPLAY3\tx\n";
        let levels = parse_cache(text);
        assert_eq!(levels.len(), 2);
        assert_eq!(levels.get("panel"), Some(&45));
        assert_eq!(levels.get("\\\\.\\DISPLAY1"), Some(&70));
    }

    #[test]
    fn remembering_a_display_replaces_or_forgets_only_that_one() {
        let start = "panel\t45\n\\\\.\\DISPLAY1\t70\n";
        let changed = with_cached(start, "\\\\.\\DISPLAY1", Some(55));
        assert_eq!(changed, "\\\\.\\DISPLAY1\t55\npanel\t45\n");
        let forgotten = with_cached(&changed, "panel", None);
        assert_eq!(forgotten, "\\\\.\\DISPLAY1\t55\n");
        assert_eq!(with_cached(&forgotten, "\\\\.\\DISPLAY2", Some(80)), "\\\\.\\DISPLAY1\t55\n\\\\.\\DISPLAY2\t80\n");
    }
}
