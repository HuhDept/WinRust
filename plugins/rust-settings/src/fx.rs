//! rust-settings: the animations. Values move towards their targets once per painted frame; `paint` asks for the next one
//! while something still moves.

use super::*;
use std::{collections::HashMap, time::Instant};

/// Shared conditional-row reveal duration, in seconds.
pub(super) const REVEAL_SECS: f32 = 0.18;

#[derive(Default)]
pub(super) struct Fx {
    frame: Option<Instant>,
    /// When the view on screen appeared (None until its first paint, so a slow start does not eat the animation).
    shown: Option<Instant>,
    ready: bool, // a pre-rendered window should already show its entire page
    row: (Option<usize>, f32),
    back: f32,
    pub back_hover: bool,
    switches: HashMap<usize, f32>,
    reveals: HashMap<u32, winrust_common::motion::Reveal>,
    scroll: f32,
    jump: bool, // the next frame shows the scroll position at once, see `jump`
    wheel: f32, // the part of a wheel step smaller than a pixel
    rest: f32,  // the same for the open list and the sidebar
    previews: [f32; 14], // smooth preview floats (56 bytes, zero idle CPU when settled)
    preview_init: u16,
    reorder: HashMap<usize, (f32, f32)>, // context menu entry index -> (row offset, accent flash)
    moving: bool,
    dt: f32,
    still: bool, // Windows' "animation effects" are off
}

thread_local! { pub(super) static FX: RefCell<Fx> = RefCell::new(Fx::default()) }

pub(super) fn reveal_progress(key: u32, shown: bool) -> f32 {
    FX.with_borrow(|f| f.reveal_progress(key, shown))
}

pub(super) fn ease_out(t: f32) -> f32 {
    winrust_common::motion::ease_out(t)
}

/// `v` closer to `target`, by the same amount per second at any frame rate; snaps when close.
pub(super) fn approach(v: f32, target: f32, dt: f32, speed: f32) -> f32 {
    let step = (target - v) * (1.0 - (-speed * dt).exp());
    let n = v + step;
    // At large scroll offsets a subpixel step can round back to v and keep the timer running.
    if (target - n).abs() < 0.004 || (step != 0.0 && n == v) { target } else { n }
}

impl Fx {
    pub(super) fn begin(&mut self, refresh_hz: u32) {
        let now = Instant::now();
        self.dt = frame::step_dt(self.frame.map(|f| (now - f).as_secs_f32()), refresh_hz);
        self.frame = Some(now);
        self.moving = false;
        self.still = !winrust_common::motion::enabled();
        self.shown.get_or_insert(now);
        let (dt, still) = (self.dt, self.still);
        let mut moving = self.moving;
        for r in self.reveals.values_mut() {
            r.step(dt, REVEAL_SECS, !still);
            moving |= !r.settled();
        }
        self.moving = moving;
    }
    /// Nothing moves any more: the next animation starts with one ordinary step.
    pub(super) fn idle(&mut self) {
        self.frame = None;
    }
    pub(super) fn moving(&self) -> bool {
        self.moving
    }
    fn step(&mut self, v: f32, target: f32, speed: f32) -> f32 {
        let n = if self.still { target } else { approach(v, target, self.dt, speed) };
        self.moving |= n != target;
        n
    }
    /// A new view appears.
    pub(super) fn enter(&mut self) {
        self.shown = None;
        self.ready = false;
        self.row = (None, 0.0);
        self.switches.clear();
        self.reveals.clear();
        self.reorder.clear();
        (self.scroll, self.back_hover, self.preview_init) = (0.0, false, 0);
    }
    /// Smoothly animates a preview float (`0..14`); initializes to `target` on first frame and stops requesting frames once settled.
    pub(super) fn preview(&mut self, slot: usize, target: f32, speed: f32) -> f32 {
        if slot >= self.previews.len() { return target; }
        let bit = 1u16 << slot;
        let cur = if self.preview_init & bit == 0 { self.preview_init |= bit; target } else { self.previews[slot] };
        let next = self.step(cur, target, speed);
        self.previews[slot] = next;
        next
    }
    pub(super) fn ready(&mut self) { self.ready = true; }
    /// How far the view has come in, 0..1 (linear).
    pub(super) fn appear(&mut self) -> f32 {
        if self.still || self.ready {
            return 1.0;
        }
        let t = self.shown.map_or(0.0, |s| s.elapsed().as_secs_f32() / 0.22);
        self.moving |= t < 1.0;
        t.clamp(0.0, 1.0)
    }
    pub(super) fn row_hover(&mut self, i: Option<usize>) -> f32 {
        if self.row.0 != i {
            self.row = (i, 0.0);
        }
        self.row.1 = self.step(self.row.1, i.is_some() as u8 as f32, 18.0);
        self.row.1
    }
    pub(super) fn back(&mut self) -> f32 {
        self.back = self.step(self.back, self.back_hover as u8 as f32, 16.0);
        self.back
    }
    /// Where the knob of switch `i` is, 0 (off) .. 1 (on).
    pub(super) fn knob(&mut self, i: usize, on: bool) -> f32 {
        let target = on as u8 as f32;
        let v = *self.switches.get(&i).unwrap_or(&target);
        let v = self.step(v, target, 18.0);
        self.switches.insert(i, v);
        v
    }
    pub(super) fn scroll(&mut self, target: i32) -> i32 {
        if std::mem::take(&mut self.jump) {
            self.scroll = target as f32;
        }
        // Once both positions round to the same physical pixel the remaining
        // exponential tail cannot change the image. Preserve other active effects.
        let next = if self.still { target as f32 } else { approach(self.scroll, target as f32, self.dt, 14.0) };
        self.scroll = if next.round() as i32 == target { target as f32 } else { next };
        self.moving |= self.scroll != target as f32;
        self.scroll.round() as i32
    }
    /// The rows follow a dragged scrollbar thumb at once instead of gliding after it.
    pub(super) fn jump(&mut self) {
        self.jump = true;
    }
    /// Records a swap between `old_idx` and `new_idx` moving by `delta_rows` (-1 for up, +1 for down).
    pub(super) fn reorder_swap(&mut self, old_idx: usize, new_idx: usize, delta_rows: f32) {
        if !winrust_common::motion::enabled() {
            self.reorder.clear();
            return;
        }
        let prev_moved = self.reorder.remove(&old_idx).map_or(0.0, |v| v.0);
        let (prev_other, other_flash) = self.reorder.remove(&new_idx).unwrap_or((0.0, 0.0));
        self.reorder.insert(new_idx, (prev_moved - delta_rows, 1.0));
        self.reorder.insert(old_idx, (prev_other + delta_rows, other_flash));
    }
    /// Advances and returns `(offset_in_rows, flash_0_to_1)` for a reordered entry, pruning settled entries.
    pub(super) fn reorder_step(&mut self, entry_idx: usize) -> (f32, f32) {
        let Some(&(off, flash)) = self.reorder.get(&entry_idx) else { return (0.0, 0.0) };
        let next_off = self.step(off, 0.0, 16.0);
        let next_flash = self.step(flash, 0.0, 5.5);
        if next_off == 0.0 && next_flash == 0.0 {
            self.reorder.remove(&entry_idx);
        } else {
            self.reorder.insert(entry_idx, (next_off, next_flash));
        }
        (next_off, next_flash)
    }
    pub(super) fn reorder_clear(&mut self) {
        self.reorder.clear();
    }
    /// Updates the targets of conditional rows wrapped in `Row::Reveal`; rows absent from the new page are dropped.
    pub(super) fn sync_reveals(&mut self, rows: &[Row]) {
        let mut keys = Vec::new();
        for row in rows {
            let Row::Reveal(key, shown, _) = row else { continue };
            keys.push(*key);
            let r = self.reveals.entry(*key).or_insert_with(|| winrust_common::motion::Reveal::new(*shown));
            r.set(*shown);
            if self.still {
                r.snap(*shown);
            } else if !r.settled() {
                self.moving = true;
            }
        }
        self.reveals.retain(|k, _| keys.contains(k));
    }

    /// How far conditional row `key` is expanded (0..1); the last known value while it animates.
    pub(super) fn reveal_progress(&self, key: u32, shown: bool) -> f32 {
        self.reveals.get(&key).map_or(shown as u8 as f32, |r| r.progress())
    }

    /// How far (logical px) a wheel step of `delta` scrolls; touchpads send many tiny ones, so fractions add up.
    pub(super) fn wheel(&mut self, delta: i16) -> i32 {
        self.wheel -= delta as f32 * 100.0 / 120.0;
        let by = self.wheel.trunc();
        self.wheel -= by;
        by as i32
    }
    /// The same for what moves by `per` a notch: the rows of the open list, the sidebar.
    pub(super) fn wheel_by(&mut self, delta: i16, per: i32) -> i32 {
        self.rest -= delta as f32 * per as f32 / 120.0;
        let by = self.rest.trunc();
        self.rest -= by;
        by as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_reach_their_target() {
        let mut v = 0.0;
        for _ in 0..200 {
            v = approach(v, 1.0, 0.008, 16.0);
        }
        assert_eq!(v, 1.0);
        assert!(ease_out(0.0) == 0.0 && ease_out(2.0) == 1.0);
    }

    #[test]
    fn first_frame_after_a_pause_uses_one_nominal_step() {
        let last = Instant::now() - std::time::Duration::from_millis(150);
        let mut fx = Fx { frame: Some(last), ..Fx::default() };
        fx.begin(60);
        assert_eq!(fx.dt, 1.0 / 60.0);
    }

    #[test]
    fn idle_forgets_the_last_frame_even_between_close_paints() {
        let mut fx = Fx::default();
        fx.begin(60);
        fx.idle();
        assert!(fx.frame.is_none());
        fx.begin(144);
        assert_eq!(fx.dt, 1.0 / 144.0);
    }

    #[test]
    fn reveal_target_changes_start_from_the_current_progress_and_prune_missing_rows() {
        let info = || Box::new(Row::Info("x".into(), "y".into()));
        let mut fx = Fx::default();
        fx.sync_reveals(&[Row::Reveal(77, false, info())]);
        assert_eq!(fx.reveal_progress(77, false), 0.0);
        fx.sync_reveals(&[Row::Reveal(77, true, info())]);
        assert_eq!(fx.reveal_progress(77, true), 0.0, "opening starts where the row was");
        fx.reveals.get_mut(&77).unwrap().snap(false);
        fx.sync_reveals(&[Row::Info("gone".into(), String::new())]);
        assert!(fx.reveals.is_empty());
    }

    #[test]
    fn a_touchpad_moves_the_open_list_by_whole_notches() {
        let mut fx = Fx::default();
        assert_eq!((0..8).map(|_| fx.wheel_by(-15, 1)).sum::<i32>(), 1);
        assert_eq!(fx.wheel_by(120, 1), -1);
        assert_eq!(fx.wheel_by(-120, 40), 40);
    }

    #[test]
    fn painting_never_waits_for_the_compositor() {
        assert!(!include_str!("draw/paint.rs").contains("DwmFlush"));
        assert!(!include_str!("draw/mod.rs").contains("DwmFlush"));
    }

    #[test]
    fn scroll_stops_at_first_matching_pixel_at_any_refresh_rate() {
        for hz in [60, 120, 144, 165, 240, 360] {
            let mut fx = Fx { dt: 1.0 / hz as f32, ..Fx::default() };
            for target in [150, 0, 1, 0] {
                for _ in 0..hz {
                    fx.moving = false;
                    if fx.scroll(target) == target { break; }
                    assert!(fx.moving());
                }
                assert_eq!(fx.scroll, target as f32);
                assert!(!fx.moving());
                fx.moving = true;
                fx.scroll(target);
                assert!(fx.moving());
            }
        }
    }

    #[test]
    fn a_long_scroll_stops_requesting_frames() {
        let mut fx = Fx { dt: 0.016, ..Fx::default() };
        for _ in 0..200 {
            fx.moving = false;
            fx.scroll(80_000);
            if !fx.moving() {
                break;
            }
        }
        assert_eq!(fx.scroll, 80_000.0);
        assert!(!fx.moving());
    }

    #[test]
    fn reorder_swap_glides_and_settles_cleanly() {
        let mut fx = Fx { dt: 0.016, ..Fx::default() };
        fx.reorder.insert(4, (1.0, 1.0));
        fx.reorder.insert(5, (-1.0, 0.0));
        let (off, flash) = fx.reorder_step(4);
        assert!(off > 0.0 && off < 1.0 && flash > 0.0 && flash < 1.0 && fx.moving());
        for _ in 0..200 {
            fx.moving = false;
            fx.reorder_step(4);
            fx.reorder_step(5);
            if !fx.moving() {
                break;
            }
        }
        assert!(!fx.moving() && fx.reorder.is_empty());
    }

    #[test]
    fn the_wheel_glides_and_a_dragged_thumb_jumps() {
        let mut fx = Fx { dt: 0.008, ..Fx::default() };
        let first = fx.scroll(500);
        assert!(first > 0 && first < 500 && fx.moving());
        fx.moving = false;
        fx.jump();
        assert_eq!(fx.scroll(80_000), 80_000);
        assert!(!fx.moving());
        let next = fx.scroll(0); // the jump was for one frame: the next change glides again
        assert!(next > 0 && next < 80_000);
    }
}
