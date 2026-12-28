//! The tiler's own thread: glides the windows to their tiles, one step per screen refresh, and keeps the ring around the
//! one in front. It sleeps in GetMessageW while nothing moves. The bar only writes what it wants into `WORK`.
use super::*;
use super::layout::Rect;
use super::ring::Ring;
use std::sync::{Mutex, atomic::{AtomicU64, Ordering}};
use std::time::{Duration, Instant};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;

const GLIDE: Duration = Duration::from_millis(320);

/// Monotonic generation bumped by `cancel()` so an in-flight worker batch never overwrites a restored window.
static CANCEL_GEN: AtomicU64 = AtomicU64::new(0);

struct Move {
    w: isize,
    from: Rect,
    to: Rect,
    start: Instant,
}

struct Work {
    moves: Vec<Move>,
    /// Instantaneous relayouts applied on the tiler worker thread via DeferWindowPos (never on the bar UI thread).
    batch: Vec<(isize, Rect)>,
    /// The window to ring and the accent colour.
    ring: Option<(isize, u32)>,
    thread: u32,
    started: bool,
}

static WORK: Mutex<Work> = Mutex::new(Work { moves: Vec::new(), batch: Vec::new(), ring: None, thread: 0, started: false });

/// Hyprland's usual curve, bezier(0.05, 0.9, 0.1, 1.05): a fast start, a little past the mark, then back.
pub(super) fn ease(t: f32) -> f32 {
    let at = |a: f32, b: f32, u: f32| 3.0 * (1.0 - u) * (1.0 - u) * u * a + 3.0 * (1.0 - u) * u * u * b + u * u * u;
    if t >= 1.0 {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..20 {
        let u = (lo + hi) / 2.0;
        if at(0.05, 0.1, u) < t { lo = u } else { hi = u }
    }
    at(0.9, 1.05, lo)
}

fn between(from: Rect, to: Rect, k: f32) -> Rect {
    std::array::from_fn(|i| from[i] + ((to[i] - from[i]) as f32 * k).round() as i32)
}

fn wake(work: &mut Work) {
    if !work.started {
        work.started = std::thread::Builder::new().name("tiler".into()).spawn(|| unsafe { run() }).is_ok();
    } else if work.thread != 0 {
        unsafe { PostThreadMessageW(work.thread, WM_APP, 0, 0) };
    }
}

pub(super) unsafe fn place(w: HWND, [l, t, r, b]: Rect) {
    SetWindowPos(w, null_mut(), l, t, r - l, b - t, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
}

/// Splits a batch into windows safe for synchronous `DeferWindowPos` and windows that must use async `SetWindowPos`
/// (e.g. hung or UIPI-protected windows so a batch never stalls or fails because of them).
fn partition_batch<T: Copy>(items: &[(T, Rect)], can_defer: impl Fn(T) -> bool) -> (Vec<(T, Rect)>, Vec<(T, Rect)>) {
    let (mut deferrable, mut async_only) = (Vec::with_capacity(items.len()), Vec::new());
    for &(w, r) in items {
        if can_defer(w) { deferrable.push((w, r)); } else { async_only.push((w, r)); }
    }
    (deferrable, async_only)
}

/// Pure `BeginDeferWindowPos` / `DeferWindowPos` / `EndDeferWindowPos` state machine with cancellation check.
/// Win32 invalidates the HDWP on any `DeferWindowPos` failure, so `end` is never called after a mid-batch error;
/// every failure falls back to idempotent per-window `fallback` across all items unless `cancelled()` is true.
fn defer_batch<T: Copy, H: Copy>(
    items: &[(T, Rect)],
    mut cancelled: impl FnMut() -> bool,
    mut begin: impl FnMut(usize) -> Option<H>,
    mut defer: impl FnMut(H, T, Rect) -> Option<H>,
    mut end: impl FnMut(H) -> bool,
    mut fallback: impl FnMut(T, Rect),
) {
    if items.is_empty() || cancelled() {
        return;
    }
    if items.len() == 1 {
        fallback(items[0].0, items[0].1);
        return;
    }
    let Some(mut hdwp) = begin(items.len()) else {
        for &(w, r) in items {
            if cancelled() { return; }
            fallback(w, r);
        }
        return;
    };
    for &(w, r) in items {
        if cancelled() { return; }
        let Some(next) = defer(hdwp, w, r) else {
            for &(fw, fr) in items {
                if cancelled() { return; }
                fallback(fw, fr);
            }
            return;
        };
        hdwp = next;
    }
    if cancelled() { return; }
    if !end(hdwp) {
        for &(fw, fr) in items {
            if cancelled() { return; }
            fallback(fw, fr);
        }
    }
}

/// Places a batch of windows instantaneously: hung/UIPI windows use async `SetWindowPos`, while 2+ safe windows are
/// dispatched to the tiler worker thread so `EndDeferWindowPos` never blocks the bar UI thread.
pub(super) unsafe fn place_batch(items: &[(HWND, Rect)]) {
    if items.is_empty() {
        return;
    }
    let (deferrable, async_only) = partition_batch(items, |w| {
        IsWindow(w) != 0 && IsHungAppWindow(w) == 0 && !crate::run::uipi_blocked(pid_of(w))
    });
    {
        let mut work = WORK.lock().unwrap();
        for &(w, _) in items {
            work.moves.retain(|m| m.w != w as isize);
            work.batch.retain(|b| b.0 != w as isize);
        }
        if deferrable.len() >= 2 {
            work.batch.extend(deferrable.iter().map(|&(w, r)| (w as isize, r)));
            wake(&mut work);
        }
    }
    for (w, to) in async_only {
        place(w, to);
    }
    if deferrable.len() == 1 {
        place(deferrable[0].0, deferrable[0].1);
    }
}

/// Worker-thread execution of an instantaneous relayout batch using `BeginDeferWindowPos`..`EndDeferWindowPos`.
/// Checks `CANCEL_GEN == batch_gen` before committing or falling back so `cancel()` / `give_back` always wins.
unsafe fn apply_deferred(items: &[(isize, Rect)], batch_gen: u64) {
    let is_cancelled = || CANCEL_GEN.load(Ordering::Acquire) != batch_gen;
    if is_cancelled() {
        return;
    }
    let live: Vec<(HWND, Rect)> = items.iter().map(|&(w, r)| (w as HWND, r)).filter(|&(w, _)| IsWindow(w) != 0).collect();
    let (safe, hung) = partition_batch(&live, |w| IsHungAppWindow(w) == 0);
    for (w, r) in hung {
        if is_cancelled() { return; }
        place(w, r);
    }
    // `DeferWindowPos` does not support `SWP_ASYNCWINDOWPOS`; running on the tiler worker keeps the bar UI responsive.
    defer_batch(
        &safe,
        is_cancelled,
        |n| {
            let h = BeginDeferWindowPos(n as i32);
            (!h.is_null()).then_some(h)
        },
        |h, w, [l, t, r, b]| {
            let next = DeferWindowPos(h, w, null_mut(), l, t, r - l, b - t, SWP_NOZORDER | SWP_NOACTIVATE);
            (!next.is_null()).then_some(next)
        },
        |h| EndDeferWindowPos(h) != 0,
        |w, r| place(w, r),
    );
}

/// Sends `w` (its outer rectangle) to `to`; at once when Windows' animation effects are off.
pub(crate) unsafe fn glide(w: HWND, to: Rect) {
    let mut r: RECT = zeroed();
    if GetWindowRect(w, &mut r) == 0 {
        return;
    }
    let mut work = WORK.lock().unwrap();
    work.moves.retain(|m| m.w != w as isize);
    work.batch.retain(|b| b.0 != w as isize);
    let mut from = [r.left, r.top, r.right, r.bottom];
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    // resizing another program on every frame makes it lay itself out sixty times a second: it gets the new size with the
    // first frame and only slides after that. The bar's own preview is cheap and keeps growing.
    if pid != windows_sys::Win32::System::Threading::GetCurrentProcessId() {
        from = [r.left, r.top, r.left + to[2] - to[0], r.top + to[3] - to[1]];
    }
    if !i18n::motion::enabled() {
        place(w, to);
    } else if from != to || (r.right - r.left, r.bottom - r.top) != (to[2] - to[0], to[3] - to[1]) {
        work.moves.push(Move { w: w as isize, from, to, start: Instant::now() });
    }
    wake(&mut work);
}

/// Where `w` is on its way to.
pub(super) fn heading(w: HWND) -> Option<Rect> {
    let work = WORK.lock().unwrap();
    work.moves.iter().find(|m| m.w == w as isize).map(|m| m.to)
        .or_else(|| work.batch.iter().find(|b| b.0 == w as isize).map(|b| b.1))
}

/// Stops moving `w`: the user took hold of it, or it is being given back.
pub(crate) fn cancel(w: HWND) {
    let mut work = WORK.lock().unwrap();
    CANCEL_GEN.fetch_add(1, Ordering::AcqRel);
    work.moves.retain(|m| m.w != w as isize);
    work.batch.retain(|b| b.0 != w as isize);
}

/// Which window wears the ring; None takes it away. Also makes the ring look where its window is now.
pub(super) fn ring(target: Option<(HWND, u32)>) {
    let mut work = WORK.lock().unwrap();
    let new = target.map(|(w, c)| (w as isize, c));
    if new.is_some() || work.ring.is_some() {
        work.ring = new;
        wake(&mut work);
    }
}

/// One step of every glide; true while any is left. The lock is held: the calls only post to the windows.
fn step() -> bool {
    let mut work = WORK.lock().unwrap();
    work.moves.retain(|m| {
        let t = m.start.elapsed().as_secs_f32() / GLIDE.as_secs_f32();
        unsafe { place(m.w as HWND, between(m.from, m.to, ease(t))) };
        t < 1.0 && unsafe { IsWindow(m.w as HWND) } != 0
    });
    !work.moves.is_empty()
}

unsafe fn run() {
    windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(-4isize as _); // PER_MONITOR_AWARE_V2, as the tiler
    let mut msg: MSG = zeroed();
    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE); // makes the queue before anyone posts to it
    WORK.lock().unwrap().thread = windows_sys::Win32::System::Threading::GetCurrentThreadId();
    let mut ring = Ring::default();
    let mut until = Instant::now();
    loop {
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&msg);
            until = Instant::now() + Duration::from_millis(150); // the windows apply posted moves a little later
        }
        let (batch, batch_gen) = {
            let mut work = WORK.lock().unwrap();
            (std::mem::take(&mut work.batch), CANCEL_GEN.load(Ordering::Acquire))
        };
        if !batch.is_empty() {
            apply_deferred(&batch, batch_gen);
            until = Instant::now() + Duration::from_millis(150);
        }
        if step() {
            until = Instant::now() + Duration::from_millis(150);
        }
        let target = WORK.lock().unwrap().ring;
        let fading = ring.update(target);
        if fading || Instant::now() < until {
            if DwmFlush() < 0 {
                std::thread::sleep(Duration::from_millis(8));
            }
        } else if GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
            until = Instant::now() + Duration::from_millis(150);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glide_starts_at_the_window_overshoots_a_little_and_lands_on_the_tile() {
        assert!(ease(0.0).abs() < 0.001);
        assert_eq!(ease(1.0), 1.0);
        assert!(ease(0.2) > 0.6);
        let top = (0..=100).map(|i| ease(i as f32 / 100.0)).fold(0.0, f32::max);
        assert!(top > 1.0 && top < 1.03, "{top}");
        assert_eq!(between([0, 0, 100, 100], [200, 0, 400, 100], 0.5), [100, 0, 250, 100]);
    }

    #[test]
    fn defer_batch_empty_and_single_skip_hdwp() {
        let mut began = 0;
        let mut fell = Vec::new();
        defer_batch::<i32, usize>(&[], || false, |_| { began += 1; Some(1) }, |h, _, _| Some(h), |_| true, |w, r| fell.push((w, r)));
        assert_eq!(began, 0);
        assert!(fell.is_empty());

        let one = [(7, [0, 0, 100, 100])];
        defer_batch(&one, || false, |_| { began += 1; Some(1) }, |h, _, _| Some(h), |_| true, |w, r| fell.push((w, r)));
        assert_eq!(began, 0);
        assert_eq!(fell, one);
    }

    #[test]
    fn defer_batch_multi_propagates_hdwp_and_commits() {
        let items = [(1, [0, 0, 100, 100]), (2, [100, 0, 200, 100]), (3, [200, 0, 300, 100])];
        let (mut deferred, mut committed, mut fell) = (Vec::new(), None, Vec::new());
        defer_batch(
            &items,
            || false,
            |n| { assert_eq!(n, 3); Some(10usize) },
            |h, w, r| { deferred.push((h, w, r)); Some(h + 1) },
            |h| { committed = Some(h); true },
            |w, r| fell.push((w, r)),
        );
        assert_eq!(deferred, vec![(10, 1, items[0].1), (11, 2, items[1].1), (12, 3, items[2].1)]);
        assert_eq!(committed, Some(13));
        assert!(fell.is_empty());
    }

    #[test]
    fn defer_batch_falls_back_when_begin_fails() {
        let items = [(1, [0, 0, 100, 100]), (2, [100, 0, 200, 100])];
        let (mut deferred, mut ended, mut fell) = (0, 0, Vec::new());
        defer_batch(&items, || false, |_| None::<usize>, |h, _, _| { deferred += 1; Some(h) }, |_| { ended += 1; true }, |w, r| fell.push((w, r)));
        assert_eq!((deferred, ended), (0, 0));
        assert_eq!(fell, items);
    }

    #[test]
    fn defer_batch_mid_failure_skips_end_and_falls_back_all() {
        let items = [(1, [0, 0, 100, 100]), (2, [100, 0, 200, 100]), (3, [200, 0, 300, 100])];
        let (mut ended, mut fell) = (0, Vec::new());
        defer_batch(
            &items,
            || false,
            |_| Some(1usize),
            |h, w, _| if w == 2 { None } else { Some(h + 1) },
            |_| { ended += 1; true },
            |w, r| fell.push((w, r)),
        );
        assert_eq!(ended, 0);
        assert_eq!(fell, items);
    }

    #[test]
    fn defer_batch_end_failure_fallback_is_idempotent_after_partial_apply() {
        let items = [(1, [0, 0, 500, 500]), (2, [500, 0, 1000, 500])];
        let applied = RefCell::new(std::collections::HashMap::new());
        let mut fell = Vec::new();
        defer_batch(
            &items,
            || false,
            |_| Some(1usize),
            |h, _, _| Some(h),
            |_| {
                // Simulate Win32 partially applying the first window before EndDeferWindowPos fails.
                applied.borrow_mut().insert(items[0].0, items[0].1);
                false
            },
            |w, r| {
                fell.push((w, r));
                applied.borrow_mut().insert(w, r);
            },
        );
        assert_eq!(fell, items);
        let applied = applied.into_inner();
        assert_eq!(applied.get(&1), Some(&items[0].1));
        assert_eq!(applied.get(&2), Some(&items[1].1));
    }

    #[test]
    fn defer_batch_aborts_before_commit_when_cancelled_mid_flight() {
        let items = [(1, [0, 0, 100, 100]), (2, [100, 0, 200, 100])];
        let cancelled = Cell::new(false);
        let (mut ended, mut fell) = (0, Vec::new());
        defer_batch(
            &items,
            || cancelled.get(),
            |_| Some(1usize),
            |h, w, _| {
                if w == 2 { cancelled.set(true); }
                Some(h + 1)
            },
            |_| { ended += 1; true },
            |w, r| fell.push((w, r)),
        );
        assert_eq!(ended, 0);
        assert!(fell.is_empty());
    }

    #[test]
    fn partition_batch_splits_hung_or_uipi_windows_to_async() {
        let items = [(1, [0, 0, 400, 400]), (2, [400, 0, 800, 400]), (3, [800, 0, 1200, 400])];
        // Window 2 is hung/UIPI-protected: goes to async_only while 1 and 3 stay in the deferred batch.
        let (deferrable, async_only) = partition_batch(&items, |w| w != 2);
        assert_eq!(deferrable, vec![items[0], items[2]]);
        assert_eq!(async_only, vec![items[1]]);
    }
}
