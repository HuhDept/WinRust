//! Icon RAII and a generation-keyed icon cache.
//!
//! Keys are `(id, PhysicalPx, generation)`: the generation bumps when the source of an id
//! changes (a shortcut's target, a theme switch), so a stale `HICON` is never shown again.
//! The cache holds at most [`IconCache::CAP`] entries (64) — after that the oldest drop.

use std::sync::{Arc, Mutex};

use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

use crate::dpi::PhysicalPx;

/// An icon Win32 owns through us: destroyed exactly once, when the last reference dies.
pub struct OwnedIcon {
    handle: HICON,
}

// SAFETY: HICON is an opaque process-wide ID, never dereferenced in Rust.
unsafe impl Send for OwnedIcon {}
unsafe impl Sync for OwnedIcon {}

impl OwnedIcon {
    /// Take ownership of a raw `HICON` (one that must be `DestroyIcon`ed).
    pub fn from_raw(handle: HICON) -> OwnedIcon {
        OwnedIcon { handle }
    }
    pub fn handle(&self) -> HICON {
        self.handle
    }
}

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.handle);
        }
    }
}

/// What identifies one cached icon: app id, requested device size, source generation.
pub type IconKey = (u64, PhysicalPx, u64);

/// `(id, px, generation)` -> `HICON`, at most [`IconCache::CAP`] live entries.
pub struct IconCache {
    entries: Mutex<Vec<(IconKey, Arc<OwnedIcon>)>>,
    generations: Mutex<Vec<(u64, u64)>>,
    cap: usize,
}

impl IconCache {
    pub const CAP: usize = 64;

    pub fn new() -> IconCache {
        IconCache {
            entries: Mutex::new(Vec::new()),
            generations: Mutex::new(Vec::new()),
            cap: Self::CAP,
        }
    }

    pub fn set_cap(&mut self, cap: usize) {
        self.cap = cap.max(1);
    }

    /// Current generation for `id` (0 when the id is new).
    pub fn generation(&self, id: u64) -> u64 {
        self.generations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(k, _)| *k == id)
            .map_or(0, |(_, g)| *g)
    }

    /// Bump the generation: every cached icon of `id` stops matching on the next request.
    pub fn invalidate(&mut self, id: u64) {
        let mut gens = self.generations.lock().unwrap_or_else(|e| e.into_inner());
        match gens.iter_mut().find(|(k, _)| *k == id) {
            Some((_, g)) => *g += 1,
            None => gens.push((id, 1)),
        }
    }

    /// The cached icon for the exact key, or `make()`'s result inserted under it.
    pub fn get_or_insert(&self, key: IconKey, make: impl FnOnce() -> OwnedIcon) -> Arc<OwnedIcon> {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = guard.iter().position(|(k, _)| *k == key) {
            let entry = guard.remove(i);
            guard.push(entry.clone());
            return entry.1;
        }
        let icon = Arc::new(make());
        if guard.len() >= self.cap {
            guard.remove(0);
        }
        guard.push((key, icon.clone()));
        icon
    }

    /// Drop every entry (theme switch), keeping generations.
    pub fn clear(&mut self) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: u64, px: i32, generation: u64) -> IconKey {
        (id, PhysicalPx(px), generation)
    }

    #[test]
    fn generation_bumps_invalidate_entries() {
        let mut cache = IconCache::new();
        assert_eq!(cache.generation(7), 0);
        let first = cache.get_or_insert(key(7, 32, 0), || OwnedIcon::from_raw(1usize as HICON));
        cache.invalidate(7);
        assert_eq!(cache.generation(7), 1);
        let second = cache.get_or_insert(key(7, 32, 1), || OwnedIcon::from_raw(2usize as HICON));
        assert_ne!(Arc::as_ptr(&first), Arc::as_ptr(&second));
    }

    #[test]
    fn cache_hits_same_key() {
        let cache = IconCache::new();
        let a = cache.get_or_insert(key(1, 16, 0), || OwnedIcon::from_raw(10usize as HICON));
        let b = cache.get_or_insert(key(1, 16, 0), unreachable_make);
        assert!(Arc::ptr_eq(&a, &b));
    }

    fn unreachable_make() -> OwnedIcon {
        panic!("cache must not rebuild an existing key");
    }

    #[test]
    fn cap_evicts_oldest() {
        let mut cache = IconCache::new();
        cache.set_cap(2);
        let keep = cache.get_or_insert(key(1, 0, 0), || OwnedIcon::from_raw(1usize as HICON));
        for id in 2..6 {
            cache.get_or_insert(key(id, 0, 0), || OwnedIcon::from_raw(1usize as HICON));
        }
        // (1, 0, 0) was evicted: reinserting must call make again
        let rebuilt = cache.get_or_insert(key(1, 0, 0), || OwnedIcon::from_raw(99usize as HICON));
        assert!(!Arc::ptr_eq(&keep, &rebuilt));
    }
}
