//! Sizes of installed programs whose uninstall entry has no EstimatedSize: the install folder is measured once,
//! in a thread when the Apps page opens (#2080). The paint path only reads the finished map.

use super::App;
use std::{
    collections::HashMap,
    os::windows::fs::MetadataExt,
    path::Path,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

const REPARSE_POINT: u32 = 0x400;
const MAX_DEPTH: u8 = 12;
const MAX_ENTRIES: u32 = 200_000;

static MEASURED: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static STARTED: AtomicBool = AtomicBool::new(false);

/// The measured size in KB of a program whose registry entry had none (keyed by its normalized install folder).
pub fn kb_of(location: &str) -> Option<u32> {
    let dir = folder(location)?;
    MEASURED.lock().ok()?.get(&dir).copied()
}

/// Bytes to the KB that EstimatedSize is stored in; nothing found stays 0 ("unknown").
fn kb_from_bytes(bytes: u64) -> u32 {
    if bytes == 0 { 0 } else { bytes.div_ceil(1024).min(u32::MAX as u64) as u32 }
}

/// Normalizes a Windows path for equality checks: `/` as `\`, no duplicate or trailing `\`, ASCII lowercase.
fn norm_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_sep = false;
    for ch in s.trim().chars() {
        let c = if ch == '/' { '\\' } else { ch.to_ascii_lowercase() };
        if c == '\\' {
            if !prev_sep {
                out.push('\\');
                prev_sep = true;
            }
        } else {
            out.push(c);
            prev_sep = false;
        }
    }
    while out.ends_with('\\') {
        out.pop();
    }
    out
}

/// One of the folders that hold other programs or the system: never measured as one program's size.
fn shared(dir: &str) -> bool {
    let d = norm_path(dir);
    if d.len() <= 2 {
        return true; // a drive root like C:
    }
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramData", "SystemRoot", "windir", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "PUBLIC"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .any(|v| norm_path(&v) == d)
}

/// InstallLocation as a local absolute folder to measure: quotes and %VARS% resolved; nothing for a network, relative,
/// traversal, drive-root, or shared system folder.
fn folder(loc: &str) -> Option<String> {
    let s = loc.trim().trim_matches('"').trim();
    if s.is_empty() {
        return None;
    }
    let p = super::apps::expand(s);
    let p = p.trim().trim_matches('"').trim();
    let b = p.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || !matches!(b[2], b'\\' | b'/') {
        return None;
    }
    if Path::new(p).components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::CurDir)) {
        return None;
    }
    let p = p.trim_end_matches(['\\', '/']);
    if p.is_empty() || shared(p) { None } else { Some(p.to_string()) }
}

/// Bytes of the files under `dir`; links and junctions are left out, and the walk stops at `MAX_DEPTH` / `left` entries.
fn dir_bytes(dir: &Path, depth: u8, left: &mut u32) -> u64 {
    if depth > MAX_DEPTH || *left == 0 {
        return 0;
    }
    if depth == 0 {
        let Ok(m) = std::fs::symlink_metadata(dir) else { return 0 };
        if m.file_attributes() & REPARSE_POINT != 0 {
            return 0;
        }
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut total = 0u64;
    for e in rd.flatten() {
        if *left == 0 {
            break;
        }
        *left -= 1;
        let path = e.path();
        let Ok(m) = std::fs::symlink_metadata(&path) else { continue };
        if m.file_attributes() & REPARSE_POINT != 0 {
            continue;
        }
        if m.is_dir() { total += dir_bytes(&path, depth + 1, left); } else { total += m.len(); }
    }
    total
}

/// Measures the install folders of the programs the registry gave no size, once per run; `done` runs when something
/// was found (a `PostMessage`, so the page is read again).
pub fn measure(apps: &[App], done: impl FnOnce() + Send + 'static) {
    if STARTED.load(Relaxed) {
        return;
    }
    let todo: Vec<String> = apps.iter().filter(|a| a.kb == 0).filter_map(|a| folder(&a.location)).collect();
    if todo.is_empty() || STARTED.swap(true, Relaxed) {
        return;
    }
    let spawned = std::thread::Builder::new().spawn(move || {
        let mut found = false;
        for dir in todo {
            let mut left = MAX_ENTRIES;
            let kb = kb_from_bytes(dir_bytes(Path::new(&dir), 0, &mut left));
            if kb > 0 {
                if let Ok(mut m) = MEASURED.lock() {
                    m.insert(dir, kb);
                    found = true;
                }
            }
        }
        if found {
            done();
        }
    });
    if spawned.is_err() {
        STARTED.store(false, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_become_whole_kb_and_nothing_stays_unknown() {
        assert_eq!(kb_from_bytes(0), 0);
        assert_eq!(kb_from_bytes(1), 1);
        assert_eq!(kb_from_bytes(1024), 1);
        assert_eq!(kb_from_bytes(1025), 2);
        assert_eq!(kb_from_bytes(3 << 30), 3 << 20);
    }

    #[test]
    fn a_missing_size_is_measured_once_in_a_thread() {
        let dir = std::env::temp_dir().join(format!("rs-app-measure-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.bin"), [0u8; 4096]).unwrap();
        let loc = dir.to_string_lossy().into_owned();
        let app = App {
            name: "rs-probe".into(), search_name: "rs-probe".into(), version: String::new(),
            uninstall: String::new(), date: String::new(), kb: 0,
            location: loc.clone(), icon: None,
        };
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = flag.clone();
        measure(&[app], move || seen.store(true, Relaxed));
        for _ in 0..100 {
            if kb_of(&loc) == Some(4) && flag.load(Relaxed) {
                std::fs::remove_dir_all(&dir).unwrap();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("no measured size appeared");
    }

    #[test]
    fn only_local_program_folders_are_measured() {
        assert_eq!(folder(""), None);
        assert_eq!(folder(r#"\\server\share\app"#), None);
        assert_eq!(folder("//server/share/app"), None);
        assert_eq!(folder("C:foo"), None);
        assert_eq!(folder("C:\\"), None);
        assert_eq!(folder(r"C:\Program Files"), None); // shared by many programs
        assert_eq!(folder("C:/Program Files"), None);
        assert_eq!(folder(r"C:\Program Files (x86)"), None);
        let dir = std::env::temp_dir().join(format!("rs-app-size-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.bin"), [0u8; 1000]).unwrap();
        std::fs::write(dir.join("sub/b.bin"), [0u8; 24]).unwrap();
        let quoted = format!("\"{}\"", dir.display());
        assert_eq!(folder(&quoted).as_deref(), Some(dir.to_string_lossy().as_ref()));
        let mut left = MAX_ENTRIES;
        assert_eq!(dir_bytes(&dir, 0, &mut left), 1024);
        let mut again = MAX_ENTRIES;
        assert_eq!(kb_from_bytes(dir_bytes(&dir, 0, &mut again)), 1);
        // a spent budget stops the walk
        let mut small = 1;
        assert!(dir_bytes(&dir, 0, &mut small) < 1024);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
