//! topbar: tracks in-flight window switches and window-scoped wheel-down cancellations.

use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct InFlight {
    window: usize,
    epoch: u64,
    cancelled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PostRestore {
    /// A cancel or minimize on this window superseded this restore while it was running: minimize it again.
    ReMinimize,
    /// Another switch or an unrelated minimize took over: leave restored, skip foreground.
    Yield,
    /// This restore is still the newest active request: finish repainting and take foreground if needed.
    Complete,
}

pub(super) struct SwitchState {
    seq: u64,
    in_flight: Vec<InFlight>,
}

impl SwitchState {
    pub(super) const fn new() -> Self {
        Self { seq: 0, in_flight: Vec::new() }
    }

    pub(super) fn begin(&mut self, window: usize) -> u64 {
        self.seq += 1;
        let epoch = self.seq;
        // A newer switch for the same window supersedes an earlier cancel on its still-blocked restore.
        for entry in &mut self.in_flight {
            if entry.window == window {
                entry.cancelled = false;
            }
        }
        self.in_flight.push(InFlight { window, epoch, cancelled: false });
        epoch
    }

    pub(super) fn bump(&mut self) {
        self.seq += 1;
    }

    /// Supersedes active switches (e.g. a synchronous Alt+Tab handoff) and clears any pending cancel on `window`
    /// so an earlier cancelled restore for `window` yields instead of re-minimizing it.
    pub(super) fn supersede(&mut self, window: usize) {
        self.seq += 1;
        for entry in &mut self.in_flight {
            if entry.window == window {
                entry.cancelled = false;
            }
        }
    }

    pub(super) fn on_minimize(&mut self, window: usize) {
        self.seq += 1;
        self.cancel(window);
    }

    pub(super) fn cancel(&mut self, window: usize) -> bool {
        let mut hit = false;
        for entry in &mut self.in_flight {
            if entry.window == window {
                entry.cancelled = true;
                hit = true;
            }
        }
        hit
    }

    fn cancelled(&self, epoch: u64) -> bool {
        self.in_flight.iter().any(|e| e.epoch == epoch && e.cancelled)
    }

    fn active(&self, epoch: u64) -> bool {
        self.seq == epoch && self.in_flight.iter().any(|e| e.epoch == epoch && !e.cancelled)
    }

    pub(super) fn is_active(&self, epoch: Option<u64>) -> bool {
        match epoch {
            None => true,
            Some(epoch) => self.active(epoch),
        }
    }

    pub(super) fn is_cancelled(&self, epoch: Option<u64>) -> bool {
        epoch.is_some_and(|epoch| self.cancelled(epoch))
    }

    pub(super) fn post_restore(&self, epoch: Option<u64>) -> PostRestore {
        match epoch {
            None => PostRestore::Complete,
            Some(epoch) if self.cancelled(epoch) => PostRestore::ReMinimize,
            Some(epoch) if self.active(epoch) => PostRestore::Complete,
            Some(_) => PostRestore::Yield,
        }
    }

    pub(super) fn finish(&mut self, epoch: Option<u64>) {
        if let Some(epoch) = epoch {
            self.in_flight.retain(|e| e.epoch != epoch);
        }
    }
}

static STATE: Mutex<SwitchState> = Mutex::new(SwitchState::new());

fn lock(state: &Mutex<SwitchState>) -> MutexGuard<'_, SwitchState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) struct SwitchGuard(u64);

impl SwitchGuard {
    pub(super) fn epoch(&self) -> Option<u64> {
        Some(self.0)
    }

    pub(super) fn is_active(&self) -> bool {
        is_active(self.epoch())
    }
}

impl Drop for SwitchGuard {
    fn drop(&mut self) {
        lock(&STATE).finish(Some(self.0));
    }
}

pub(super) fn begin(window: usize) -> SwitchGuard {
    SwitchGuard(lock(&STATE).begin(window))
}

/// Invalidates every pending switch so it yields instead of stealing focus once ready.
pub(crate) fn invalidate() {
    lock(&STATE).bump();
}

/// Invalidates active switches and clears any pending cancel on `window` for a direct Alt+Tab handoff.
pub(super) fn supersede(window: usize) {
    lock(&STATE).supersede(window);
}

pub(super) fn on_minimize(window: usize) {
    lock(&STATE).on_minimize(window);
}

pub(super) fn cancel(window: usize) -> bool {
    lock(&STATE).cancel(window)
}

pub(super) fn is_active(epoch: Option<u64>) -> bool {
    lock(&STATE).is_active(epoch)
}

pub(super) fn is_cancelled(epoch: Option<u64>) -> bool {
    lock(&STATE).is_cancelled(epoch)
}

/// Runs a blocking restore step under `state`, checking `is_active` before and `post_restore` after.
/// Returns `false` if the request was already superseded before `restore` ran.
pub(super) fn run_restore_on(
    state: &Mutex<SwitchState>,
    epoch: Option<u64>,
    restore: impl FnOnce(),
    reminimize: impl FnOnce(),
    repaint: impl FnOnce(),
    focus: impl FnOnce(),
) -> bool {
    if !lock(state).is_active(epoch) {
        return false;
    }
    restore();
    // Check after restore and after repaint so a cancel that landed meanwhile still re-minimizes.
    let post = lock(state).post_restore(epoch);
    if post == PostRestore::ReMinimize {
        reminimize();
    } else {
        repaint();
        if post == PostRestore::Complete {
            let after = lock(state).post_restore(epoch);
            match after {
                PostRestore::ReMinimize => reminimize(),
                PostRestore::Complete => focus(),
                PostRestore::Yield => {}
            }
        }
    }
    true
}

pub(super) fn run_restore(
    epoch: Option<u64>,
    restore: impl FnOnce(),
    reminimize: impl FnOnce(),
    repaint: impl FnOnce(),
    focus: impl FnOnce(),
) -> bool {
    run_restore_on(&STATE, epoch, restore, reminimize, repaint, focus)
}

#[cfg(test)]
mod tests {
    use super::{PostRestore, SwitchState, run_restore_on};
    use std::sync::{Arc, Mutex, mpsc};

    #[test]
    fn cancel_only_affects_the_target_window() {
        let mut s = SwitchState::new();
        let a = Some(s.begin(100));
        assert!(s.is_active(a));
        // Wheel-down on an unrelated minimized window must not cancel A's pending restore.
        assert!(!s.cancel(200));
        assert!(s.is_active(a));
        assert!(!s.is_cancelled(a));
        assert_eq!(s.post_restore(a), PostRestore::Complete);

        // Even when both A and B have in-flight restores, cancelling A leaves B active.
        let b = Some(s.begin(200));
        assert!(s.cancel(100));
        assert!(s.is_cancelled(a));
        assert_eq!(s.post_restore(a), PostRestore::ReMinimize);
        assert!(s.is_active(b));
        assert!(!s.is_cancelled(b));
        assert_eq!(s.post_restore(b), PostRestore::Complete);

        s.finish(a);
        s.finish(b);
        assert!(!s.cancel(100));
        assert!(!s.cancel(200));
    }

    #[test]
    fn cancel_during_blocking_restore_reminimizes_and_keeps_maximized_state() {
        let state = Arc::new(Mutex::new(SwitchState::new()));
        let epoch_a = Some(state.lock().unwrap().begin(100));
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();

        let was_max_kept = Arc::new(Mutex::new(false));
        let reminimized = Arc::new(Mutex::new(false));
        let focused = Arc::new(Mutex::new(false));

        let s2 = Arc::clone(&state);
        let w2 = Arc::clone(&was_max_kept);
        let r2 = Arc::clone(&reminimized);
        let f2 = Arc::clone(&focused);
        let handle = std::thread::spawn(move || {
            let ran = run_restore_on(
                &s2,
                epoch_a,
                || {
                    entered_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                },
                || {
                    assert!(s2.try_lock().is_ok(), "reminimize must run without holding SwitchState lock");
                    *w2.lock().unwrap() = true;
                    *r2.lock().unwrap() = true;
                },
                || {},
                || { *f2.lock().unwrap() = true; },
            );
            s2.lock().unwrap().finish(epoch_a);
            ran
        });

        // Wait until the restore thread is blocked inside the restore call.
        entered_rx.recv().unwrap();
        // Cancel A while it is blocked, then switch to unrelated window B.
        assert!(state.lock().unwrap().cancel(100));
        let epoch_b = Some(state.lock().unwrap().begin(200));
        // Unblock A's restore thread and verify it re-minimizes without stealing focus or breaking B.
        release_tx.send(()).unwrap();
        assert!(handle.join().unwrap());
        assert!(*reminimized.lock().unwrap());
        assert!(*was_max_kept.lock().unwrap());
        assert!(!*focused.lock().unwrap());
        assert!(state.lock().unwrap().is_active(epoch_b));
    }

    #[test]
    fn cancel_before_restore_skips_blocking_call_without_reminimizing() {
        let state = Mutex::new(SwitchState::new());
        let epoch = Some(state.lock().unwrap().begin(100));
        assert!(state.lock().unwrap().cancel(100));
        let mut restored = false;
        let mut reminimized = false;
        let ran = run_restore_on(&state, epoch, || restored = true, || reminimized = true, || {}, || {});
        assert!(!ran);
        assert!(!restored);
        assert!(!reminimized);
    }

    #[test]
    fn newer_restore_on_same_window_supersedes_earlier_cancel() {
        let mut s = SwitchState::new();
        let first = Some(s.begin(100));
        assert!(s.cancel(100));
        assert_eq!(s.post_restore(first), PostRestore::ReMinimize);
        // User scrolls up again on window 100 before the first restore returns: must not re-minimize.
        let second = Some(s.begin(100));
        assert_eq!(s.post_restore(first), PostRestore::Yield);
        assert!(s.is_active(second));
        assert_eq!(s.post_restore(second), PostRestore::Complete);
    }

    #[test]
    fn switching_to_another_window_or_minimizing_yields_without_reminimizing() {
        let mut s = SwitchState::new();
        let a = Some(s.begin(100));
        let b = Some(s.begin(200));
        assert_eq!(s.post_restore(a), PostRestore::Yield);
        assert_eq!(s.post_restore(b), PostRestore::Complete);
        // Minimizing an unrelated window yields B without re-minimizing B.
        s.on_minimize(300);
        assert_eq!(s.post_restore(b), PostRestore::Yield);
        // Minimizing a window with an in-flight restore re-minimizes only that window.
        let c = Some(s.begin(400));
        let d = Some(s.begin(500));
        s.on_minimize(400);
        assert_eq!(s.post_restore(c), PostRestore::ReMinimize);
        assert_eq!(s.post_restore(d), PostRestore::Yield);
        // A newer restore on the same window supersedes the minimize cancel.
        let c2 = Some(s.begin(400));
        assert_eq!(s.post_restore(c), PostRestore::Yield);
        assert_eq!(s.post_restore(c2), PostRestore::Complete);
        // Bumping the generation (e.g. own-process switch or Minimize All) yields without re-minimizing.
        s.bump();
        assert!(!s.is_active(c2));
        assert!(!s.is_cancelled(c2));
        assert_eq!(s.post_restore(c2), PostRestore::Yield);
    }

    #[test]
    fn normal_restore_completes_without_holding_state_lock() {
        let state = Mutex::new(SwitchState::new());
        let first = Some(state.lock().unwrap().begin(100));
        for epoch in [first, None] {
            let order = std::cell::RefCell::new(Vec::new());
            let ran = run_restore_on(
                &state,
                epoch,
                || {
                    assert!(state.try_lock().is_ok(), "restore must not hold SwitchState lock");
                    order.borrow_mut().push("restore");
                },
                || panic!("reminimize must not run on active restore"),
                || {
                    assert!(state.try_lock().is_ok(), "repaint must not hold SwitchState lock");
                    order.borrow_mut().push("repaint");
                },
                || {
                    assert!(state.try_lock().is_ok(), "focus must not hold SwitchState lock");
                    order.borrow_mut().push("focus");
                },
            );
            assert!(ran);
            assert_eq!(*order.borrow(), vec!["restore", "repaint", "focus"]);
            state.lock().unwrap().finish(epoch);
        }
    }

    #[test]
    fn restore_yields_and_skips_focus_when_superseded_during_restore_or_repaint() {
        let state = Mutex::new(SwitchState::new());
        let a = Some(state.lock().unwrap().begin(100));
        let steps = std::cell::RefCell::new(Vec::new());
        let ran = run_restore_on(
            &state,
            a,
            || {
                let _b = state.lock().unwrap().begin(200);
                steps.borrow_mut().push("restore");
            },
            || panic!("reminimize must not run on yield"),
            || {
                assert!(state.try_lock().is_ok(), "repaint on yield must not hold SwitchState lock");
                steps.borrow_mut().push("repaint");
            },
            || panic!("focus must not run on yield"),
        );
        assert!(ran);
        assert_eq!(*steps.borrow(), vec!["restore", "repaint"]);

        // Superseded by another window's minimize between repaint and focus: repaint runs, focus is skipped.
        let c = Some(state.lock().unwrap().begin(300));
        let steps2 = std::cell::RefCell::new(Vec::new());
        let ran2 = run_restore_on(
            &state,
            c,
            || steps2.borrow_mut().push("restore"),
            || panic!("reminimize must not run"),
            || {
                state.lock().unwrap().on_minimize(999);
                steps2.borrow_mut().push("repaint");
            },
            || panic!("focus must not run after on_minimize"),
        );
        assert!(ran2);
        assert_eq!(*steps2.borrow(), vec!["restore", "repaint"]);

        // Cancelled (or minimized) for the same window during repaint: reminimize runs and focus is skipped.
        let d = Some(state.lock().unwrap().begin(400));
        let steps3 = std::cell::RefCell::new(Vec::new());
        let ran3 = run_restore_on(
            &state,
            d,
            || steps3.borrow_mut().push("restore"),
            || {
                assert!(state.try_lock().is_ok(), "reminimize after repaint must not hold SwitchState lock");
                steps3.borrow_mut().push("reminimize");
            },
            || {
                state.lock().unwrap().cancel(400);
                steps3.borrow_mut().push("repaint");
            },
            || panic!("focus must not run after cancel during repaint"),
        );
        assert!(ran3);
        assert_eq!(*steps3.borrow(), vec!["restore", "repaint", "reminimize"]);
    }

    #[test]
    fn supersede_yields_other_switches_and_clears_cancel_on_target() {
        let mut s = SwitchState::new();
        let a = Some(s.begin(100));
        assert!(s.cancel(100));
        assert_eq!(s.post_restore(a), PostRestore::ReMinimize);
        let b = Some(s.begin(200));
        assert!(s.is_active(b));

        // Direct Alt+Tab to window 100 must yield B (no late focus steal) and clear A's cancel (no re-minimize).
        s.supersede(100);
        assert!(!s.is_active(b));
        assert_eq!(s.post_restore(b), PostRestore::Yield);
        assert!(!s.is_cancelled(a));
        assert_eq!(s.post_restore(a), PostRestore::Yield);

        // An unrelated window's pending cancel remains intact.
        let c = Some(s.begin(300));
        assert!(s.cancel(300));
        s.supersede(100);
        assert_eq!(s.post_restore(c), PostRestore::ReMinimize);
    }
}
