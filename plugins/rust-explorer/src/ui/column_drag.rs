//! rust-explorer: dragging the column dividers of the details list, a step painted at once for the newest place of the pointer.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use winrust_common::backbuf::BackBuffer;

const MK_LBUTTON: usize = 0x0001;

/// A divider being dragged: its column, how far from the divider it was taken, the widths at the start.
#[derive(Clone, Copy)]
struct Drag { k: usize, grip: i32, from: [i32; 5] }

thread_local! {
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
    static HELD: Cell<bool> = const { Cell::new(false) }; // the header waits for the list
}

/// Width of the dragged column with the pointer at `x`: the divider stays as far from the pointer as it was taken.
fn target(d: &Drag, x: i32) -> i32 { x - d.grip - d.from[..d.k].iter().sum::<i32>() }

/// A zero-width header can share a divider with a visible one. Only move the visible column.
fn divider(widths: [i32; 5], item: i32) -> Option<usize> {
    let end = usize::try_from(item).ok()?;
    widths.get(..=end)?.iter().rposition(|&width| width > 0)
}

fn drag_widths(from: [i32; 5], k: usize, target: i32, avail: i32, fit: bool, folder: bool) -> [i32; 5] {
    let mins = drag_minimums(from, folder);
    if fit {
        let next = fitted::resized(from, mins, k, target, avail);
        // In fitted mode take the blank space first. Let an explicit Name drag keep going
        // by borrowing room from metadata once the last column reaches the edge.
        if k == 0 && folder && target > next[0] {
            return resized(next, mins, k, target).unwrap_or(next);
        }
        return next;
    }
    resized(from, mins, k, target).unwrap_or(from)
}

/// Apply each step relative to the initial widths so dragging back restores them.
unsafe fn resize_column(list: HWND, from: [i32; 5], k: usize, target: i32) {
    let fit = fitted::on();
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    let next = drag_widths(from, k, target, columns_right(cr.right), fit, folder_columns());
    let cur = widths_now(list);
    let Some(left) = changed_from(cur, next, sc(60)) else { return };
    if fit && k == 0 { fitted::dragged(next[0]); }
    let mut want = COL_W.get();
    for j in 1..5 {
        if from[j] > 0 { want[j - 1] = next[j]; }
    }
    COL_W.set(want);
    // on a big screen most of the list is the names left of the divider, which stay as they are: drawing them again for
    // each step took longer than a frame. Switching the redraw back on marks everything, so what was marked before is kept.
    let mut old: RECT = std::mem::zeroed();
    let waiting = GetUpdateRect(list, &mut old, 0) != 0;
    set_widths(list, cur, next);
    ValidateRect(list, ptr::null());
    if waiting { InvalidateRect(list, &old, 0); }
    InvalidateRect(list, &rc(left, 0, cr.right, cr.bottom), 0);
}

unsafe fn finish(list: HWND, from: [i32; 5]) {
    if !folder_columns() { return; }
    let to = widths_now(list);
    if from == to { return; }
    remember_drag(from, to, fitted::on());
    // Use the new minimums on the next layout pass, not the original content widths.
    measure_columns(list, true);
}

/// Moves the divider to the pointer and paints at once: the list first, which takes the longest, then the header, so that both
/// halves of a divider reach the screen in the same frame.
unsafe fn step(hdr: HWND, d: &Drag, x: i32) {
    let list = GetParent(hdr);
    resize_column(list, d.from, d.k, target(d, x));
    HELD.set(true); // the list has its header paint before its own rows
    RedrawWindow(list, ptr::null(), ptr::null_mut(), RDW_UPDATENOW | RDW_NOCHILDREN);
    HELD.set(false);
    InvalidateRect(hdr, ptr::null(), 0);
    UpdateWindow(hdr);
}

/// `x` of the newest pointer move that waits for the header, else `x`: a step takes longer than a fast mouse needs for the next move.
unsafe fn newest(hdr: HWND, mut x: i32) -> i32 {
    let mut msg: MSG = std::mem::zeroed();
    while PeekMessageW(&mut msg, hdr, WM_MOUSEMOVE, WM_MOUSEMOVE, PM_REMOVE) != 0 {
        if msg.message == WM_QUIT { PostQuitMessage(msg.wParam as i32); break; } // comes through every filter
        if msg.wParam & MK_LBUTTON == 0 { break; } // moved after the button was let go
        x = (msg.lParam & 0xFFFF) as i16 as i32;
    }
    x
}

/// Paints the header offscreen first: it clears itself and then draws its titles, which flickers while a divider moves.
unsafe fn paint(h: HWND) -> bool {
    thread_local!(static PICTURE: BackBuffer = const { BackBuffer::new() });
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(h, &mut ps);
    let dc = PICTURE.with(|p| p.get(wdc, cr.right, cr.bottom));
    if !dc.is_null() {
        DefSubclassProc(h, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
        PICTURE.with(|p| p.show(wdc, &cr));
    }
    EndPaint(h, &ps);
    if dc.is_null() { InvalidateRect(h, ptr::null(), 0); } // no memory: the header paints itself
    !dc.is_null()
}

/// The column dividers are dragged here, not by the header itself: the header's own drag draws a tracking line and
/// sets the widths too, which ghosts on fast moves. The header's own hit test (HDM_HITTEST) says what is a divider,
/// so no press on a divider, however close to it, falls through to the header; a drag moves the divider right of
/// column `k` through `resize_column`; the right edge of the last column does not move, so the columns always fill
/// the list, unless they are kept next to the names (`fitted.rs`).
pub(crate) unsafe extern "system" fn hdr_sub(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match m {
        WM_PAINT if HELD.get() => {
            ValidateRect(h, ptr::null());
            return 0;
        }
        WM_PAINT if paint(h) => return 0,
        WM_ERASEBKGND => return 1,
        WM_RBUTTONUP if custom_rows(GetParent(h)) && folder_columns() && DRAG.get().is_none() => {
            let mut pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            ClientToScreen(h, &mut pt);
            column_menu(h, pt);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let mut ht: HDHITTESTINFO = std::mem::zeroed();
            ht.pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            SendMessageW(h, HDM_HITTEST, 0, &mut ht as *mut _ as isize);
            if ht.flags & (HHT_ONDIVIDER | HHT_ONDIVOPEN) != 0 {
                let list = GetParent(h);
                let from = widths_now(list);
                let Some(k) = divider(from, ht.iItem) else { return 0 };
                if m == WM_LBUTTONDBLCLK && k == 0 && folder_columns() {
                    let mut cr = RECT::default();
                    GetClientRect(list, &mut cr);
                    resize_column(list, from, 0, fitted::name_to_fit(list, cr.right));
                    finish(list, from);
                } else if m == WM_LBUTTONDOWN && (fitted::on() || from[k + 1..].iter().any(|&w| w > 0)) {
                    DRAG.set(Some(Drag { k, grip: ht.pt.x - from[..=k].iter().sum::<i32>(), from }));
                    SetCapture(h);
                }
                return 0; // a divider: the header itself must not start a drag
            }
            if checks::press_all(GetParent(h), h, ht.pt) { return 0; } // the box over the list: no sorting
        }
        WM_MOUSEMOVE => {
            if let Some(d) = DRAG.get() {
                step(h, &d, newest(h, (lp & 0xFFFF) as i16 as i32));
                SetCursor(LoadCursorW(ptr::null_mut(), IDC_SIZEWE));
                return 0;
            }
        }
        WM_LBUTTONUP => {
            if let Some(d) = DRAG.take() {
                ReleaseCapture();
                finish(GetParent(h), d.from);
                return 0;
            }
        }
        WM_CAPTURECHANGED => { DRAG.set(None); }
        WM_SETCURSOR if DRAG.get().is_some() => {
            SetCursor(LoadCursorW(ptr::null_mut(), IDC_SIZEWE));
            return 1;
        }
        _ => {}
    }
    DefSubclassProc(h, m, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_divider_keeps_its_distance_from_the_pointer() {
        let from = [400, 120, 80, 60, 90];
        let d = Drag { k: 1, grip: -3, from };
        assert_eq!(target(&d, 517), 120, "taken 3 px left of the divider: nothing jumps on the press");
        assert_eq!(target(&d, 537), 140);
    }

    #[test]
    fn dragging_there_and_back_restores_the_widths() {
        let (from, min) = ([400, 120, 80, 60, 90], [200, 100, 60, 50, 80]);
        assert_eq!(resized(from, min, 0, 440), Some([440, 100, 60, 60, 90]));
        assert_eq!(resized(from, min, 0, 400), None, "back where it began: the widths of the start");
    }

    #[test]
    fn name_can_borrow_space_even_when_every_metadata_column_fits_its_contents() {
        set_dpi(96);
        let from = [320, 140, 100, 80, 200];
        for fit in [false, true] {
            let next = drag_widths(from, 0, 500, 840, fit, true);
            assert_eq!(next[0], 500);
            assert_eq!(next.iter().sum::<i32>(), 840);
            assert!(next[1..].iter().all(|&w| w >= 48));
            assert_eq!(drag_widths(from, 0, 320, 840, fit, true), from);
        }
        assert_eq!(drag_widths(from, 0, 520, 940, true, true), [520, 48, 92, 80, 200]);
    }

    #[test]
    fn hidden_columns_never_absorb_a_drag_or_steal_the_name_divider() {
        set_dpi(96);
        let from = [350, 0, 0, 100, 0];
        assert_eq!(divider(from, 2), Some(0));
        assert_eq!(divider(from, 4), Some(3));
        assert_eq!(drag_widths(from, 0, 270, 450, false, true), [270, 0, 0, 180, 0]);
        assert_eq!(drag_widths(from, 0, 600, 450, false, true), [402, 0, 0, 48, 0]);
        let only_name = [450, 0, 0, 0, 0];
        assert_eq!(drag_widths(only_name, 0, 250, 450, false, true), only_name);
    }

    #[test]
    fn only_what_moves_is_drawn_again() {
        let cur = [400, 120, 80, 60, 90];
        assert_eq!(changed_from(cur, [380, 140, 80, 60, 90], 60), Some(320), "the names left of their cut stay");
        assert_eq!(changed_from(cur, [440, 100, 60, 60, 90], 60), Some(340));
        assert_eq!(changed_from(cur, [400, 100, 100, 60, 90], 60), Some(400));
        assert_eq!(changed_from(cur, [400, 120, 80, 60, 120], 60), Some(660));
        assert_eq!(changed_from(cur, cur, 60), None);
    }
}
