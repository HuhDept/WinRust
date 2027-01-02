//! Publishes each horizontal bar's exact tray start and app-icons end on its HWND so companion overlays
//! (`view-bar-spotify`, `rusty-lyrics`) read exact coordinates via `GetPropW` (UIPI-safe, O(1)) instead of
//! guessing `Shell_TrayWnd` or screen-scraping pixels with `BitBlt`.

use super::*;
use std::sync::atomic::AtomicU32;

pub(crate) const PROP_TRAY_X: &str = "WinRust.BarTrayX";
pub(crate) const PROP_ICONS_END: &str = "WinRust.BarIconsEnd";
const MSG_NAME: &str = "WinRust.BarLayout";

static LAYOUT_MSG: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static PUBLISHED: RefCell<HashMap<isize, (i32, i32)>> = RefCell::new(HashMap::new());
}

/// Non-zero property payload for a non-negative client X coordinate (`0` / `NULL` means absent).
pub(crate) fn encode_coord(x: i32) -> isize {
    (x.max(0) + 1) as isize
}

#[cfg(test)]
pub(crate) fn decode_coord(raw: isize) -> Option<i32> {
    (raw > 0).then_some(raw as i32 - 1)
}

fn layout_msg() -> u32 {
    let cached = LAYOUT_MSG.load(Relaxed);
    if cached != 0 {
        return cached;
    }
    let m = unsafe { RegisterWindowMessageW(wide(MSG_NAME).as_ptr()) };
    if m != 0 {
        LAYOUT_MSG.store(m, Relaxed);
    }
    m
}

/// Updates the published layout properties only when `(tray_x, icons_end)` changed, and notifies visible overlays.
pub(crate) unsafe fn publish(hwnd: HWND, tray_x: i32, icons_end: i32) -> bool {
    if hwnd.is_null() {
        return false;
    }
    let next = (tray_x.max(0), icons_end.max(0));
    let changed = PUBLISHED.with_borrow_mut(|map| {
        if map.get(&(hwnd as isize)) == Some(&next) {
            return false;
        }
        map.insert(hwnd as isize, next);
        true
    });
    if !changed {
        return false;
    }
    SetPropW(hwnd, wide(PROP_TRAY_X).as_ptr(), encode_coord(next.0) as HANDLE);
    SetPropW(hwnd, wide(PROP_ICONS_END).as_ptr(), encode_coord(next.1) as HANDLE);
    notify_overlays();
    true
}

/// Removes published properties when a bar window is destroyed.
pub(crate) unsafe fn clear(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    PUBLISHED.with_borrow_mut(|map| {
        map.remove(&(hwnd as isize));
    });
    RemovePropW(hwnd, wide(PROP_TRAY_X).as_ptr());
    RemovePropW(hwnd, wide(PROP_ICONS_END).as_ptr());
}

unsafe fn notify_overlays() {
    let msg = layout_msg();
    if msg == 0 {
        return;
    }
    for class in ["ViewBarSpotify", "rusty-lyrics"] {
        let wclass = wide(class);
        let mut h = null_mut();
        loop {
            h = FindWindowExW(null_mut(), h, wclass.as_ptr(), null());
            if h.is_null() {
                break;
            }
            if IsWindowVisible(h) != 0 {
                PostMessageW(h, msg, 0, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_non_negative_coords() {
        assert_eq!(decode_coord(0), None);
        assert_eq!(decode_coord(-1), None);
        for x in [0, 1, 42, 1600, 3840] {
            assert_eq!(decode_coord(encode_coord(x)), Some(x));
        }
        assert_eq!(decode_coord(encode_coord(-15)), Some(0));
    }

    #[test]
    fn publishes_deduplicates_and_clears_window_properties() {
        unsafe {
            let h = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, 10, 10, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
            assert!(!h.is_null());
            assert!(publish(h, 1520, 980));
            assert!(!publish(h, 1520, 980), "unchanged layout must skip redundant property writes");
            assert_eq!(decode_coord(GetPropW(h, wide(PROP_TRAY_X).as_ptr()) as isize), Some(1520));
            assert_eq!(decode_coord(GetPropW(h, wide(PROP_ICONS_END).as_ptr()) as isize), Some(980));
            assert!(publish(h, 1500, 980));
            assert_eq!(decode_coord(GetPropW(h, wide(PROP_TRAY_X).as_ptr()) as isize), Some(1500));
            clear(h);
            assert_eq!(decode_coord(GetPropW(h, wide(PROP_TRAY_X).as_ptr()) as isize), None);
            assert_eq!(decode_coord(GetPropW(h, wide(PROP_ICONS_END).as_ptr()) as isize), None);
            DestroyWindow(h);
        }
    }
}
