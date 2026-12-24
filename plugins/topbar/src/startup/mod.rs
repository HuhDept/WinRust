//! topbar: process startup and the priority message loop.
//! (split out of main.rs; shares its items through `super::*`).
//! CLI modes live in `cli`, starting the bar itself in `main_bar`.

use super::*;

unsafe fn init_dpi_awareness() {
    use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
        SetProcessDPIAware();
    }
}

pub(crate) unsafe fn main_bar_scale() -> f32 {
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let (mut dx, mut dy) = (0u32, 0u32);
    let mon = barmon::hmon();
    if !mon.is_null() && GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx > 0 {
        return dx as f32 / 96.0;
    }
    let dc = GetDC(null_mut());
    let s = GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0;
    ReleaseDC(null_mut(), dc);
    if s > 0.0 { s } else { 1.0 }
}

pub(crate) unsafe fn apply_main_scale(s: f32) -> bool {
    if !s.is_finite() || s <= 0.0 {
        return false;
    }
    let changed = (SCALE.get() - s).abs() >= 0.001;
    SCALE.set(s);
    SCALE_BITS.store(s.to_bits(), Relaxed);
    if changed {
        reload_icons();
    }
    changed
}

/// Priority message loop: input is never queued behind a paint.
///
/// `GetMessageW` returns strictly FIFO, so a ~15 ms full-window paint
/// delayed every `WM_MOUSEMOVE`/click posted during it by a whole frame.
/// This loop first drains *queued input* (keyboard/mouse, `0x100..=0x2FF`
/// plus `WM_INPUT`) with `PeekMessageW`, dispatching clicks/keys as they
/// arrive and coalescing `WM_MOUSEMOVE` bursts to the latest position per
/// drain, and only then takes the next message with blocking `GetMessageW`
/// (paint, timers, shell messages). A paint already pending is therefore
/// serviced only once no input is waiting, and input posted while a paint
/// runs is picked up on the next drain, before the following paint.
///
/// Why not `PeekMessageW` for `WM_PAINT` too: paints and timers are
/// *generated*, not queued, and `PeekMessageW(PM_REMOVE)` does not remove
/// a `WM_PAINT` — it clears only when `BeginPaint` runs. Holding a peeked
/// paint in a pending list re-peeks the same message forever: 100% CPU
/// and no paint ever dispatched. `GetMessageW` is the correct primitive
/// for generated messages; `PeekMessageW` is correct only for queued
/// input, which is all this loop peeks.
///
/// Windows still delivers messages to the thread that owns the window, so
/// this cannot move windows to another thread — it is the structural fix
/// available on one UI thread: paints become best-effort, input is
/// latency-critical. Clicks, keys and timers are never dropped.
unsafe fn run_priority_loop(mut on_msg: impl FnMut(&MSG) -> bool) {
    loop {
        // Drain queued input. Queued messages *are* removed by PM_REMOVE.
        let mut latest_move: Option<MSG> = None;
        for (lo, hi) in [(WM_KEYFIRST, WM_KEYLAST), (WM_MOUSEFIRST, WM_MOUSELAST), (WM_INPUT, WM_INPUT)] {
            loop {
                let mut m: MSG = zeroed();
                if PeekMessageW(&mut m, null_mut(), lo, hi, PM_REMOVE) == 0 {
                    break;
                }
                if m.message == WM_QUIT { return; }
                if m.message == WM_MOUSEMOVE {
                    // Keep only the newest move per window per drain.
                    // Hover only ever reads the latest x/y, so superseded
                    // moves are redundant, not lost input.
                    if !on_msg(&m) {
                        latest_move = Some(m);
                    }
                    continue;
                }
                if on_msg(&m) { continue; }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        // Latest pointer position before any pending paint, so hover
        // state is current for the frame that follows.
        if let Some(m) = latest_move {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // Everything else: blocking, generated messages included.
        let mut m: MSG = zeroed();
        if GetMessageW(&mut m, null_mut(), 0, 0) <= 0 {
            return; // WM_QUIT (0) or error (-1)
        }
        if on_msg(&m) { continue; }
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}


mod cli;
mod main_bar;

pub(super) fn run() {
    unsafe {
        if cli::try_cli_modes() {
            return;
        }
        main_bar::start_main_bar();
    }
}
