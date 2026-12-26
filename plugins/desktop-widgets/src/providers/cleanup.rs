//! Safe temp-folder scan and cleanup. Only files under the user's %TEMP% older than one hour are counted or removed;
//! reparse points are never followed, and the worker thread does all the walking.

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::Mutex;
use std::time::SystemTime;
use winrust_common::widgets::Kind;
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
}

static SNAP: Mutex<Snap> = Mutex::new(Snap { size: 0, files: 0, scanning: false, freed: None });
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn snapshot() -> Snap {
    lock(&SNAP).clone()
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

fn run(remove: bool) {
    let Some(root) = root() else {
        *lock(&SNAP) = Snap { scanning: false, ..Default::default() };
        BUSY.store(false, Release);
        notify(Kind::Cleanup);
        return;
    };
    let mut acc = (0u64, 0u32);
    walk(&root, 0, SystemTime::now(), remove, &mut acc);
    {
        let mut s = lock(&SNAP);
        s.scanning = false;
        if remove {
            // Everything eligible was removed or failed; the Boost card should not keep showing the freed size
            // as if the files were still waiting. A later scan will find anything that could not be deleted.
            s.size = 0;
            s.files = 0;
            s.freed = Some(acc.0);
        } else {
            s.size = acc.0;
            s.files = acc.1;
        }
    }
    BUSY.store(false, Release);
    notify(Kind::Cleanup);
}

/// Starts a read-only scan of the user's temp folder.
pub fn scan() {
    if BUSY.swap(true, AcqRel) {
        return;
    }
    {
        let mut s = lock(&SNAP);
        s.scanning = true;
        s.freed = None;
    }
    notify(Kind::Cleanup);
    if std::thread::Builder::new().name("widgets-cleanup-scan".into()).spawn(|| run(false)).is_err() {
        BUSY.store(false, Release);
        lock(&SNAP).scanning = false;
        notify(Kind::Cleanup);
    }
}

/// Human-readable size for the cleanup card and confirmation dialog.
pub fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        if gb >= 100.0 { format!("{gb:.0} GB") } else { format!("{gb:.1} GB") }
    } else if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1 << 10 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Deletes eligible temp files (the caller already showed a confirmation).
pub fn clean() {
    if BUSY.swap(true, AcqRel) {
        return;
    }
    {
        let mut s = lock(&SNAP);
        s.scanning = true;
        s.freed = None;
    }
    notify(Kind::Cleanup);
    if std::thread::Builder::new().name("widgets-cleanup-clean".into()).spawn(|| run(true)).is_err() {
        BUSY.store(false, Release);
        lock(&SNAP).scanning = false;
        notify(Kind::Cleanup);
    }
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
    }
}
