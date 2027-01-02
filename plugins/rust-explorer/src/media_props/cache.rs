//! Bounded thread-safe metadata cache and HDD-serialized `get_or_read` for `media_props`.

use std::{
    collections::{HashMap, VecDeque},
    os::windows::fs::MetadataExt,
    path::Path,
    sync::{Mutex, OnceLock},
};

use super::{MediaMeta, read_media_meta};

pub(super) type CacheKey = (String, u64, u64); // (norm_path, size, mtime)

pub(super) const MAX_CACHE: usize = 4096;

pub(super) struct MetaCache {
    pub(super) map: HashMap<CacheKey, MediaMeta>,
    order: VecDeque<CacheKey>,
    created_map: HashMap<String, u64>,
}

impl MetaCache {
    fn new() -> Self {
        Self { map: HashMap::new(), order: VecDeque::new(), created_map: HashMap::new() }
    }

    fn insert(&mut self, key: CacheKey, meta: MediaMeta) {
        if let Some(c) = meta.created {
            self.created_map.insert(key.0.clone(), c);
        }
        if !self.map.contains_key(&key) {
            if self.order.len() >= MAX_CACHE
                && let Some(old) = self.order.pop_front() { self.map.remove(&old); }
            self.order.push_back(key.clone());
        }
        self.map.insert(key, meta);
    }
}

static CACHE: OnceLock<Mutex<MetaCache>> = OnceLock::new();
/// Serializes property-store reads on spinning disks (`jobs::seek_penalty == true`) so the 2-worker
/// pool never issues concurrent seeks against a single HDD head, while SSD/NVMe stays parallel.
static HDD_IO_LOCK: Mutex<()> = Mutex::new(());

pub(super) fn cache() -> &'static Mutex<MetaCache> {
    CACHE.get_or_init(|| Mutex::new(MetaCache::new()))
}

pub(super) fn norm(path: &Path) -> String {
    path.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase()
}

/// Records file creation time observed cheaply during directory listing (`read_sorted`).
pub(crate) fn note_created(path: &Path, created: u64) {
    if created == 0 { return; }
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    if c.created_map.len() > 32_768 { c.created_map.clear(); }
    c.created_map.insert(norm(path), created);
}

/// Fast non-blocking lookup of creation time from cache (or reads `fs::metadata` if `allow_stat`).
pub(crate) fn created_of(path: &Path, allow_stat: bool) -> u64 {
    let key = norm(path);
    if let Some(&t) = cache().lock().unwrap_or_else(|e| e.into_inner()).created_map.get(&key) {
        return t;
    }
    if !allow_stat { return 0; }
    let t = std::fs::metadata(path).map_or(0, |m| m.creation_time());
    if t > 0 {
        cache().lock().unwrap_or_else(|e| e.into_inner()).created_map.insert(key, t);
    }
    t
}

/// Non-blocking cache lookup for `path` at `(size, time)`.
pub(crate) fn get_cached(path: &Path, size: u64, time: u64) -> Option<MediaMeta> {
    let key = (norm(path), size, time);
    cache().lock().unwrap_or_else(|e| e.into_inner()).map.get(&key).cloned()
}

/// Blocking cache-or-read helper for background workers (e.g. Details pane preview worker).
pub(crate) fn get_or_read(path: &Path, size: u64, time: u64) -> MediaMeta {
    if let Some(hit) = get_cached(path, size, time) { return hit; }
    let _hdd = crate::jobs::seek_penalty(path)
        .then(|| HDD_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner()));
    let meta = read_media_meta(path);
    drop(_hdd);
    let key = (norm(path), size, time);
    cache().lock().unwrap_or_else(|e| e.into_inner()).insert(key, meta.clone());
    meta
}
