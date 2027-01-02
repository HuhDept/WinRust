//! Map native row or pixel positions to the same padded capsule in each tool.
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Range { min: i32, pos: i32, end: i32, page: u32 }

impl Range {
    /// # Safety
    /// The caller owns a valid window on the current thread.
    pub unsafe fn get(list: HWND) -> Option<Self> { unsafe { Self::from_bar(list, SB_VERT) } }

    /// # Safety
    /// The caller owns the control. Use SB_VERT or SB_HORZ for its built-in bars.
    pub unsafe fn from_bar(list: HWND, axis: SCROLLBAR_CONSTANTS) -> Option<Self> {
        let mut si = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_RANGE | SIF_POS | SIF_PAGE, ..Default::default() };
        if unsafe { GetScrollInfo(list, axis, &mut si) } == 0 { return None; }
        Self::new(si.nMin, si.nMax, si.nPos, si.nPage)
    }

    pub fn new(min: i32, max: i32, pos: i32, page: u32) -> Option<Self> {
        let end = max.saturating_sub_unsigned(page.saturating_sub(1));
        (end > min).then(|| Self { min, pos: pos.clamp(min, end), end, page: page.max(1) })
    }

    pub fn geometry(self, start: i32, height: i32, min_len: i32) -> Option<Thumb> {
        if height < 2 { return None; }
        let count = self.end as i64 - self.min as i64;
        let length = scaled(height as i64, self.page as i64, count + self.page as i64)
            .clamp(min_len.min(height - 1).max(1), height - 1);
        let travel = height - length;
        let top = start + scaled(self.pos as i64 - self.min as i64, travel as i64, count);
        Some(Thumb { start, length, travel, top })
    }

    pub fn position(self) -> i32 { self.pos }
    pub fn last(self) -> i32 { self.end }

    pub fn pixels(self, pitch: i32) -> i64 { (self.pos as i64 - self.min as i64) * pitch as i64 }

    // Scale before rounding, retaining the fractional row. Use a wide
    // intermediate even for folders beyond the 16-bit scroll message range.
    pub fn preview(self, thumb: Thumb, top: i32, pitch: i32) -> i64 {
        if top == thumb.top { return self.pixels(pitch); }
        let progress = (top - thumb.start).clamp(0, thumb.travel) as i128;
        let extent = (self.end as i128 - self.min as i128) * pitch as i128;
        ((extent * progress + thumb.travel as i128 / 2) / thumb.travel as i128) as i64
    }

    pub fn delta(self, thumb: Thumb, top: i32, unit: i32) -> i32 {
        if top == thumb.top { return 0; }
        let progress = (top - thumb.start).clamp(0, thumb.travel);
        let range = self.end as i64 - self.min as i64;
        let target = self.min as i64 + (range * progress as i64 + thumb.travel as i64 / 2) / thumb.travel as i64;
        ((target - self.pos as i64) * unit as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32
    }
}

fn scaled(n: i64, size: i64, total: i64) -> i32 { ((n * size + total / 2) / total) as i32 }

#[derive(Clone, Copy)]
pub struct Thumb {
    pub start: i32,
    pub length: i32,
    pub travel: i32,
    pub top: i32,
}

impl Thumb {
    // Several rows can share the last (or first) pixel. Preserve one pixel
    // of overshoot to distinguish an outward drag from a stationary click.
    pub fn drag_top(self, y: i32, grab: i32) -> i32 {
        (y - grab).clamp(self.start - 1, self.start + self.travel + 1)
    }
}

/// Only the thumb carries colour. The rail is the same flat fill as its control.
pub fn ink(p: super::Pal, level: f32) -> u32 {
    super::super::mix(p.accent, p.text, 0.36 + level * 0.64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_preserves_fractional_rows() {
        let r = Range::new(0, 20, 0, 11).unwrap();
        let t = r.geometry(40, 717, 39).unwrap();
        assert_eq!(r.delta(t, 55, 61), 0);
        assert_eq!(r.preview(t, 55, 61), 27);
        let mut last = 0;
        for y in t.start..=t.start + t.travel {
            let px = r.preview(t, y, 61);
            assert!((0..=2).contains(&(px - last)));
            last = px;
        }
        assert_eq!(last, 610);
        let r = Range::new(0, 180_000, 76_134, 11).unwrap();
        let t = r.geometry(40, 717, 39).unwrap();
        assert_eq!(r.preview(t, t.top, 61), r.pixels(61));
    }
    #[test]
    fn drag_past_a_shared_end_pixel_reaches_the_last_row_but_click_stays_put() {
        for (pos, step) in [(1, -1), (2488, 1)] {
            let r = Range::new(0, 2499, pos, 11).unwrap();
            let t = r.geometry(44, 717, 39).unwrap();
            assert_eq!(t.top, if step < 0 { t.start } else { t.start + t.travel });
            let grab = t.length / 2;
            let y = t.top + grab;
            for pitch in [1, 61] {
                for motion in [0, 1, 1000] {
                    let top = t.drag_top(y + step * motion, grab);
                    let dy = if motion == 0 { 0 } else { step * pitch };
                    assert_eq!(r.delta(t, top, pitch), dy);
                    assert_eq!(r.preview(t, top, pitch), r.pixels(pitch) + i64::from(dy));
                }
            }
        }
    }
    #[test]
    fn short_lists_and_tiny_windows() {
        assert!(Range::new(0, 9, 0, 10).is_none());
        assert!(Range::new(0, 0, 0, 0).is_none());
        let r = Range::new(0, 20, 0, 18).unwrap();
        assert!(r.geometry(34, 1, 36).is_none());
        let t = r.geometry(34, 16, 36).unwrap();
        assert_eq!((t.top, t.length, t.travel), (34, 15, 1));
    }
    #[test]
    fn grab_reaches_both_ends_even_above_65535_rows() {
        for (total, page, floor) in [(21, 17, 0), (180_000, 32, 0), (3_042, 200, 21)] {
            let last = total - page;
            let a = Range::new(floor, total - 1, floor, page as u32).unwrap();
            let b = Range::new(floor, total - 1, last, page as u32).unwrap();
            let t = a.geometry(40, 912, 36).unwrap();
            let end = b.geometry(40, 912, 36).unwrap();
            assert_eq!(t.top, 40);
            assert_eq!(end.top + end.length, 952);
            assert_eq!(a.delta(t, 2048, 61), (last - floor) * 61);
            assert_eq!(b.delta(end, -450, 61), (floor - last) * 61);
        }
    }
}
