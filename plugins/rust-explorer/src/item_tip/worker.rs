//! Bounded per-thread cache and single latest-wins background worker for PE version metadata.
use super::pe_info::{self, PeVersionInfo};
use crate::wm::ITEM_TIP;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock, atomic::{AtomicUsize, Ordering::Relaxed}},
};

pub(super) const MAX_CACHE: usize = 256;
pub(super) type TipKey = (String, u64, u64);

struct PeJob {
    seq: usize,
    tw: isize,
    path: PathBuf,
    key: TipKey,
}

pub(crate) struct PeDone {
    pub(super) seq: usize,
    pub(super) key: TipKey,
    pub(super) info: Option<PeVersionInfo>,
}

static NEXT_SEQ: AtomicUsize = AtomicUsize::new(1);
static LATEST_SEQ: AtomicUsize = AtomicUsize::new(0);
static PE_SLOT: OnceLock<Arc<(Mutex<Option<PeJob>>, Condvar)>> = OnceLock::new();

thread_local! {
    static CURRENT_SEQ: Cell<usize> = const { Cell::new(0) };
    static PE_CACHE: RefCell<HashMap<TipKey, Option<PeVersionInfo>>> = RefCell::new(HashMap::new());
}

/// Lossless, case-insensitive cache key avoiding extra disk I/O (preserves unpaired surrogates).
pub(super) fn make_key(path: &Path, size: u64, mtime: u64) -> TipKey {
    (crate::exact::show_name(path.as_os_str()).to_lowercase(), size, mtime)
}

pub(super) fn next_seq() -> usize {
    let seq = NEXT_SEQ.fetch_add(1, Relaxed);
    CURRENT_SEQ.set(seq);
    LATEST_SEQ.store(seq, Relaxed);
    seq
}

pub(super) fn current_seq() -> usize {
    CURRENT_SEQ.get()
}

pub(super) fn should_apply_done(done_seq: usize, cur_seq: usize, visible: bool, pending_seq: Option<usize>) -> bool {
    visible && done_seq == cur_seq && pending_seq == Some(done_seq)
}

pub(super) fn cached(key: &TipKey) -> Option<Option<PeVersionInfo>> {
    PE_CACHE.with_borrow(|m| m.get(key).cloned())
}

pub(super) fn store_cached(key: TipKey, val: Option<PeVersionInfo>) {
    PE_CACHE.with_borrow_mut(|m| cache_insert(m, key, val));
}

fn cache_insert(map: &mut HashMap<TipKey, Option<PeVersionInfo>>, key: TipKey, val: Option<PeVersionInfo>) {
    if map.len() >= MAX_CACHE && !map.contains_key(&key) {
        map.clear();
    }
    map.insert(key, val);
}

pub(super) fn request(seq: usize, tw: isize, path: PathBuf, key: TipKey) {
    let shared = PE_SLOT.get_or_init(|| {
        let shared = Arc::new((Mutex::new(None::<PeJob>), Condvar::new()));
        let worker = Arc::clone(&shared);
        std::thread::spawn(move || {
            let (lock, cvar) = &*worker;
            loop {
                let job = {
                    let Ok(mut slot) = lock.lock() else { return };
                    while slot.is_none() {
                        slot = match cvar.wait(slot) { Ok(g) => g, Err(_) => return };
                    }
                    slot.take()
                };
                let Some(job) = job else { continue };
                if job.seq != LATEST_SEQ.load(Relaxed) { continue; }
                let info = pe_info::read_pe_version(&job.path);
                if job.seq != LATEST_SEQ.load(Relaxed) { continue; }
                let _ = ITEM_TIP.post(job.tw, PeDone { seq: job.seq, key: job.key, info });
            }
        });
        shared
    });
    if let Ok(mut slot) = shared.0.lock() {
        *slot = Some(PeJob { seq, tw, path, key });
        shared.1.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_insert_stays_bounded() {
        let mut map = HashMap::new();
        for i in 0..MAX_CACHE {
            cache_insert(&mut map, (format!("c:\\{i}.exe"), 1, 1), None);
        }
        assert_eq!(map.len(), MAX_CACHE);
        cache_insert(&mut map, ("c:\\overflow.exe".into(), 1, 1), None);
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn make_key_is_case_insensitive_and_tracks_size_and_mtime() {
        let k1 = make_key(Path::new(r"C:\Windows\System32\KERNEL32.DLL"), 100, 200);
        let k2 = make_key(Path::new(r"c:\windows\system32\kernel32.dll"), 100, 200);
        let k_size = make_key(Path::new(r"C:\Windows\System32\kernel32.dll"), 101, 200);
        let k_time = make_key(Path::new(r"C:\Windows\System32\kernel32.dll"), 100, 201);
        assert_eq!(k1, k2);
        assert_ne!(k1, k_size);
        assert_ne!(k1, k_time);
    }

    #[test]
    fn should_apply_done_drops_stale_a_b_a_and_hidden_updates() {
        // Hover A (1) -> B (2) -> A (3): late response for A (1) or B (2) must not mutate UI.
        assert!(!should_apply_done(1, 3, true, Some(3)));
        assert!(!should_apply_done(2, 3, true, Some(3)));
        assert!(!should_apply_done(3, 3, false, Some(3)));
        assert!(!should_apply_done(3, 3, true, None));
        assert!(!should_apply_done(3, 3, true, Some(2)));
        assert!(should_apply_done(3, 3, true, Some(3)));
    }
}
