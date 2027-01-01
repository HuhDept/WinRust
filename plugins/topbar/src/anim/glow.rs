//! Hover/press fade easing, glow fill, and monotonic millisecond clock helpers.

use crate::*;

thread_local! {
    pub(crate) static PRESS: Cell<(i32, u64)> = const { Cell::new((i32::MIN, 0)) }; // last clicked element and when
}

pub(crate) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        (x + (y - x) * t) as u32
    };
    ch(0) | ch(8) << 8 | ch(16) << 16
}

pub(crate) fn ease(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }

static CLOCK_EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
pub(super) const CLOCK_BASE_MS: u64 = 1_000_000;

/// Monotonic millisecond clock with 1 ms resolution (backed by QueryPerformanceCounter via Instant).
/// Starts above zero so zero-initialized timestamp sentinels never look recent at startup.
pub(crate) unsafe fn now_ms() -> u64 {
    CLOCK_BASE_MS + CLOCK_EPOCH.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Rounded highlight that fades in and out; `from` is the colour it sits on. A click also flashes it in the accent colour.
pub(crate) unsafe fn glow(dc: HDC, key: i32, on: bool, r: RECT, from: u32, to: u32, rad: i32) {
    // The notification area is a single selection. Never retain a trail across cells.
    let tray = (TAPP..TAPP + 100).contains(&key);
    let to = if tray || matches!(key, LANG | CLOCK | BELL) { crate::tray::hover::color() } else { to };
    // a menu lights the row under the pointer at once, as Windows' menus do: a fade left a trail that looked like lag
    let menu = key >= 1_000_000 && fly::is_open(fly::Kind::Menu);
    let t = if tray || menu { on as u8 as f32 } else { hv(key, on) };
    let p = if tray && !on { 0.0 } else { press_t(key) };
    if t > 0.01 || p > 0.0 {
        fill(dc, r, mix(mix(from, to, t), pal().accent, 0.5 * p), rad);
    }
}

/// Marks `key` as just clicked / dropped on: its highlight flashes and its icon squeezes for a moment.
pub(crate) unsafe fn press(key: i32) {
    PRESS.set((key, now_ms()));
}

/// 1.0 right after the click, easing to 0 over 320 ms (keeps the painter running meanwhile). No flash with Windows'
/// animation effects off.
pub(crate) unsafe fn press_t(key: i32) -> f32 {
    if !winrust_common::motion::enabled() {
        return 0.0;
    }
    let (k, t0) = PRESS.get();
    let t = now_ms().saturating_sub(t0) as f32 / 320.0;
    if k != key || t >= 1.0 {
        return 0.0;
    }
    BUSY.set(true);
    (1.0 - t) * (1.0 - t)
}
