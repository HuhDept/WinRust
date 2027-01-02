//! topbar: bar vs overflow tray icon ordering and persisted overflow order.

use super::*;
pub(super) use super::click::post_icon_at;
#[cfg(test)]
pub(super) use super::click::packed_position;

thread_local! {
    pub(super) static OVER_ORDER: RefCell<OverflowOrder> = RefCell::new(OverflowOrder::read(appdata_file("topbar-overflow-order.txt")));
}

fn with_tray<R>(f: impl FnOnce(&[TIcon], &[String], bool) -> R) -> R {
    let all = show_all_icons();
    SHOWN.with_borrow(|shown| TAPPS.with_borrow(|icons| f(icons, shown.as_deref().unwrap_or_default(), all)))
}

fn kept(icon: &TIcon, shown: &[String], all: bool) -> bool {
    all || shown.contains(&icon.key)
}

/// Indices into TAPPS of the icons kept on the bar; the rest live in the chevron flyout ("every icon" keeps none there).
pub(crate) fn bar_idx() -> Vec<usize> {
    if second::hides().tray {
        return Vec::new();
    }
    with_tray(|t, shown, all| {
        let visible = t.iter().enumerate().filter(|(_, icon)| !icon.hidden);
        if shown.is_empty() {
            return if all { visible.map(|(i, _)| i).collect() } else { Vec::new() };
        }
        // Look up each rank once. The registration index breaks ties for duplicate and unsaved keys.
        let mut ranked: Vec<_> = visible.filter_map(|(i, icon)| {
            let rank = shown.iter().position(|key| *key == icon.key);
            (all || rank.is_some()).then_some((rank.unwrap_or(usize::MAX), i))
        }).collect();
        ranked.sort_unstable();
        ranked.into_iter().map(|(_, i)| i).collect()
    })
}

/// Puts `key` where `target` is: before it when moving left, after it when moving right.
pub(super) fn move_key(list: &mut Vec<String>, key: &str, target: &str) {
    let find = |l: &[String], k: &str| l.iter().position(|x| x == k);
    let (Some(from), Some(to)) = (find(list, key), find(list, target)) else { return };
    let k = list.remove(from);
    list.insert(to, k);
}

fn move_registered(cur: &mut Vec<String>, keys: impl IntoIterator<Item = String>, key: &str, target: &str) {
    for k in keys {
        if !cur.contains(&k) { cur.push(k); }
    }
    move_key(cur, key, target);
}

/// A tray icon dragged onto another one on the bar.
pub(crate) fn drag_shown(key: &str, target: &str) {
    let mut cur = SHOWN.with_borrow(|s| s.clone()).unwrap_or_default();
    // "show every icon": what is on the bar need not be in the list yet
    let keys: Vec<String> = TAPPS.with_borrow(|t| bar_idx().into_iter().map(|i| t[i].key.clone()).collect());
    move_registered(&mut cur, keys, key, target);
    let _ = winrust_common::user_fs::write(appdata_file("topbar-tray.txt"), cur.join("\n"));
    SHOWN.set(Some(cur));
    unsafe { second::invalidate(); }
}

/// Windows 11 keeps a "show on the taskbar" choice per icon (Settings, Personalization, Taskbar, other system tray icons):
/// the bar starts from it until the user makes choices of their own here. Exe names, lowercase, as `TIcon::key`.
/// Windows 10 has only the global "Always show all icons", which `style::tray_all` follows.
pub(crate) fn windows_promoted() -> Option<Vec<String>> {
    if !winrust_common::win11() {
        return None;
    }
    use winrust_common::reg;
    const KEY: &str = r"HKCU\Control Panel\NotifyIconSettings";
    let shown: Vec<String> = reg::subkeys(KEY)
        .into_iter()
        .map(|id| format!(r"{KEY}\{id}"))
        .filter(|k| reg::get_dword(k, "IsPromoted") == Some(1))
        .filter_map(|k| reg::get_text(&k, "ExecutablePath"))
        .filter_map(|p| p.rsplit('\\').next().map(str::to_lowercase))
        .collect();
    (!shown.is_empty()).then_some(shown)
}
/// True when the chevron has something to show: at least one tray icon lives only in its flyout.
pub(crate) fn chevron_shown() -> bool {
    !second::hides().tray && with_tray(|icons, shown, all| !all && icons.iter().any(|x| !x.hidden && !kept(x, shown, all)))
}

/// Bar slots of the tray: the icons kept on the bar, plus the chevron when it is shown.
pub(crate) fn tray_count() -> usize {
    if second::hides().tray { return 0; } // as `bar_idx`: the slots of icons this dock does not draw would stay as a clickable gap
    // Layout needs only the slot count. Leave both saved orders untouched.
    with_tray(|icons, shown, all| {
        let mut count = 0;
        let mut overflow = false;
        for icon in icons.iter().filter(|x| !x.hidden) {
            if kept(icon, shown, all) { count += 1; } else { overflow = true; }
        }
        count + usize::from(overflow)
    })
}

/// Bar slot of tray icon `k` (0-based among the icons kept on the bar): the chevron takes slot 0 when it is shown.
pub(crate) fn tray_slot(k: usize, chevron: bool) -> usize {
    k + usize::from(chevron)
}

// Overflow fixtures need an overflow even on machines configured to show every icon.
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_SHOW_ALL: Cell<Option<bool>> = const { Cell::new(None) };
}

fn show_all_icons() -> bool {
    #[cfg(test)]
    if let Some(all) = TEST_SHOW_ALL.get() { return all; }
    i18n::style::tray_all()
}

pub(super) struct OverflowOrder { pub(super) file: PathBuf, pub(super) keys: Vec<String> }

impl OverflowOrder {
    pub(super) fn read(file: PathBuf) -> Self {
        let keys = std::fs::read_to_string(&file).unwrap_or_default().lines().map(str::to_owned).collect();
        Self { file, keys }
    }
}

/// No restart-stable identity exists for identical non-GUID instances. Keep those distinct only for this run.
pub(super) fn overflow_key(icons: &mut [TIcon], exe: &str, uid: u32, guid: [u8; 16], hwnd: HWND) -> String {
    if guid != [0; 16] { return format!("{:032x}", u128::from_be_bytes(guid)); }
    if exe.is_empty() { return format!("\0{uid}:{:x}", hwnd as usize); }
    let base = if exe.rsplit('\\').next() == Some("intelgraphicssoftware.exe") { exe.to_owned() } else { format!("{uid}:{exe}") };
    let instance = |h: HWND| format!("{base}\0{:x}", h as usize);
    let mut ambiguous = false;
    for t in icons {
        if t.overflow_key.split('\0').next() == Some(base.as_str()) {
            ambiguous = true;
            if t.overflow_key == base {
                t.overflow_key = instance(t.hwnd);
                OVER_ORDER.with_borrow_mut(|order| {
                    if let Some(old) = order.keys.iter_mut().find(|k| **k == base) { old.clone_from(&t.overflow_key); }
                });
            }
        }
    }
    if ambiguous { return instance(hwnd); }
    // All previous instances may have exited between drags. Claim their first position, discard stale handles.
    OVER_ORDER.with_borrow_mut(|order| {
        let mut first = true;
        order.keys.retain_mut(|k| {
            if k.split('\0').next() != Some(base.as_str()) { return true; }
            k.truncate(base.len());
            std::mem::replace(&mut first, false)
        });
    });
    base
}

pub(crate) fn drag_overflow(keys: impl IntoIterator<Item = String>, key: &str, target: &str) {
    // Keep places for absent apps. HWND-qualified keys can order indistinguishable instances now, never across restarts.
    let keys: Vec<_> = keys.into_iter().collect();
    OVER_ORDER.with_borrow_mut(|order| {
        let mut seen = std::collections::HashSet::new();
        order.keys.retain_mut(|k| {
            if let Some((base, _)) = k.split_once('\0')
                && !keys.contains(k) {
                    if base.is_empty() || keys.iter().any(|live| live.split_once('\0').is_some_and(|(b, _)| b == base)) { return false; }
                    k.truncate(base.len()); // last instance disappeared: keep its durable place
                }
            seen.insert(k.clone())
        });
        move_registered(&mut order.keys, keys, key, target);
        let mut saved = Vec::new();
        for k in &order.keys {
            let base = k.split('\0').next().unwrap_or_default();
            if !base.is_empty() && !saved.contains(&base) { saved.push(base); }
        }
        let _ = winrust_common::user_fs::write(&order.file, saved.join("\n"));
    });
}

/// Indices into TAPPS of the icons only the flyout shows (everything not kept on the bar).
pub(crate) fn over_idx() -> Vec<usize> {
    with_tray(|t, shown, all| {
        if all { return Vec::new(); }
        let mut cells: Vec<_> = (0..t.len()).filter(|&i| !t[i].hidden && !kept(&t[i], shown, all)).collect();
        OVER_ORDER.with_borrow(|order| {
            if !order.keys.is_empty() {
                cells.sort_by_key(|&i| order.keys.iter().position(|k| *k == t[i].overflow_key).unwrap_or(usize::MAX));
            }
        });
        cells
    })
}

/// Adds `key` to the shown list, or removes it when it is already there.
pub(super) fn flip_shown(cur: &mut Vec<String>, key: &str) {
    match cur.iter().position(|k| k == key) {
        Some(p) => drop(cur.remove(p)),
        None => cur.push(key.to_string()),
    }
}

/// Back to the icons a fresh install keeps on the bar.
pub(crate) fn reset_shown() {
    let _ = winrust_common::user_fs::remove_file(appdata_file("topbar-tray.txt"));
    SHOWN.set(windows_promoted());
    unsafe { second::invalidate(); }
    OVER_ORDER.with_borrow_mut(|order| { let _ = winrust_common::user_fs::remove_file(&order.file); order.keys.clear(); });
}

pub(crate) fn toggle_shown(key: &str) {
    let mut cur = SHOWN.with_borrow(|s| s.clone()).unwrap_or_else(|| TAPPS.with_borrow(|t| bar_idx().into_iter().map(|i| t[i].key.clone()).collect()));
    flip_shown(&mut cur, key);
    let _ = winrust_common::user_fs::write(appdata_file("topbar-tray.txt"), cur.join("\n"));
    SHOWN.set(Some(cur));
    unsafe { second::invalidate(); }
}

