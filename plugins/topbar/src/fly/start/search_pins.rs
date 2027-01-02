//! The pins that the app list does not hold, added to it off the UI thread so typing never stalls.

use std::collections::HashMap;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, LazyLock};
use super::*;
use super::favorites::pin_alive;
use super::pins_io::{resolved_pin_target, same_start_app_by};

static SYNC_BUSY: AtomicBool = AtomicBool::new(false);
static SYNC_DIRTY: AtomicBool = AtomicBool::new(false);

struct SyncBusyGuard;
impl Drop for SyncBusyGuard {
    fn drop(&mut self) {
        SYNC_BUSY.store(false, SeqCst);
    }
}

fn fold_key(p: &str) -> String {
    p.trim().to_lowercase()
}

/// Trimmed, lower-cased path -> lower-cased shortcut target (including empty negative entries) from `LNK_SEEN`.
pub(super) fn target_cache_from_links(links: &HashMap<Vec<u16>, (String, bool)>) -> HashMap<String, String> {
    links
        .iter()
        .map(|(path, (target, _))| {
            let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            (fold_key(&String::from_utf16_lossy(&path[..end])), target.to_lowercase())
        })
        .collect()
}

/// Snapshot pinned paths and keep only those that currently exist. Never call while holding `APPS` or on the UI thread.
pub(super) fn alive_search_pins() -> Vec<String> {
    let paths: Vec<String> = lock_pins().all_paths().into_iter().map(str::to_string).collect();
    paths.into_iter().filter(|p| pin_alive(p)).collect()
}

/// Coalesced background sync for search-only pins when pins change outside `load_apps()`.
pub(super) fn request_search_pin_sync() {
    if START_HW.load(Relaxed) == 0 && APPS_GEN.load(Acquire) == 0 {
        return;
    }
    SYNC_DIRTY.store(true, SeqCst);
    if SYNC_BUSY.swap(true, SeqCst) {
        return;
    }
    crate::shared::spawn(|| {
        let _guard = SyncBusyGuard;
        loop {
            while SYNC_DIRTY.swap(false, SeqCst) {
                sync_search_pins_now();
            }
            SYNC_BUSY.store(false, SeqCst);
            if !SYNC_DIRTY.load(SeqCst) || SYNC_BUSY.swap(true, SeqCst) {
                std::mem::forget(_guard);
                break;
            }
        }
    });
}

// The loader takes LNK_SEEN during a scan. Keep the last published index available
// for pin changes, even when the catalog was loaded with no pins.
type Targets = HashMap<String, String>;
static INDEX: LazyLock<Mutex<Arc<Targets>>> = LazyLock::new(|| Mutex::new(Arc::default()));

/// Called with APPS locked, alongside publication of the matching catalog.
pub(super) fn publish_targets(targets: Arc<Targets>) {
    *INDEX.lock().unwrap() = targets;
}

fn external_targets(pins: &[String], index: &Targets, resolve: impl Fn(&str) -> String) -> Targets {
    let mut extra = Targets::new();
    for p in pins {
        let key = fold_key(p);
        if key.ends_with(".lnk") && !index.contains_key(&key) {
            extra.entry(key).or_insert_with(|| resolve(p));
        }
    }
    extra
}

pub(super) fn sync_search_pins_now() {
    let _com = super::loader::Apartment::new();
    let search_pins = alive_search_pins();
    let index = INDEX.lock().unwrap().clone();
    let extra = external_targets(&search_pins, &index, resolved_pin_target);
    let mut apps = lock_apps();
    // A new catalog arrived while resolving external pins. Let the worker retry
    // with its index rather than falling back to shortcut I/O under APPS.
    if !Arc::ptr_eq(&index, &INDEX.lock().unwrap()) {
        SYNC_DIRTY.store(true, SeqCst);
        return;
    }
    let changed = sync_search_pins_by(&mut apps, &search_pins, |p| {
        let key = fold_key(p);
        index.get(&key).or_else(|| extra.get(&key)).cloned().unwrap_or(key)
    });
    drop(apps);
    if changed {
        APPS_GEN.fetch_add(1, Release);
        let hw = START_HW.load(Relaxed);
        if hw != 0 {
            unsafe { PostMessageW(hw as HWND, WM_APP_APPS, 0, 0) };
        }
    }
}

/// Pins from outside the catalog must still be searchable by the label shown on their tile.
#[cfg(test)]
pub(super) fn sync_search_pins(apps: &mut Vec<AppEntry>, pins: &[String]) -> bool {
    sync_search_pins_by(apps, pins, resolved_pin_target)
}

/// Same as `sync_search_pins`, reusing cached shortcut targets (including empty negative entries) before touching COM/disk.
pub(super) fn sync_search_pins_with_cache(
    apps: &mut Vec<AppEntry>,
    pins: &[String],
    cached_targets: &HashMap<String, String>,
) -> bool {
    sync_search_pins_by(apps, pins, |p| {
        let key = fold_key(p);
        if let Some(target) = cached_targets.get(&key) {
            return target.clone();
        }
        resolved_pin_target(p)
    })
}

pub(super) fn sync_search_pins_by(apps: &mut Vec<AppEntry>, pins: &[String], resolve: impl Fn(&str) -> String) -> bool {
    // Cache each resolved target for the duration of this sync pass so every path is resolved once at most.
    let mut targets = HashMap::<String, String>::new();
    let mut target = |p: &str| targets.entry(p.to_string()).or_insert_with(|| resolve(p)).clone();
    let folded: Vec<String> = pins.iter().map(|p| fold_key(p)).collect();
    let before = apps.len();
    let catalog: Vec<String> = apps.iter().filter(|a| !a.pin_search && !a.is_group).map(|a| a.path_str.clone()).collect();
    apps.retain(|a| !a.pin_search || (folded.iter().any(|p| a.path_is(p))
        && !catalog.iter().any(|p| same_start_app_by(p, &a.path_str, &mut target))));
    let mut changed = apps.len() != before;
    for (path, key) in pins.iter().zip(&folded) {
        // the pin's own entry first, over the whole list: most pins have one, and finding it reads nothing
        if apps.iter().any(|a| !a.is_group && a.path_is(key)) { continue; }
        if apps.iter().any(|a| !a.is_group && same_start_app_by(&a.path_str, path, &mut target)) { continue; }
        let name = crate::fly::app_name_for_path(apps, path);
        let mut app = AppEntry::new(name, wide(path), true); // not a new entry in All
        app.pin_search = true;
        apps.push(app);
        changed = true;
    }
    changed
}

#[test]
fn pin_changes_only_read_distinct_external_links() {
    let mut links = HashMap::new();
    links.insert(wide("Editor.lnk"), ("editor.exe".into(), true));
    links.insert(wide("Empty.lnk"), (String::new(), false));
    let index = target_cache_from_links(&links);
    drop(links); // the loader may already be scanning again
    let pins = ["EDITOR.lnk", "empty.LNK", "other.exe", "Alias.lnk", "alias.LNK"].map(String::from);
    let reads = std::cell::Cell::new(0);
    let extra = external_targets(&pins, &index, |p| {
        assert_eq!(p, "Alias.lnk");
        reads.set(reads.get() + 1);
        "editor.exe".into()
    });
    assert_eq!(reads.get(), 1);
    assert_eq!(extra["alias.lnk"], index["editor.lnk"]);
    assert!(!index.contains_key("alias.lnk"));
}
