//! Background filesystem probes for rs-launcher (#1629): Run folder listings and recent-file checks
//! stay off the UI thread, ordered or bounded, and stale answers are dropped by `QUERY_SEQ`.
use crate::*;
use std::sync::{
    Mutex,
    atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst},
    mpsc,
};

pub(crate) const WM_RUN_FOLDER: u32 = WM_APP + 12;
pub(crate) const WM_RECENT: u32 = WM_APP + 13;
const MAX_RUN_PROBES: usize = 4;
const MAX_RUN_ROWS: usize = 30;

struct RecentCache {
    rev: u64,
    paths: Vec<String>,
}

type RunProbeReq = (isize, u64, String, Vec<(String, run::Src)>);

static RECENT_CACHE: Mutex<RecentCache> = Mutex::new(RecentCache { rev: 0, paths: Vec::new() });
static RECENT_WANT: AtomicU64 = AtomicU64::new(0);
static RECENT_TX: Mutex<Option<mpsc::Sender<RecentOp>>> = Mutex::new(None);
pub(crate) static RECENT_ANSWER: Mutex<Option<(u64, u64, Vec<String>)>> = Mutex::new(None);

static RUN_FOLDER_INFLIGHT: AtomicUsize = AtomicUsize::new(0);
static PENDING_RUN_PROBE: Mutex<Option<RunProbeReq>> = Mutex::new(None);
pub(crate) static RUN_FOLDER_ANSWER: Mutex<Option<(u64, Vec<String>, Vec<run::Src>)>> = Mutex::new(None);

enum RecentOp {
    Warm,
    Remember(String),
    Forget(String),
    Rename(String, String),
    Refresh { hw: isize, seq: u64 },
}

struct InflightGuard(&'static AtomicUsize);
impl Drop for InflightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
        drain_pending_run_probe();
    }
}

fn try_take_probe_slot(counter: &AtomicUsize, max: usize) -> bool {
    let mut cur = counter.load(SeqCst);
    while cur < max {
        match counter.compare_exchange_weak(cur, cur + 1, SeqCst, SeqCst) {
            Ok(_) => return true,
            Err(next) => cur = next,
        }
    }
    false
}

/// Checks `seq == cur_seq` and whether a cached answer slot may be overwritten without clobbering a newer answer.
fn should_store_answer(slot_seq: Option<u64>, seq: u64, cur_seq: u64) -> bool {
    seq == cur_seq && slot_seq.is_none_or(|prev| seq >= prev)
}

/// Pure gate deciding whether a finished recent-files refresh still matches the visible UI state.
pub(crate) fn should_apply_recent(
    seq: u64,
    cur_seq: u64,
    visible: bool,
    run: bool,
    renaming: bool,
    text_empty: bool,
    menu_open: bool,
) -> bool {
    seq == cur_seq && visible && !run && !renaming && text_empty && !menu_open
}

/// Pure gate deciding whether a finished Run folder probe still matches the visible UI state.
pub(crate) fn should_apply_run_folder(
    seq: u64,
    cur_seq: u64,
    visible: bool,
    run: bool,
    renaming: bool,
) -> bool {
    seq == cur_seq && visible && run && !renaming
}

fn send_recent_op(mut op: RecentOp) {
    let Ok(mut slot) = RECENT_TX.lock() else { return };
    if let Some(tx) = slot.as_ref() {
        match tx.send(op) {
            Ok(()) => return,
            Err(err) => {
                op = err.0;
                *slot = None;
            }
        }
    }
    let (tx, rx) = mpsc::channel::<RecentOp>();
    if std::thread::Builder::new().spawn(move || recent_worker(rx)).is_ok() {
        // Channel was freshly created with a live receiver; send only fails if the worker panicked immediately.
        let _ = tx.send(op);
        *slot = Some(tx);
    }
}

/// Single FIFO worker serialising recent-history writes and coalescing refreshes in submission order.
fn recent_worker(rx: mpsc::Receiver<RecentOp>) {
    let mut refreshed = false;
    while let Ok(op) = rx.recv() {
        match op {
            RecentOp::Warm => {
                if refreshed {
                    continue;
                }
                let Ok(rev_before) = RECENT_CACHE.lock().map(|c| c.rev) else { continue };
                let paths = recent::paths();
                if let Ok(mut cache) = RECENT_CACHE.lock() {
                    if cache.rev == rev_before && cache.paths.is_empty() {
                        cache.paths = paths;
                    }
                    refreshed = true;
                }
            }
            RecentOp::Remember(path) => {
                recent::remember(&path);
                refreshed = true;
            }
            RecentOp::Forget(path) => {
                recent::forget(&path);
                refreshed = true;
            }
            RecentOp::Rename(old, new) => {
                recent::rename(&old, &new);
                refreshed = true;
            }
            RecentOp::Refresh { hw, seq } => {
                if seq != RECENT_WANT.load(SeqCst) {
                    continue;
                }
                let Ok(rev_before) = RECENT_CACHE.lock().map(|c| c.rev) else { continue };
                let paths = recent::paths();
                let updated = if let Ok(mut cache) = RECENT_CACHE.lock() {
                    if cache.rev == rev_before {
                        cache.paths = paths.clone();
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !updated {
                    continue;
                }
                refreshed = true;
                let post = if let Ok(mut ans) = RECENT_ANSWER.lock() {
                    let cur = QUERY_SEQ.load(SeqCst);
                    if should_store_answer(ans.as_ref().map(|a| a.0), seq, cur) {
                        *ans = Some((seq, rev_before, paths));
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if post {
                    // SAFETY: `hw` is the launcher's top-level window handle; posting a custom message is thread-safe.
                    unsafe { PostMessageW(hw as HWND, WM_RECENT, 0, 0) };
                }
            }
        }
    }
}

/// Populates the in-memory recent-files cache once at startup without blocking the UI thread.
pub(crate) fn warm_recent() {
    send_recent_op(RecentOp::Warm);
}

/// Returns the current recent-history mutation revision.
pub(crate) fn recent_gen() -> u64 {
    RECENT_CACHE.lock().map(|c| c.rev).unwrap_or(0)
}

/// Returns the latest cached recent-files list immediately without any filesystem I/O.
pub(crate) fn cached_recent() -> Vec<String> {
    RECENT_CACHE.lock().map(|c| c.paths.clone()).unwrap_or_default()
}

pub(crate) fn note_recent_remember(path: String) {
    if let Ok(mut cache) = RECENT_CACHE.lock() {
        cache.rev = cache.rev.wrapping_add(1);
        recent::remember_cached(&mut cache.paths, &path);
    }
    send_recent_op(RecentOp::Remember(path));
}

pub(crate) fn note_recent_forget(path: String) {
    if let Ok(mut cache) = RECENT_CACHE.lock() {
        cache.rev = cache.rev.wrapping_add(1);
        recent::forget_cached(&mut cache.paths, &path);
    }
    send_recent_op(RecentOp::Forget(path));
}

pub(crate) fn note_recent_rename(old: String, new: String) {
    if let Ok(mut cache) = RECENT_CACHE.lock() {
        cache.rev = cache.rev.wrapping_add(1);
        recent::rename_cached(&mut cache.paths, &old, &new);
    }
    send_recent_op(RecentOp::Rename(old, new));
}

/// Refreshes `recent::paths()` on the ordered background worker and posts `WM_RECENT` for `seq`.
pub(crate) fn refresh_recent(h: HWND, seq: u64) {
    RECENT_WANT.store(seq, SeqCst);
    send_recent_op(RecentOp::Refresh { hw: h as isize, seq });
}

fn spawn_run_probe(req: RunProbeReq) {
    let (hw, seq, text, base) = req;
    let spawned = std::thread::Builder::new().spawn(move || {
        let _guard = InflightGuard(&RUN_FOLDER_INFLIGHT);
        if QUERY_SEQ.load(SeqCst) != seq {
            return;
        }
        let entries = run::folder_entries(&text);
        if entries.is_empty() || QUERY_SEQ.load(SeqCst) != seq {
            return;
        }
        let (res, src): (Vec<String>, Vec<run::Src>) = run::merge_folder_rows(base, entries).into_iter().unzip();
        let post = if let Ok(mut ans) = RUN_FOLDER_ANSWER.lock() {
            let cur = QUERY_SEQ.load(SeqCst);
            if should_store_answer(ans.as_ref().map(|a| a.0), seq, cur) {
                *ans = Some((seq, res, src));
                true
            } else {
                false
            }
        } else {
            false
        };
        if post {
            // SAFETY: `hw` is the launcher's top-level window handle; posting a custom message is thread-safe.
            unsafe { PostMessageW(hw as HWND, WM_RUN_FOLDER, 0, 0) };
        }
    });
    if spawned.is_err() {
        RUN_FOLDER_INFLIGHT.fetch_sub(1, SeqCst);
        drain_pending_run_probe();
    }
}

fn drain_pending_run_probe() {
    let pending = PENDING_RUN_PROBE.lock().ok().and_then(|mut slot| slot.take());
    let Some(req) = pending else { return };
    if QUERY_SEQ.load(SeqCst) != req.1 {
        return;
    }
    if try_take_probe_slot(&RUN_FOLDER_INFLIGHT, MAX_RUN_PROBES) {
        spawn_run_probe(req);
    } else if let Ok(mut slot) = PENDING_RUN_PROBE.lock() {
        if slot.as_ref().is_none_or(|p| req.1 >= p.1) {
            *slot = Some(req);
        }
    }
}

/// Probes a typed Run folder path on a bounded worker pool and posts `WM_RUN_FOLDER` if `seq` is still current.
/// When all worker slots are busy, keeps the newest pending request so a local path still runs once a slot frees up.
pub(crate) fn probe_run_folder(h: HWND, seq: u64, text: String, base: Vec<(String, run::Src)>) {
    if base.len() >= MAX_RUN_ROWS || run::folder_target(&text).is_none() {
        return;
    }
    let req = (h as isize, seq, text, base);
    if try_take_probe_slot(&RUN_FOLDER_INFLIGHT, MAX_RUN_PROBES) {
        spawn_run_probe(req);
    } else if let Ok(mut slot) = PENDING_RUN_PROBE.lock() {
        *slot = Some(req);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_apply_gate_requires_matching_empty_search_state() {
        assert!(should_apply_recent(5, 5, true, false, false, true, false));
        assert!(!should_apply_recent(4, 5, true, false, false, true, false));
        assert!(!should_apply_recent(5, 5, false, false, false, true, false));
        assert!(!should_apply_recent(5, 5, true, true, false, true, false));
        assert!(!should_apply_recent(5, 5, true, false, true, true, false));
        assert!(!should_apply_recent(5, 5, true, false, false, false, false));
        assert!(!should_apply_recent(5, 5, true, false, false, true, true));
    }

    #[test]
    fn run_folder_apply_gate_requires_matching_run_state() {
        assert!(should_apply_run_folder(7, 7, true, true, false));
        assert!(!should_apply_run_folder(6, 7, true, true, false));
        assert!(!should_apply_run_folder(7, 7, false, true, false));
        assert!(!should_apply_run_folder(7, 7, true, false, false));
        assert!(!should_apply_run_folder(7, 7, true, true, true));
    }

    #[test]
    fn answer_slot_never_regresses_to_stale_seq() {
        assert!(should_store_answer(None, 5, 5));
        assert!(!should_store_answer(None, 4, 5));
        assert!(should_store_answer(Some(4), 5, 5));
        assert!(!should_store_answer(Some(6), 5, 5));
        assert!(should_store_answer(Some(5), 5, 5));
    }

    #[test]
    fn probe_slot_counter_is_bounded() {
        let ctr = AtomicUsize::new(0);
        for _ in 0..MAX_RUN_PROBES {
            assert!(try_take_probe_slot(&ctr, MAX_RUN_PROBES));
        }
        assert!(!try_take_probe_slot(&ctr, MAX_RUN_PROBES));
        ctr.fetch_sub(1, SeqCst);
        assert!(try_take_probe_slot(&ctr, MAX_RUN_PROBES));
    }
}
