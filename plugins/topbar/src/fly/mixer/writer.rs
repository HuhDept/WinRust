//! Coalesced background Core Audio writer for per-app volume drags and mute toggles.
//!
//! Keeps COM endpoint enumeration and `ISimpleAudioVolume` calls off the flyout UI thread and
//! caches the active app's `ISimpleAudioVolume` handles for the duration of a drag.

use std::ptr::null;
use std::sync::{Condvar, Mutex, OnceLock};
use windows::Win32::{
    Media::Audio::ISimpleAudioVolume,
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum PendingOp {
    Volume { id: u32, pids: Vec<u32>, vol: i32, muted: bool },
    Mute { id: u32, pids: Vec<u32>, muted: bool },
}

#[derive(Default)]
struct WriteQueue {
    op: Option<PendingOp>,
    clear_cache: bool,
}

impl WriteQueue {
    fn push_volume(&mut self, id: u32, pids: Vec<u32>, vol: i32, muted: bool) {
        self.op = Some(PendingOp::Volume { id, pids, vol: vol.clamp(0, 100), muted });
        self.clear_cache = false;
    }

    fn push_mute(&mut self, id: u32, pids: Vec<u32>, muted: bool) {
        self.op = Some(PendingOp::Mute { id, pids, muted });
        self.clear_cache = false;
    }

    fn request_clear(&mut self) {
        self.clear_cache = true;
    }

    fn take(&mut self) -> Option<(Option<PendingOp>, bool)> {
        if self.op.is_none() && !self.clear_cache {
            return None;
        }
        let op = self.op.take();
        let clear = if op.is_none() {
            std::mem::take(&mut self.clear_cache)
        } else {
            false
        };
        Some((op, clear))
    }
}

struct CachedHandles {
    id: u32,
    pids: Vec<u32>,
    vols: Vec<ISimpleAudioVolume>,
    last_mute: Option<bool>,
}

static WRITER: OnceLock<(Mutex<WriteQueue>, Condvar)> = OnceLock::new();

fn worker() -> &'static (Mutex<WriteQueue>, Condvar) {
    WRITER.get_or_init(|| {
        let pair = (Mutex::new(WriteQueue::default()), Condvar::new());
        crate::shared::spawn(|| {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let (lock, cvar) = WRITER.get().unwrap();
            let mut cache: Option<CachedHandles> = None;
            loop {
                let (op, clear) = {
                    let mut q = lock.lock().unwrap();
                    loop {
                        if let Some(work) = q.take() {
                            break work;
                        }
                        q = cvar.wait(q).unwrap();
                    }
                };
                if let Some(op) = op {
                    apply_op(&mut cache, op);
                }
                if clear {
                    cache = None;
                }
            }
        });
        pair
    })
}

fn ensure_cache<'a>(cache: &'a mut Option<CachedHandles>, id: u32, pids: &[u32]) -> &'a mut CachedHandles {
    let reuse = cache.as_ref().is_some_and(|c| c.id == id && c.pids == pids && !c.vols.is_empty());
    if !reuse {
        let vols = super::audio::app_volumes(pids);
        *cache = Some(CachedHandles { id, pids: pids.to_vec(), vols, last_mute: None });
    }
    cache.as_mut().unwrap()
}

fn apply_op(cache: &mut Option<CachedHandles>, op: PendingOp) {
    match op {
        PendingOp::Volume { id, pids, vol, muted } => {
            let entry = ensure_cache(cache, id, &pids);
            let level = vol as f32 / 100.0;
            let update_mute = entry.last_mute != Some(muted);
            let mut ok = !entry.vols.is_empty();
            for a in &entry.vols {
                unsafe {
                    if a.SetMasterVolume(level, null()).is_err() {
                        ok = false;
                    }
                    if update_mute && a.SetMute(muted, null()).is_err() {
                        ok = false;
                    }
                }
            }
            if ok {
                entry.last_mute = Some(muted);
            } else {
                *cache = None;
            }
        }
        PendingOp::Mute { id, pids, muted } => {
            let entry = ensure_cache(cache, id, &pids);
            let mut ok = !entry.vols.is_empty();
            for a in &entry.vols {
                unsafe {
                    if a.SetMute(muted, null()).is_err() {
                        ok = false;
                    }
                }
            }
            if ok {
                entry.last_mute = Some(muted);
            } else {
                *cache = None;
            }
        }
    }
}

pub(super) fn set_volume(id: u32, pids: Vec<u32>, vol: i32, muted: bool) {
    let (lock, cvar) = worker();
    lock.lock().unwrap().push_volume(id, pids, vol, muted);
    cvar.notify_one();
}

pub(super) fn set_mute(id: u32, pids: Vec<u32>, muted: bool) {
    let (lock, cvar) = worker();
    lock.lock().unwrap().push_mute(id, pids, muted);
    cvar.notify_one();
}

pub(super) fn release_cache() {
    if let Some((lock, cvar)) = WRITER.get() {
        lock.lock().unwrap().request_clear();
        cvar.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_volume_updates_coalesce_to_latest_value() {
        let mut q = WriteQueue::default();
        q.push_volume(10, vec![10, 11], 25, false);
        q.push_volume(10, vec![10, 11], 60, false);
        q.push_volume(10, vec![10, 11], 0, true);
        assert_eq!(q.take(), Some((Some(PendingOp::Volume { id: 10, pids: vec![10, 11], vol: 0, muted: true }), false)));
        assert_eq!(q.take(), None);
    }

    #[test]
    fn clear_cache_runs_after_pending_final_write() {
        let mut q = WriteQueue::default();
        q.push_volume(7, vec![7], 42, false);
        q.request_clear();
        assert_eq!(q.take(), Some((Some(PendingOp::Volume { id: 7, pids: vec![7], vol: 42, muted: false }), false)));
        assert_eq!(q.take(), Some((None, true)));
        assert_eq!(q.take(), None);
    }
}
