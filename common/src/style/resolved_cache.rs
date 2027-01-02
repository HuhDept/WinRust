//! Lock-free fast-path theme cache for `WM_PAINT` backed by `AtomicU64`, `OnceLock<RwLock<_>>`,
//! and a thread-local `Arc<ResolvedTheme>` mirror (`std`-only, zero external dependencies).

use super::ResolvedTheme;
use std::cell::RefCell;
use std::sync::{
    Arc, OnceLock, RwLock,
    atomic::{AtomicU64, Ordering},
};

static RESOLVED_GEN: AtomicU64 = AtomicU64::new(0);
static RESOLVED_GLOBAL: OnceLock<RwLock<(u64, Arc<ResolvedTheme>)>> = OnceLock::new();

thread_local! {
    static TLS_THEME: RefCell<(u64, Option<Arc<ResolvedTheme>>)> = const { RefCell::new((0, None)) };
}

fn global_slot() -> &'static RwLock<(u64, Arc<ResolvedTheme>)> {
    RESOLVED_GLOBAL.get_or_init(|| {
        let initial = Arc::new(super::resolved());
        let g = RESOLVED_GEN.fetch_add(1, Ordering::AcqRel).wrapping_add(1).max(1);
        RwLock::new((g, initial))
    })
}

/// Publishes a freshly resolved theme snapshot globally and returns its new generation number.
///
/// Uses poison-resilient `RwLock` recovery so unwind-mode crates (`rust-search`) never cascade-panic.
pub fn publish_resolved_theme(theme: ResolvedTheme) -> u64 {
    let arc = Arc::new(theme);
    let slot = global_slot();
    let next_gen = {
        let mut w = slot.write().unwrap_or_else(|e| e.into_inner());
        let g = RESOLVED_GEN.fetch_add(1, Ordering::AcqRel).wrapping_add(1).max(1);
        *w = (g, Arc::clone(&arc));
        g
    };
    TLS_THEME.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() {
            *b = (next_gen, Some(arc));
        }
    });
    next_gen
}

/// Returns the current global theme generation counter (`0` before first init/publish).
#[inline]
pub fn current_theme_generation() -> u64 {
    RESOLVED_GEN.load(Ordering::Acquire)
}

/// Returns the current `Arc<ResolvedTheme>` using a lock-free `AtomicU64` + TLS fast path.
pub fn current_resolved_theme() -> Arc<ResolvedTheme> {
    let g = RESOLVED_GEN.load(Ordering::Acquire);
    if g != 0 {
        let hit = TLS_THEME.with(|cell| {
            let b = cell.borrow();
            if b.0 == g { b.1.as_ref().map(Arc::clone) } else { None }
        });
        if let Some(arc) = hit {
            return arc;
        }
    }
    let slot = global_slot();
    let (latest_gen, arc) = {
        let r = slot.read().unwrap_or_else(|e| e.into_inner());
        (r.0, Arc::clone(&r.1))
    };
    TLS_THEME.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() {
            *b = (latest_gen, Some(Arc::clone(&arc)));
        }
    });
    arc
}

/// Runs `f` with a shared reference to the current `ResolvedTheme`.
///
/// Drops the `RefCell` borrow before invoking `f`, making nested Win32 `SendMessage` / re-entrant
/// `WM_PAINT` calls safe against `BorrowMutError`.
pub fn with_resolved_theme<R>(f: impl FnOnce(&ResolvedTheme) -> R) -> R {
    let arc = current_resolved_theme();
    f(&arc)
}

/// Per-window generation tracker for invalidating GDI/D2D brushes when the theme changes.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct WindowThemeCache {
    generation: u64,
}

impl WindowThemeCache {
    /// Creates a new tracker initialized to generation `0` (stale until first `sync`).
    pub const fn new() -> Self {
        Self { generation: 0 }
    }

    /// Returns the last synchronized generation number.
    #[inline]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns `true` when the global theme generation differs from this window's cached generation.
    #[inline]
    pub fn is_stale(&self) -> bool {
        let cur = current_theme_generation();
        cur == 0 || self.generation != cur
    }

    /// Synchronizes with the latest theme generation. Returns `true` if the generation changed.
    pub fn sync(&mut self) -> bool {
        let _ = current_resolved_theme();
        let cur = current_theme_generation();
        if self.generation != cur {
            self.generation = cur;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{CornerMode, Style, UserOverrides, resolve};

    static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn make_theme(light: bool, corners: CornerMode) -> ResolvedTheme {
        let empty = UserOverrides::default();
        resolve(
            Style::Normal,
            &empty,
            &UserOverrides { light: Some(light), corners: Some(corners), ..Default::default() },
            true,
        )
    }

    #[test]
    fn publish_bumps_generation_refreshes_tls_and_syncs_window_cache() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut wc = WindowThemeCache::new();
        assert!(wc.is_stale());

        let g1 = publish_resolved_theme(make_theme(false, CornerMode::Round));
        assert!(g1 >= 1);
        assert_eq!(current_theme_generation(), g1);
        assert!(wc.is_stale());
        assert!(wc.sync());
        assert!(!wc.is_stale());
        assert_eq!(wc.generation(), g1);
        assert!(!wc.sync());
        assert!(!current_resolved_theme().light);

        let g2 = publish_resolved_theme(make_theme(true, CornerMode::Square));
        assert!(g2 > g1);
        assert!(wc.is_stale());
        assert!(current_resolved_theme().light);
        assert_eq!(current_resolved_theme().corners, CornerMode::Square);
        assert!(wc.sync());
        assert!(!wc.is_stale());
    }

    #[test]
    fn with_resolved_theme_is_reentrant_safe() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let g1 = publish_resolved_theme(make_theme(false, CornerMode::Round));
        let inner_gen = with_resolved_theme(|outer| {
            assert!(!outer.light);
            // Nested publish + read must not trigger RefCell BorrowMutError.
            let g2 = publish_resolved_theme(make_theme(true, CornerMode::Square));
            with_resolved_theme(|inner| {
                assert!(inner.light);
                g2
            })
        });
        assert!(inner_gen > g1);
    }
}
