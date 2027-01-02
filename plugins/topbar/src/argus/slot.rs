//! Some Argus versions keep placing their child in the original Explorer taskbar's coordinates.
//! Move a clipped parent instead, so a fresh Argus paint cannot undo the alignment.
use super::*;

thread_local! {
    static SLOT: Cell<HWND> = const { Cell::new(null_mut()) };
    static LAST: Cell<Option<[i32; 6]>> = const { Cell::new(None) };
}

pub(super) fn parent(bar: HWND) -> HWND {
    let slot = SLOT.get();
    if slot.is_null() { bar } else { slot }
}

fn position(right: i32, sys: i32, tray: i32, pad: i32, strip: i32) -> Option<i32> {
    let target = sys - tray - pad;
    (right > strip && target > strip && sys > 0).then_some(target - right)
}

pub(super) fn aligned() -> bool { LAST.get().is_some() }

/// Position the parent relative to the bar. Its region is just the readings, never the task buttons.
pub(super) unsafe fn align(bar: HWND, m: HWND, origin: POINT, w: i32, h: i32, sys: i32) -> Option<i32> {
    let mut cr: RECT = zeroed();
    if GetClientRect(bar, &mut cr) == 0 || h < 1 || h > cr.bottom || sys > cr.right { return None; }
    let tray = sc(24) * tray_count() as i32;
    let right = origin.x + w;
    let pad = sc(3);
    let dx = position(right, sys, tray, pad, w)?;
    let dy = (cr.bottom - h) / 2 - origin.y;
    let key = [origin.x, origin.y, w, h, dx, dy];
    if LAST.get() == Some(key) { return Some(tray + pad); }

    let mut slot = SLOT.get();
    if slot.is_null() {
        let cls = wide("WinRustArgusSlot");
        let hi = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: hi, lpszClassName: cls.as_ptr(), ..zeroed() });
        slot = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_NOPARENTNOTIFY, cls.as_ptr(), null(), WS_CHILD,
            0, 0, cr.right, cr.bottom, bar, null_mut(), hi, null());
        if slot.is_null() { return None; }
        if SetParent(m, slot).is_null() {
            DestroyWindow(slot);
            return None;
        }
        SLOT.set(slot);
    }
    let clip = CreateRectRgn(origin.x, origin.y, right, origin.y + h);
    if clip.is_null() { return None; }
    if SetWindowRgn(slot, clip, 1) == 0 {
        DeleteObject(clip);
        return None;
    }
    // SetWindowRgn owns clip on success. Width includes the child's original x coordinate.
    if SetWindowPos(slot, null_mut(), dx, dy, right, origin.y + h, SWP_NOACTIVATE | SWP_SHOWWINDOW) == 0 {
        return None;
    }
    LAST.set(Some(key));
    Some(tray + pad)
}

pub(super) unsafe fn detach(m: HWND, target: HWND) {
    let slot = SLOT.get();
    if slot.is_null() { return; }
    LAST.set(None);
    if GetParent(m) == slot {
        // SetParent preserves the screen position. Undo our translation first when Argus switches sides.
        SetWindowPos(slot, null_mut(), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        if SetParent(m, target).is_null() { return; }
    }
    SLOT.set(null_mut());
    DestroyWindow(slot);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_different_explorer_anchors_to_the_same_compact_edge() {
        for right in [2043, 2085, 2127] {
            let dx = position(right, 2235, 84, 5, 186).unwrap();
            assert_eq!(right + dx, 2146);
            assert_eq!(right + position(right, 2235, 126, 5, 198).unwrap(), 2104);
        }
        assert_eq!(position(0, 2235, 84, 5, 186), None);
        assert_eq!(position(2043, 230, 84, 5, 186), None);
    }

    #[test]
    fn moving_the_strip_to_the_left_releases_the_tray_and_undoes_the_offset() {
        unsafe {
            // Hidden windows only. The offset moves a tray-side strip past the middle of a narrow bar.
            let hi = GetModuleHandleW(null());
            let bar = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 30, 20, 800, 80, null_mut(), null_mut(), hi, null());
            let m = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_CHILD, 520, 0, 140, 60, bar, null_mut(), hi, null());
            assert!(!m.is_null());
            ARGUS.set(m as isize);
            HOME.set(bar as isize);
            TRAY_KEY.set((480, 0, 800, 80));
            align(bar, m, POINT { x: 520, y: 0 }, 140, 60, 480).unwrap();
            follow(bar, m);
            assert!(AT_TRAY.get());
            assert!(SPAN.get() >= 140);
            SetWindowPos(m, null_mut(), 8, 0, 140, 60, SWP_NOZORDER | SWP_NOACTIVATE);
            follow(bar, m);
            assert_eq!(GetParent(m), bar);
            assert!(!aligned());
            assert!(!AT_TRAY.get());
            assert_eq!(width(), 0);
            let mut r: RECT = zeroed();
            assert_ne!(GetWindowRect(m, &mut r), 0);
            assert_eq!((r.left, r.top), (38, 20));
            SetWindowPos(m, null_mut(), 520, 0, 120, 60, SWP_NOZORDER | SWP_NOACTIVATE);
            follow(bar, m);
            assert!(AT_TRAY.get());
            assert!(SPAN.get() >= 140);
            release(bar);
            assert_eq!(SPAN.get(), 0);
            assert_eq!(GetParent(m), bar);
            TRAY_KEY.set((0, 0, 0, 0));
            DestroyWindow(bar);
        }
    }

    #[test]
    fn host_clips_the_child_without_intercepting_adjacent_buttons() {
        unsafe {
            let hi = GetModuleHandleW(null());
            let bar = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, 800, 80, null_mut(), null_mut(), hi, null());
            let m = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_CHILD, 300, 0, 140, 60, bar, null_mut(), hi, null());
            assert!(!m.is_null());
            let free = align(bar, m, POINT { x: 300, y: 0 }, 140, 60, 720).unwrap();
            let slot = parent(bar);
            assert_eq!(GetParent(m), slot);
            let mut r: RECT = zeroed();
            assert_ne!(GetWindowRect(m, &mut r), 0);
            assert_eq!((r.right, r.top), (720 - free, 10));
            let clip = CreateRectRgn(0, 0, 0, 0);
            assert!(GetWindowRgn(slot, clip) != 0);
            assert_eq!(PtInRegion(clip, 299, 30), 0);
            assert_ne!(PtInRegion(clip, 300, 30), 0);
            assert_eq!(PtInRegion(clip, 440, 30), 0);
            DeleteObject(clip);
            detach(m, bar);
            assert_eq!(GetParent(m), bar);
            assert_eq!(IsWindow(slot), 0);
            DestroyWindow(bar);
        }
    }
}
