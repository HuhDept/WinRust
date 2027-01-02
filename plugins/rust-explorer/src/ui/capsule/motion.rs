//! The native Details view only scrolls by whole rows. During a drag keep
//! its origin fixed, draw at the exact pixel offset and commit once on release.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

const LAND_MS: u64 = 92;

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub(super) top: i32,
    pub(super) offset: Option<i64>,
}

#[derive(Clone, Copy)]
pub(super) struct Landing { from: Pose, dest: Pose, began: u64 }

impl Landing {
    fn sample(self, time: u64) -> Option<Pose> {
        let age = time.saturating_sub(self.began);
        if age >= LAND_MS { return None; }
        let amount = ease(age as f32 / LAND_MS as f32) as f64;
        let lerp = |from: i64, to: i64| from + ((to - from) as f64 * amount).round() as i64;
        Some(Pose {
            top: lerp(self.from.top as i64, self.dest.top as i64) as i32,
            offset: self.from.offset.zip(self.dest.offset).map(|(a, b)| lerp(a, b)),
        })
    }
}

thread_local! { static COMMIT: Cell<HWND> = const { Cell::new(ptr::null_mut()) }; }
pub(super) fn committing(list: HWND) -> bool { COMMIT.get() == list }

unsafe fn repaint(h: HWND, list: HWND, rows: bool) {
    if rows {
        let mut r = RECT::default();
        GetClientRect(list, &mut r);
        r.top = state(h).header;
        RedrawWindow(list, &r, ptr::null_mut(), RDW_INVALIDATE | RDW_NOERASE | RDW_NOCHILDREN | RDW_UPDATENOW);
    }
    InvalidateRect(h, ptr::null(), 0);
    UpdateWindow(h);
}

// Never let an immediate wheel/key action scroll a leftover partial row,
// or hit-test the UI while the row underneath is still moving.
pub(super) unsafe fn interrupt(h: HWND, list: HWND) {
    let mut b = state(h);
    if b.landing.take().is_none() { return; }
    let rows = b.pose.take().is_some_and(|p| p.offset.is_some());
    set(h, b);
    repaint(h, list, rows);
}

pub(super) unsafe fn pointer(h: HWND, y: i32, pressed: bool) {
    let mut b = state(h);
    let Some(t) = b.thumb() else { return };
    let offset = if pressed {
        let current = b.pose.map_or(t.top, |p| p.top);
        b.landing = None;
        if (current..current + t.length).contains(&y) { y - current } else { t.length / 2 }
    } else if let Some((n, _)) = b.drag { n } else { return };
    let top = t.drag_top(y, offset);
    if b.drag == Some((offset, top)) { return; }
    b.drag = Some((offset, top));
    set(h, b);
    // Keep only the newest pointer sample, even with a high-polling-rate mouse.
    winrust_common::frames::next(h, FADE);
}

pub(super) unsafe fn frame(h: HWND, list: HWND) {
    KillTimer(h, FADE);
    let mut b = state(h);
    let time = now();
    let mut rows = false;
    if let Some(landing) = b.landing {
        rows = landing.from.offset.is_some();
        b.pose = landing.sample(time);
        if b.pose.is_none() { b.landing = None; }
        set(h, b);
    } else if let (Some((_, top)), Some(t)) = (b.drag, b.thumb())
        && b.pose.is_none_or(|pose| pose.top != top)
    {
        let pitch = unit(list);
        let offset = custom_rows(list).then(|| b.range.preview(t, top, pitch));
        b.pose = Some(Pose { top, offset });
        set(h, b);
        rows = true;
        if offset.is_none() {
            let dy = b.range.delta(t, top, pitch);
            scroll(list, b.horizontal, dy);
        }
    }
    repaint(h, list, rows);
    if b.landing.is_some() || time.saturating_sub(b.changed) < 116 {
        winrust_common::frames::next(h, FADE);
    }
}

unsafe fn scroll(list: HWND, horizontal: bool, delta: i32) {
    if delta == 0 { return; }
    let (x, y) = if horizontal { (delta, 0) } else { (0, delta) };
    SendMessageW(list, LVM_SCROLL, x as usize, y as isize);
}

// ListView handles WM_SETREDRAW itself and can still copy old pixels during
// LVM_SCROLL. Use the default window procedure to suppress that copy without
// touching header layout. Restore only our own visibility change. The caller
// paints the entire viewport once the new native position is in place.
unsafe fn commit(list: HWND, dy: i32) { commit_axis(list,false,dy); }

pub(super) unsafe fn commit_axis(list:HWND, horizontal:bool, dy:i32) {
    if dy == 0 { return; }
    let previous = COMMIT.replace(list);
    let visible = GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE != 0;
    if visible { DefWindowProcW(list, WM_SETREDRAW, 0, 0); }
    scroll(list, horizontal, dy);
    if visible { DefWindowProcW(list, WM_SETREDRAW, 1, 0); }
    COMMIT.set(previous);
}

pub(super) unsafe fn finish(h: HWND, list: HWND) {
    let mut b = state(h);
    let (Some((_, top)), Some(t)) = (b.drag.take(), b.thumb()) else { return };
    let pitch = unit(list);
    let detail = custom_rows(list);
    let offset = detail.then(|| b.range.preview(t, top, pitch));
    let dy = b.range.delta(t, top, pitch);
    let top = top.clamp(t.start, t.start + t.travel); // landing starts at the painted position
    b.pose = None;
    b.landing = None;
    set(h, b);
    if detail { commit(list, dy); }
    else { scroll(list, b.horizontal, dy); }
    sync(list, h, false);
    b = state(h);
    let Some(dest) = b.thumb() else { return };
    let target = detail.then(|| b.range.pixels(pitch));
    // Resolve the fractional row even when Windows disables decorative
    // transitions: otherwise letting go jumps by up to half a row.
    if top != dest.top || offset != target {
        let from = Pose { top, offset };
        let dest = Pose { top: dest.top, offset: target };
        b.pose = Some(from);
        b.landing = Some(Landing { from, dest, began: now() });
        set(h, b);
        winrust_common::frames::next(h, FADE);
    }
    repaint(h, list, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_continues_from_the_last_drag_frame() {
        let a = Landing {
            from: Pose { top: 21, offset: Some(27) },
            dest: Pose { top: 6, offset: Some(0) },
            began: 100,
        };
        let mut previous = a.from;
        for ms in (0..LAND_MS).step_by(7) {
            let p = a.sample(100 + ms).unwrap();
            assert!((0..=2).contains(&(previous.top - p.top)));
            assert!((0..=4).contains(&(previous.offset.unwrap() - p.offset.unwrap())));
            previous = p;
        }
        assert_eq!(previous.top, 6);
        assert!(a.sample(100 + LAND_MS).is_none());
    }
}
