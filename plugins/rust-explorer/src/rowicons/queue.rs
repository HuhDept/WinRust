//! Worker queue and coalesced completion inbox for `rowicons` (#3040).

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};

/// One row's per-file icon resolved from disk.
pub(super) struct FoundRow {
    pub era: u32,
    pub epoch: u32,
    pub dir: PathBuf,
    pub i: usize,
    pub name: String,
    pub is_dir: bool,
    pub icon: i32,
}

/// Worker result queued into `ICON_INBOX`.
pub(super) enum Found {
    Row(FoundRow),
    ResetRow { era: u32, epoch: u32, dir: PathBuf, i: usize, name: String, is_dir: bool },
    Type { epoch: u32, key: String, icon: i32 },
    Overlay { era: u32, epoch: u32, generation: u64, dir: PathBuf, i: usize, name: String, path: PathBuf, index: i32 },
}

pub(super) enum Ask {
    Type { epoch: u32, hwnd: isize, key: String },
    Row { era: u32, epoch: u32, view_gen: u64, hwnd: isize, dir: PathBuf, i: usize, name: String, is_dir: bool, file_id: u64, hdd: bool },
    Overlay { era: u32, epoch: u32, generation: u64, hwnd: isize, dir: PathBuf, i: usize, name: String, path: PathBuf },
}

struct Stack {
    types: Vec<Ask>,
    rows: Vec<Ask>,
    overlays: Vec<Ask>,
}

pub(super) struct WorkQueue {
    inner: Mutex<Stack>,
    more: Condvar,
}

impl WorkQueue {
    pub(super) const fn new() -> Self {
        Self { inner: Mutex::new(Stack { types: Vec::new(), rows: Vec::new(), overlays: Vec::new() }), more: Condvar::new() }
    }

    pub(super) fn push(&self, a: Ask) {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match a { Ask::Type { .. } => s.types.push(a), Ask::Row { .. } => s.rows.push(a), Ask::Overlay { .. } => s.overlays.push(a) }
        self.more.notify_one();
    }

    pub(super) fn next(&self, now: impl Fn() -> u32, type_gen: impl Fn() -> u32) -> Ask {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let tg = type_gen();
            while let Some(a) = s.types.pop() {
                if matches!(a, Ask::Type { epoch, .. } if epoch == tg) { return a; }
            }
            let cur = now();
            s.rows.retain(|a| matches!(a, Ask::Row { era, epoch, .. } if *era == cur && *epoch == tg));
            if let Some(idx) = pick_row_index(&s.rows) {
                return s.rows.swap_remove(idx);
            }
            while let Some(a) = s.overlays.pop() {
                if matches!(a, Ask::Overlay { era, epoch, .. } if era == now() && epoch == type_gen()) { return a; }
            }
            s = self.more.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// Picks the next live row request: SSD keeps LIFO (last drawn first); HDD orders by ascending `FileId`/FRN
/// when available, falling back to deterministic row index.
fn pick_row_index(rows: &[Ask]) -> Option<usize> {
    if rows.is_empty() { return None; }
    if !rows.iter().any(|a| matches!(a, Ask::Row { hdd: true, .. })) {
        return Some(rows.len() - 1);
    }
    rows.iter().enumerate().min_by_key(|(_, a)| match a {
        Ask::Row { hdd: false, i, .. } => (0u8, 0u8, 0u64, *i),
        Ask::Row { hdd: true, file_id, i, .. } => (1u8, u8::from(*file_id == 0), *file_id, *i),
        Ask::Type { .. } => (0u8, 0u8, 0u64, 0),
        Ask::Overlay { .. } => (2u8, 0u8, 0u64, 0),
    }).map(|(idx, _)| idx)
}

struct IconInbox {
    items: VecDeque<Found>,
    wake_posted: bool,
}

static ICON_INBOX: Mutex<IconInbox> = Mutex::new(IconInbox { items: VecDeque::new(), wake_posted: false });

pub(crate) fn has_pending() -> bool {
    !ICON_INBOX.lock().unwrap_or_else(|e| e.into_inner()).items.is_empty()
}

fn on_wake_give_up(dead: bool) {
    if dead { clear_inbox(); } else { clear_wake_posted(); }
}

pub(super) fn enqueue_found(hwnd: isize, msg: u32, item: Found) {
    if hwnd == 0 { return; }
    let should_post = {
        let mut g = ICON_INBOX.lock().unwrap_or_else(|e| e.into_inner());
        g.items.push_back(item);
        if !g.wake_posted { g.wake_posted = true; true } else { false }
    };
    if should_post { crate::wm::wake_or_retry(hwnd, msg, has_pending, on_wake_give_up); }
}

pub(super) fn clear_wake_posted() {
    ICON_INBOX.lock().unwrap_or_else(|e| e.into_inner()).wake_posted = false;
}

pub(super) fn pop_found() -> Option<Found> {
    ICON_INBOX.lock().unwrap_or_else(|e| e.into_inner()).items.pop_front()
}

pub(super) fn finish_slice() -> bool {
    let mut g = ICON_INBOX.lock().unwrap_or_else(|e| e.into_inner());
    if g.items.is_empty() { g.wake_posted = false; false } else { true }
}

pub(crate) fn clear_inbox() {
    let mut g = ICON_INBOX.lock().unwrap_or_else(|e| e.into_inner());
    g.wake_posted = false;
    g.items.clear();
}

#[cfg(test)]
pub(super) fn push_test_found(item: Found) {
    ICON_INBOX.lock().unwrap_or_else(|e| e.into_inner()).items.push_back(item);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_ask(i: usize, file_id: u64, hdd: bool) -> Ask {
        Ask::Row { era: 1, epoch: 1, view_gen: 1, hwnd: 1, dir: PathBuf::new(), i, name: String::new(), is_dir: false, file_id, hdd }
    }

    #[test]
    fn hdd_row_icons_order_by_file_id_with_deterministic_fallback_and_ssd_precedes_hdd() {
        let q = WorkQueue::new();
        for a in [row_ask(4, 300, true), row_ask(2, 0, true), row_ask(1, 100, true), row_ask(3, 0, true), row_ask(9, 0, false)] {
            q.push(a);
        }
        q.push(Ask::Type { epoch: 1, hwnd: 1, key: ".txt".into() });
        assert!(matches!(q.next(|| 1, || 1), Ask::Type { .. }), "type lookups always run first");
        let got: Vec<usize> = (0..5).map(|_| match q.next(|| 1, || 1) {
            Ask::Row { i, .. } => i,
            _ => unreachable!(),
        }).collect();
        assert_eq!(got, [9, 1, 4, 2, 3]);
    }
}
