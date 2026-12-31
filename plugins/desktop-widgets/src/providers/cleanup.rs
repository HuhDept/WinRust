//! Safe temp-folder scan and cleanup. Only files under the user's %TEMP% older than one hour are counted or removed;
//! reparse points are never followed, and all heavy walking happens on worker threads.

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use winrust_common::widgets::Kind;
use super::sysinfo;
use super::{lock, notify};

const MIN_AGE_SECS: u64 = 3600;
const MAX_DEPTH: usize = 8;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    pub size: u64,
    pub files: u32,
    pub scanning: bool,
    /// Bytes freed by the last Clean (kept until the next scan starts).
    pub freed: Option<u64>,
    pub freed_files: u32,
    /// Whole-percent memory usage sampled around the last Clean, for the feedback line.
    pub mem_before: Option<u32>,
    pub mem_after: Option<u32>,
}

static SNAP: Mutex<Snap> = Mutex::new(Snap {
    size: 0,
    files: 0,
    scanning: false,
    freed: None,
    freed_files: 0,
    mem_before: None,
    mem_after: None,
});
static BUSY: AtomicBool = AtomicBool::new(false);
static LAST_SCAN: Mutex<Option<Instant>> = Mutex::new(None);
static NOTIFIED: AtomicBool = AtomicBool::new(false);

pub fn snapshot() -> Snap {
    lock(&SNAP).clone()
}

fn clear_feedback(s: &mut Snap) {
    s.freed = None;
    s.freed_files = 0;
    s.mem_before = None;
    s.mem_after = None;
}

fn is_reparse(md: &fs::Metadata) -> bool {
    md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

fn eligible(md: &fs::Metadata, now: SystemTime) -> bool {
    if !md.is_file() || is_reparse(md) {
        return false;
    }
    md.modified().ok().and_then(|m| now.duration_since(m).ok()).is_some_and(|age| age.as_secs() >= MIN_AGE_SECS)
}

fn walk(dir: &Path, depth: usize, now: SystemTime, remove: bool, acc: &mut (u64, u32)) -> bool {
    let mut all_gone = true;
    let Ok(rd) = fs::read_dir(dir) else { return false };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(md) = fs::symlink_metadata(&path) else { continue };
        if is_reparse(&md) {
            all_gone = false;
            continue;
        }
        if md.is_dir() {
            if depth < MAX_DEPTH && walk(&path, depth + 1, now, remove, acc) && remove {
                let _ = fs::remove_dir(&path);
            } else {
                all_gone = false;
            }
        } else if eligible(&md, now) {
            if remove {
                match fs::remove_file(&path) {
                    Ok(()) => {
                        acc.0 += md.len();
                        acc.1 += 1;
                    }
                    Err(_) => all_gone = false,
                }
            } else {
                acc.0 += md.len();
                acc.1 += 1;
            }
        }
    }
    all_gone
}

fn root() -> Option<PathBuf> {
    let t = std::env::temp_dir();
    let p = fs::canonicalize(&t).unwrap_or(t);
    p.is_dir().then_some(p)
}

fn mem_pct() -> Option<u32> {
    let (used, total) = sysinfo::mem_now();
    (total > 0).then(|| (used as f64 * 100.0 / total as f64).round().clamp(0.0, 100.0) as u32)
}

fn maybe_notify(bytes: u64, files: u32) {
    let (threshold_mb, _, opt_in, _) = crate::app::boost_config();
    let limit = threshold_mb as u64 * 1024 * 1024;
    if bytes < limit {
        NOTIFIED.store(false, Release);
        return;
    }
    if !opt_in || NOTIFIED.swap(true, AcqRel) {
        return;
    }
    let body = super::cleanup_text::notify_text(bytes, files);
    let title = super::cleanup_text::boost_title().to_string();
    let _ = std::thread::Builder::new().name("widgets-boost-notify".into()).spawn(move || {
        let (m, t) = (wide(&body), wide(&title));
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                m.as_ptr(),
                t.as_ptr(),
                windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
                    | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION
                    | windows_sys::Win32::UI::WindowsAndMessaging::MB_SETFOREGROUND,
            );
        }
    });
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn run(remove: bool) {
    let Some(root) = root() else {
        let mut s = lock(&SNAP);
        *s = Snap::default();
        drop(s);
        BUSY.store(false, Release);
        notify(Kind::Cleanup);
        return;
    };
    let mem_before = mem_pct();
    let mut acc = (0u64, 0u32);
    walk(&root, 0, SystemTime::now(), remove, &mut acc);
    let mut remaining = (0u64, 0u32);
    if remove {
        walk(&root, 0, SystemTime::now(), false, &mut remaining);
    }
    let mem_after = if remove { mem_pct() } else { None };
    {
        let mut s = lock(&SNAP);
        s.scanning = false;
        if remove {
            s.size = remaining.0;
            s.files = remaining.1;
            if acc.0 == 0 && acc.1 == 0 {
                clear_feedback(&mut s);
            } else {
                s.freed = Some(acc.0);
                s.freed_files = acc.1;
                s.mem_before = mem_before;
                s.mem_after = mem_after;
            }
        } else {
            s.size = acc.0;
            s.files = acc.1;
        }
    }
    BUSY.store(false, Release);
    if !remove {
        maybe_notify(acc.0, acc.1);
    }
    notify(Kind::Cleanup);
}

fn start(remove: bool) {
    if BUSY.swap(true, AcqRel) {
        return;
    }
    {
        let mut s = lock(&SNAP);
        s.scanning = true;
        clear_feedback(&mut s);
    }
    *lock(&LAST_SCAN) = Some(Instant::now());
    notify(Kind::Cleanup);
    let name = if remove { "widgets-cleanup-clean" } else { "widgets-cleanup-scan" };
    if std::thread::Builder::new().name(name.into()).spawn(move || run(remove)).is_err() {
        BUSY.store(false, Release);
        let mut s = lock(&SNAP);
        s.scanning = false;
        drop(s);
        notify(Kind::Cleanup);
    }
}

/// Starts a read-only scan of the user's temp folder (also clears any previous Freed feedback).
pub fn scan() {
    start(false);
}

/// Periodic Smart Boost rescan: idle work stays off the UI thread and obeys the configured interval.
pub fn tick() {
    if crate::app::paused() || !crate::app::widget_state(Kind::Cleanup).on {
        return;
    }
    let (_, interval_min, _, _) = crate::app::boost_config();
    let interval = Duration::from_secs(interval_min.max(1) as u64 * 60);
    let due = lock(&LAST_SCAN).is_none_or(|t| t.elapsed() >= interval);
    if due && !BUSY.load(Acquire) {
        scan();
    }
}

/// Human-readable size for the cleanup card and confirmation dialog.
pub fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        if gb >= 100.0 { format!("{gb:.0} GB") } else { format!("{gb:.1} GB") }
    } else if bytes >= 1 << 20 {
        let mb = bytes as f64 / 1_048_576.0;
        if mb >= 100.0 { format!("{mb:.0} MB") } else { format!("{mb:.1} MB") }
    } else if bytes >= 1 << 10 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Groups digits with commas, such as `15,405`.
pub fn fmt_count(n: u32) -> String {
    let raw = n.to_string();
    let len = raw.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Deletes eligible temp files (the caller already showed a confirmation when enabled).
pub fn clean() {
    start(true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_old_regular_files_are_eligible() {
        let dir = std::env::temp_dir().join(format!("winrust-widget-clean-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("old.tmp");
        let fresh = dir.join("fresh.tmp");
        fs::write(&old, b"old").unwrap();
        fs::write(&fresh, b"new").unwrap();
        let now = SystemTime::now();
        let old_time = now - Duration::from_secs(2 * MIN_AGE_SECS);
        fs::OpenOptions::new().write(true).open(&old).unwrap().set_modified(old_time).unwrap();
        let md_old = fs::metadata(&old).unwrap();
        let md_fresh = fs::metadata(&fresh).unwrap();
        assert!(eligible(&md_old, now));
        assert!(!eligible(&md_fresh, now));
        let mut acc = (0, 0);
        walk(&dir, 0, now, false, &mut acc);
        assert_eq!(acc, (3, 1));
        let mut removed = (0, 0);
        walk(&dir, 0, now, true, &mut removed);
        assert_eq!(removed, (3, 1));
        assert!(!old.exists() && fresh.exists());
        let _ = fs::remove_dir_all(&dir);
        assert_eq!((fmt_bytes(512), fmt_bytes(50 * 1024 * 1024)), ("512 B".into(), "50.0 MB".into()));
        assert_eq!((fmt_bytes(913 * 1024 * 1024), fmt_count(15_405), fmt_count(999)), ("913 MB".into(), "15,405".into(), "999".into()));
    }
}
