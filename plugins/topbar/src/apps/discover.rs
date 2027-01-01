//! Top-level window discovery that still finds windows hidden from `EnumWindows` (#5527).
//!
//! Anti-cheat drivers (such as EMAC) can filter a game's windows out of `EnumWindows` while leaving
//! them in the desktop's child list and still delivering WinEvents for them. We take `EnumWindows`
//! as the primary z-order snapshot, splice in any desktop children it omitted at their z-order
//! position, and append any live desktop children seen via WinEvent hooks if both walks miss them.

use std::collections::HashSet;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_PARENT, GW_CHILD, GW_HWNDNEXT, GetAncestor, GetDesktopWindow, GetWindow,
    GetWindowThreadProcessId, IsWindow,
};

const MAX_DESKTOP_WALK: usize = 4096;
const MAX_TRACKED: usize = 512;

static TRACKED: Mutex<Vec<(isize, u32)>> = Mutex::new(Vec::new());

/// Records a top-level desktop child observed via WinEvent so it stays discoverable even if hidden
/// from `EnumWindows` and desktop child walks.
pub(crate) unsafe fn note_tracked_window(w: HWND) {
    if w.is_null() {
        return;
    }
    let desktop = GetDesktopWindow();
    if desktop.is_null() || GetAncestor(w, GA_PARENT) != desktop {
        return;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(w, &mut pid);
    if pid == 0 || pid == GetCurrentProcessId() {
        return;
    }
    let mut list = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    record_tracked(&mut list, w as isize, pid, MAX_TRACKED);
}

/// Drops a destroyed window from the WinEvent fallback list.
pub(crate) fn forget_tracked_window(w: HWND) {
    if w.is_null() {
        return;
    }
    let raw = w as isize;
    let mut list = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|&(h, _)| h != raw);
}

/// All top-level windows in front-to-back z-order, including desktop children filtered out of `EnumWindows`.
pub(crate) unsafe fn top_level_windows() -> Vec<HWND> {
    unsafe extern "system" fn push_hwnd(h: HWND, lp: LPARAM) -> i32 {
        (*(lp as *mut Vec<isize>)).push(h as isize);
        1
    }
    let mut enum_wins: Vec<isize> = Vec::new();
    EnumWindows(Some(push_hwnd), &mut enum_wins as *mut _ as LPARAM);

    let desktop = GetDesktopWindow();
    let walk_wins = if desktop.is_null() { Vec::new() } else { desktop_walk(desktop) };
    let tracked_wins = if desktop.is_null() { Vec::new() } else { live_tracked(desktop) };

    merge_top_level(&enum_wins, &walk_wins, &tracked_wins)
        .into_iter()
        .map(|h| h as HWND)
        .collect()
}

/// Taskbar-eligible visible app windows in front-to-back z-order.
pub(crate) unsafe fn collect_app_windows() -> Vec<HWND> {
    let mut wins = top_level_windows();
    wins.retain(|&h| super::exe::on_the_list(h, |_| false));
    wins
}

unsafe fn desktop_walk(desktop: HWND) -> Vec<isize> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut w = GetWindow(desktop, GW_CHILD);
    while !w.is_null() && out.len() < MAX_DESKTOP_WALK {
        let raw = w as isize;
        if !seen.insert(raw) {
            break;
        }
        out.push(raw);
        w = GetWindow(w, GW_HWNDNEXT);
    }
    out
}

unsafe fn live_tracked(desktop: HWND) -> Vec<isize> {
    let snap = TRACKED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if snap.is_empty() {
        return Vec::new();
    }
    let mut live = Vec::with_capacity(snap.len());
    let mut dead = Vec::new();
    for (raw, pid) in snap {
        let h = raw as HWND;
        let mut cur_pid = 0u32;
        if IsWindow(h) != 0 && GetAncestor(h, GA_PARENT) == desktop {
            GetWindowThreadProcessId(h, &mut cur_pid);
        }
        if cur_pid != 0 && cur_pid == pid {
            live.push(raw);
        } else {
            dead.push((raw, pid));
        }
    }
    if !dead.is_empty() {
        let mut list = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|entry| !dead.contains(entry));
    }
    live
}

fn record_tracked(list: &mut Vec<(isize, u32)>, raw: isize, pid: u32, cap: usize) {
    if raw == 0 || pid == 0 || cap == 0 {
        return;
    }
    if let Some(pos) = list.iter().position(|&(h, _)| h == raw) {
        list.remove(pos);
    } else if list.len() >= cap {
        list.remove(0);
    }
    list.push((raw, pid));
}

/// Merges `enum_wins` (primary z-order) with any windows only present in `walk_wins` (spliced right
/// after their nearest preceding window in `walk_wins`) and any remaining `tracked_wins`.
fn merge_top_level(enum_wins: &[isize], walk_wins: &[isize], tracked_wins: &[isize]) -> Vec<isize> {
    let mut out = Vec::with_capacity(enum_wins.len() + 4);
    let mut seen = HashSet::with_capacity(enum_wins.len() + 4);
    for &w in enum_wins {
        if w != 0 && seen.insert(w) {
            out.push(w);
        }
    }

    let mut anchor: Option<isize> = None;
    for &w in walk_wins {
        if w == 0 {
            continue;
        }
        if seen.contains(&w) {
            anchor = Some(w);
            continue;
        }
        let idx = match anchor.and_then(|a| out.iter().position(|&x| x == a)) {
            Some(pos) => pos + 1,
            None => 0,
        };
        out.insert(idx, w);
        seen.insert(w);
        anchor = Some(w);
    }

    for &w in tracked_wins {
        if w != 0 && seen.insert(w) {
            out.push(w);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{merge_top_level, record_tracked};

    #[test]
    fn merge_keeps_enum_order_when_nothing_is_missing() {
        assert_eq!(merge_top_level(&[1, 2, 3], &[1, 2, 3], &[2]), vec![1, 2, 3]);
    }

    #[test]
    fn merge_splices_hidden_windows_at_walk_z_order() {
        assert_eq!(merge_top_level(&[1, 3, 5], &[1, 2, 3, 4, 5], &[]), vec![1, 2, 3, 4, 5]);
        // Hidden windows at the very front stay ahead of the first EnumWindows entry in order.
        assert_eq!(merge_top_level(&[3, 4], &[1, 2, 3, 4], &[]), vec![1, 2, 3, 4]);
    }

    #[test]
    fn merge_appends_tracked_windows_and_deduplicates() {
        assert_eq!(merge_top_level(&[1, 2, 2], &[0, 1, 3, 2], &[0, 3, 4, 4]), vec![1, 3, 2, 4]);
    }

    #[test]
    fn record_tracked_refreshes_pid_and_enforces_cap() {
        let mut list = Vec::new();
        record_tracked(&mut list, 10, 100, 2);
        record_tracked(&mut list, 20, 200, 2);
        record_tracked(&mut list, 10, 101, 2);
        assert_eq!(list, vec![(20, 200), (10, 101)]);

        record_tracked(&mut list, 30, 300, 2);
        assert_eq!(list, vec![(10, 101), (30, 300)]);
    }
}
