//! Notices that a program was replaced in place (an update keeps its path) and gives its new icon. The icon caches are
//! keyed by path, and so is the shell's own cache inside this process: it answers with the old picture until the
//! process ends, whatever SHChangeNotify, SHUpdateImage or FileIconInit are told. The new icon is read from the file.

use super::*;
use std::collections::BTreeSet;

const EVERY: u32 = 5; // status ticks (seconds) between two looks at the files

/// What tells one build of a file from the next: last write time (100 ns units) and size.
type Stamp = (u64, u64);

/// Lower-case paths replaced since the bar started.
static REPLACED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

#[derive(Default)]
struct Watch {
    // every file ever asked for: the shell keeps the old picture of a program that is closed and off the bar as well
    known: HashMap<String, Stamp>,
    moving: HashMap<String, Stamp>, // a different one seen at the last look: an installer may still be writing it
    links: HashMap<String, String>, // shortcut -> the file its icon comes from
}

impl Watch {
    /// The paths whose file differs from the known one and has stayed the same for two looks. A file that cannot be
    /// read now (gone in the middle of an update) keeps its old stamp, so its successor is still noticed.
    fn look(&mut self, paths: BTreeSet<String>, stamp: impl Fn(&str) -> Option<Stamp>) -> Vec<String> {
        for p in paths {
            if !self.known.contains_key(&p) && let Some(now) = stamp(&p) {
                self.known.insert(p, now);
            }
        }
        let mut changed = Vec::new();
        for (p, old) in &mut self.known {
            let Some(now) = stamp(p) else { continue };
            if *old == now {
                self.moving.remove(p);
            } else if self.moving.insert(p.clone(), now) == Some(now) {
                self.moving.remove(p);
                *old = now;
                changed.push(p.clone());
            }
        }
        changed
    }
}

/// `path` as the watch keeps it, None unless it is a full file path.
fn watched(path: &str) -> Option<String> {
    (path.get(1..3) == Some(r":\") || path.starts_with(r"\\")).then(|| path.to_lowercase())
}

fn stamp_of(path: &str) -> Option<Stamp> {
    use std::os::windows::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| (m.last_write_time(), m.file_size()))
}

/// Where the icon of shortcut `lnk` comes from: the icon file it names, else its target.
unsafe fn link_source(lnk: &str) -> Option<(String, i32)> {
    let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    sl.cast::<IPersistFile>().ok()?.Load(PCWSTR(wide(lnk).as_ptr()), STGM(0)).ok()?;
    let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]);
    let (mut b, mut idx) = ([0u16; 520], 0);
    if sl.GetIconLocation(&mut b, &mut idx).is_ok() && b[0] != 0 {
        return Some((expand_env(&text(&b)), idx));
    }
    b = [0; 520];
    sl.GetPath(&mut b, null_mut(), 0).ok()?;
    (b[0] != 0).then(|| (text(&b), 0))
}

/// The program behind a Start menu entry ("shell:AppsFolder\<app id>"). None for one that starts it with arguments (a
/// web app, a browser profile): its icon is its own, not the program's.
unsafe fn entry_source(path: &str) -> Option<(String, i32)> {
    use windows::Win32::{Foundation::PROPERTYKEY, UI::Shell::{IShellItem2, SHCreateItemFromParsingName}};
    const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
    const ARGS: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674), pid: 100 };
    let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
    let get = |key: &PROPERTYKEY| {
        let p = item.GetString(key).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s.filter(|s| !s.is_empty())
    };
    if get(&ARGS).is_some() { None } else { Some((get(&TARGET)?, 0)) }
}

/// The new icon of a program, shortcut or Start menu entry whose file was replaced while the bar runs, null for all
/// others: those the shell draws.
pub(super) unsafe fn replaced_icon(path: &str, px: i32) -> HICON {
    let is_replaced = |f: &str| REPLACED.lock().unwrap_or_else(|e| e.into_inner()).contains(&f.to_lowercase());
    if REPLACED.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
        return null_mut();
    }
    let source = if super::icons::is_apps_folder(path) {
        entry_source(path)
    } else if path.to_lowercase().ends_with(".lnk") {
        link_source(path)
    } else {
        Some((path.to_string(), 0))
    };
    match source {
        Some((file, idx)) if is_replaced(&file) => relaunch_icon(&format!("{file},{idx}"), px),
        _ => null_mut(),
    }
}

/// Every status tick: reloads the icons when the last look found a replaced program, and now and then looks again.
/// The files are read on a worker, a path may be on a slow or lost network drive.
pub(crate) unsafe fn watch_icons(tick: u32) {
    static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
    static BUSY: AtomicBool = AtomicBool::new(false);
    static CHANGED: AtomicBool = AtomicBool::new(false);
    if CHANGED.swap(false, Relaxed) {
        reload_icons();
    }
    if !tick.is_multiple_of(EVERY) {
        return;
    }
    let mut paths: BTreeSet<String> = EXE_CACHE.with_borrow(|m| m.values().filter_map(|(_, exe)| watched(exe)).collect());
    EXE_ICONS.with_borrow(|m| paths.extend(m.keys().filter_map(|k| watched(&icon_res(k.strip_prefix("relaunch:")?).0))));
    let links: Vec<String> = PINS.with_borrow(|pins| {
        paths.extend(pins.iter().filter_map(|p| watched(&p.target)));
        pins.iter().map(|p| wstr_of(&p.lnk)).collect()
    });
    crate::shared::spawn_one(&BUSY, move || {
        let mut guard = WATCH.lock().unwrap_or_else(|e| e.into_inner());
        let watch = guard.get_or_insert_default();
        if links.iter().any(|l| !watch.links.contains_key(l)) {
            unsafe {
                let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                for l in links {
                    watch.links.entry(l).or_insert_with_key(|l| link_source(l).map(|s| s.0).unwrap_or_default());
                }
                if com { windows::Win32::System::Com::CoUninitialize(); }
            }
        }
        paths.extend(watch.links.values().filter_map(|f| watched(f)));
        let changed = watch.look(paths, stamp_of);
        if !changed.is_empty() {
            REPLACED.lock().unwrap_or_else(|e| e.into_inner()).extend(changed);
            CHANGED.store(true, Relaxed);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = r"d:\app\a.exe";

    fn paths(p: &[&str]) -> BTreeSet<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_program_replaced_in_place_is_reported_once() {
        let (mut w, p) = (Watch::default(), paths(&[APP]));
        assert!(w.look(p.clone(), |_| Some((1, 10))).is_empty(), "the first look only remembers");
        assert!(w.look(p.clone(), |_| Some((1, 10))).is_empty());
        assert!(w.look(p.clone(), |_| Some((2, 10))).is_empty(), "it may still be written");
        assert_eq!(w.look(p.clone(), |_| Some((2, 10))), [APP]);
        assert!(w.look(p.clone(), |_| Some((2, 10))).is_empty());
    }

    #[test]
    fn a_file_still_being_written_or_missing_waits() {
        let (mut w, p) = (Watch::default(), paths(&[APP]));
        w.look(p.clone(), |_| Some((1, 10)));
        assert!(w.look(p.clone(), |_| None).is_empty(), "removed by the installer");
        assert!(w.look(p.clone(), |_| Some((2, 5))).is_empty());
        assert!(w.look(p.clone(), |_| Some((3, 9))).is_empty(), "it grew since the last look");
        assert_eq!(w.look(p.clone(), |_| Some((3, 9))), [APP]);
    }

    #[test]
    fn a_program_updated_while_it_is_off_the_bar_is_reported() {
        let mut w = Watch::default();
        w.look(paths(&[APP]), |_| Some((1, 10)));
        w.look(paths(&[]), |_| Some((2, 10)));
        assert_eq!(w.look(paths(&[]), |_| Some((2, 10))), [APP]);
    }

    #[test]
    fn only_full_paths_are_watched() {
        assert_eq!(watched(r"D:\App\A.exe").as_deref(), Some(APP));
        assert_eq!(watched(r"\\PC\share\a.exe").as_deref(), Some(r"\\pc\share\a.exe"));
        for k in ["a.exe", "shell:appsfolder\\x", "", "я"] {
            assert_eq!(watched(k), None, "{k}");
        }
    }
}
