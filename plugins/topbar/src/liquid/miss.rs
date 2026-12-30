//! What follows when the GPU gave no glass for a frame.

/// Reason a glass render job did not produce usable pixels on this paint.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum GpuMiss {
    Pending { hung: bool, waited_ms: u32 },
    Superseded,
    QueueFull,
    BadReply,
    Unavailable,
}

/// Computes `(next_fails, pause_gpu, retry_paint)` after a missed GPU render.
/// Only a superseded job on a healthy, visible window triggers an immediate repaint;
/// a full queue, invalid reply, or paused GPU never spins in a tight `WM_PAINT` loop.
pub(super) fn miss_action(miss: GpuMiss, prev_fails: u32, worker_ready: bool, visible: bool) -> (u32, bool, bool) {
    let (cost, hung, retry_candidate) = match miss {
        GpuMiss::Pending { hung, waited_ms } => (waited_ms.saturating_add(1), hung, false),
        GpuMiss::Superseded => (1, false, true),
        GpuMiss::QueueFull | GpuMiss::BadReply => (250, false, false),
        GpuMiss::Unavailable => (1000, true, false),
    };
    let next_fails = prev_fails.saturating_add(cost);
    let pause = hung || next_fails >= 1000;
    let retry = retry_candidate && !pause && worker_ready && visible;
    (if pause { 0 } else { next_fails }, pause, retry)
}
