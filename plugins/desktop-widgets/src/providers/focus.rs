//! Focus / Pomodoro timer state. The host arms its one-second timer only while running, so a paused timer costs nothing.

use std::sync::Mutex;
use std::time::Instant;
use winrust_common::widgets::{FocusMode, FOCUS_MODES, Kind};
use super::{lock, notify};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap {
    pub mode: FocusMode,
    pub running: bool,
    /// Remaining seconds for a countdown, or elapsed seconds for the stopwatch.
    pub secs: u32,
    /// 0..1 progress for countdowns.
    pub frac: f32,
}

struct Inner {
    mode: FocusMode,
    running: bool,
    base: u32,
    started: Option<Instant>,
}

static STATE: Mutex<Inner> = Mutex::new(Inner { mode: FocusMode::Work, running: false, base: 0, started: None });

fn elapsed(i: &Inner) -> u32 {
    i.base.saturating_add(i.started.map_or(0, |t| t.elapsed().as_secs().min(u32::MAX as u64) as u32))
}

pub fn snapshot() -> Snap {
    let i = lock(&STATE);
    let e = elapsed(&i);
    match i.mode {
        FocusMode::Stopwatch => Snap { mode: i.mode, running: i.running, secs: e, frac: 0.0 },
        _ => {
            let total = i.mode.secs().max(1);
            let left = total.saturating_sub(e);
            Snap { mode: i.mode, running: i.running, secs: left, frac: (e.min(total) as f32) / total as f32 }
        }
    }
}

pub fn running() -> bool {
    lock(&STATE).running
}

/// Applies the mode saved by the settings page; a change stops the timer and starts that mode fresh.
pub fn configure(mode: FocusMode) {
    let mut i = lock(&STATE);
    if i.mode != mode {
        *i = Inner { mode, running: false, base: 0, started: None };
        drop(i);
        notify(Kind::Focus);
    }
}

/// Start or pause. A finished countdown starts again from the top.
pub fn toggle() {
    let mut i = lock(&STATE);
    if i.running {
        i.base = elapsed(&i);
        i.started = None;
        i.running = false;
    } else {
        if i.mode != FocusMode::Stopwatch && i.base >= i.mode.secs() {
            i.base = 0;
        }
        i.started = Some(Instant::now());
        i.running = true;
    }
    drop(i);
    notify(Kind::Focus);
}

pub fn reset() {
    let mut i = lock(&STATE);
    i.base = 0;
    i.started = None;
    i.running = false;
    drop(i);
    notify(Kind::Focus);
}

/// Switches to the next mode (saved to widgets.txt so the settings page shows it) and stops the timer.
pub fn cycle_mode() {
    let next = {
        let mut i = lock(&STATE);
        let pos = FOCUS_MODES.iter().position(|&m| m == i.mode).unwrap_or(0);
        let next = FOCUS_MODES[(pos + 1) % FOCUS_MODES.len()];
        *i = Inner { mode: next, running: false, base: 0, started: None };
        next
    };
    let mut c = crate::app::cfg();
    c.focus_mode = next;
    let _ = c.save();
    notify(Kind::Focus);
}

/// Called by the host once a second while running; stops at zero. Returns whether the timer still runs.
pub fn advance() -> bool {
    let mut i = lock(&STATE);
    if !i.running {
        return false;
    }
    if i.mode != FocusMode::Stopwatch && elapsed(&i) >= i.mode.secs() {
        i.running = false;
        i.base = 0;
        i.started = None;
        drop(i);
        notify(Kind::Focus);
        return false;
    }
    true
}

/// `mm:ss`, or `h:mm:ss` past an hour.
pub fn fmt(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_times_and_counts_modes() {
        assert_eq!(fmt(0), "00:00");
        assert_eq!(fmt(65), "01:05");
        assert_eq!(fmt(3661), "1:01:01");
        assert_eq!(FOCUS_MODES[(1 + 1) % FOCUS_MODES.len()], FocusMode::LongBreak);
    }
}
