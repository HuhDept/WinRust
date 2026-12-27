//! Shared 1-slot FIFO RAII serializer for spinning-disk (HDD) background I/O.
//! Both thumbnail extraction (`sh/later.rs`) and per-file disk icon reads (`rowicons`) acquire this
//! permit only for paths on volumes with seek penalty, keyed by physical disk number (fallback: drive slot).
//! SSD/NVMe/network paths and memory/extension-only lookups never acquire a permit.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Identifies a spinning-disk queue: physical disk number when known, else drive-letter slot `0..26`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum HddKey {
    Disk(u32),
    Slot(usize),
}

static DISK_NUM_CACHE: [AtomicU32; 26] = [const { AtomicU32::new(u32::MAX) }; 26];

/// Clears cached drive-letter-to-physical-disk mappings (called from `jobs::clear_seek_cache` on `WM_DEVICECHANGE`).
pub(crate) fn clear_disk_num_cache() {
    for c in &DISK_NUM_CACHE {
        c.store(u32::MAX, Relaxed);
    }
}

/// Resolves the physical disk number behind `slot` (`0..26`) using access `0` (no admin required).
fn physical_disk_for_slot(slot: usize) -> Option<u32> {
    use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::{IO::DeviceIoControl, Ioctl::*}};
    if slot >= 26 { return None; }
    let cached = DISK_NUM_CACHE[slot].load(Relaxed);
    if cached != u32::MAX { return Some(cached); }
    let letter = (b'A' + slot as u8) as char;
    let dev: Vec<u16> = format!(r"\\.\{letter}:").encode_utf16().chain([0]).collect();
    let h = unsafe {
        CreateFileW(dev.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut())
    };
    if h == INVALID_HANDLE_VALUE { return None; }
    let mut d: STORAGE_DEVICE_NUMBER = unsafe { std::mem::zeroed() };
    let mut n = 0u32;
    let ok = unsafe {
        DeviceIoControl(h, IOCTL_STORAGE_GET_DEVICE_NUMBER, std::ptr::null(), 0, &mut d as *mut _ as _, size_of::<STORAGE_DEVICE_NUMBER>() as u32, &mut n, std::ptr::null_mut()) != 0
    };
    unsafe { CloseHandle(h) };
    if !ok { return None; }
    DISK_NUM_CACHE[slot].store(d.DeviceNumber, Relaxed);
    Some(d.DeviceNumber)
}

/// Returns the shared HDD serialization key for `path`, or `None` if `path` is not on a spinning disk.
pub(crate) fn hdd_key_for_path(path: &Path) -> Option<HddKey> {
    if !crate::jobs::seek_penalty(path) { return None; }
    let slot = crate::jobs::drive_slot(path)?;
    Some(physical_disk_for_slot(slot).map_or(HddKey::Slot(slot), HddKey::Disk))
}

/// 1-slot-per-key FIFO RAII serializer backed by per-key ticket queues (at most 26 drives).
/// FIFO ordering ensures dequeue order (viewport band + ascending FileId) is preserved at the disk.
pub(crate) struct HddSerializer {
    queues: Mutex<Vec<(HddKey, VecDeque<u64>)>>,
    next_ticket: AtomicU64,
    cv: Condvar,
}

/// RAII guard that releases its ticket for `HddKey` on drop (including early return or panic).
pub(crate) struct HddPermit<'a> {
    owner: &'a HddSerializer,
    key: HddKey,
    ticket: u64,
}

impl Drop for HddPermit<'_> {
    fn drop(&mut self) {
        self.owner.remove_ticket(self.key, self.ticket);
    }
}

impl HddSerializer {
    pub(crate) const fn new() -> Self {
        Self { queues: Mutex::new(Vec::new()), next_ticket: AtomicU64::new(1), cv: Condvar::new() }
    }

    fn remove_ticket(&self, key: HddKey, ticket: u64) {
        let mut qs = self.queues.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = qs.iter().position(|(k, _)| *k == key) {
            if let Some(idx) = qs[pos].1.iter().position(|&t| t == ticket) {
                qs[pos].1.remove(idx);
            }
            if qs[pos].1.is_empty() {
                qs.swap_remove(pos);
            }
        }
        self.cv.notify_all();
    }

    /// Blocks in FIFO order until `key` is at the head of its ticket queue, then returns an RAII permit.
    /// Callers MUST NOT hold any queue mutex while calling this.
    #[cfg(test)]
    pub(crate) fn acquire(&self, key: HddKey) -> HddPermit<'_> {
        self.acquire_until(key, || false).expect("non-cancellable acquire")
    }

    /// Waits in FIFO order for `key`, periodically checking `cancelled` so scrolled-away or stale-era
    /// workers withdraw their ticket cleanly instead of blocking behind a slow Shell call.
    pub(crate) fn acquire_until(&self, key: HddKey, mut cancelled: impl FnMut() -> bool) -> Option<HddPermit<'_>> {
        let ticket = self.next_ticket.fetch_add(1, Relaxed);
        let mut qs = self.queues.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, q)) = qs.iter_mut().find(|(k, _)| *k == key) {
            q.push_back(ticket);
        } else {
            let mut q = VecDeque::with_capacity(4);
            q.push_back(ticket);
            qs.push((key, q));
        }
        loop {
            let is_head = qs.iter().find(|(k, _)| *k == key).is_some_and(|(_, q)| q.front() == Some(&ticket));
            if is_head {
                return Some(HddPermit { owner: self, key, ticket });
            }
            if cancelled() {
                drop(qs);
                self.remove_ticket(key, ticket);
                return None;
            }
            let (guard, _) = self.cv.wait_timeout(qs, Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner());
            qs = guard;
        }
    }
}

pub(crate) static HDD_IO: HddSerializer = HddSerializer::new();

/// Acquires the shared 1-slot FIFO HDD permit for `path` if it resides on a spinning disk.
pub(crate) fn acquire_for_path(path: &Path) -> Option<HddPermit<'static>> {
    hdd_key_for_path(path).and_then(|key| HDD_IO.acquire_until(key, || false))
}

/// Acquires the shared 1-slot FIFO HDD permit for `path`, cancelling wait if `cancelled()` becomes true.
/// Returns `Ok(None)` for SSD/NVMe paths, `Ok(Some(permit))` when acquired, or `Err(())` if cancelled while waiting.
pub(crate) fn acquire_for_path_until(path: &Path, cancelled: impl FnMut() -> bool) -> Result<Option<HddPermit<'static>>, ()> {
    let Some(key) = hdd_key_for_path(path) else { return Ok(None); };
    HDD_IO.acquire_until(key, cancelled).map(Some).ok_or(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[test]
    fn same_hdd_key_serializes_fifo_while_ssd_and_other_disk_run_in_parallel() {
        let ser = HddSerializer::new();
        let active_hdd0 = AtomicUsize::new(0);
        let peak_hdd0 = AtomicUsize::new(0);
        let entered_hdd0 = AtomicBool::new(false);
        let ssd_finished_while_hdd_busy = AtomicBool::new(false);
        let other_hdd_finished_while_hdd0_busy = AtomicBool::new(false);

        std::thread::scope(|s| {
            let t1 = s.spawn(|| {
                let _p = ser.acquire(HddKey::Disk(0));
                let cur = active_hdd0.fetch_add(1, Ordering::SeqCst) + 1;
                peak_hdd0.fetch_max(cur, Ordering::SeqCst);
                entered_hdd0.store(true, Ordering::Release);
                std::thread::sleep(Duration::from_millis(60));
                active_hdd0.fetch_sub(1, Ordering::SeqCst);
            });
            while !entered_hdd0.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            let t2 = s.spawn(|| {
                let _p = ser.acquire(HddKey::Disk(0));
                let cur = active_hdd0.fetch_add(1, Ordering::SeqCst) + 1;
                peak_hdd0.fetch_max(cur, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(10));
                active_hdd0.fetch_sub(1, Ordering::SeqCst);
            });
            let t_ssd = s.spawn(|| {
                if active_hdd0.load(Ordering::SeqCst) == 1 {
                    ssd_finished_while_hdd_busy.store(true, Ordering::Release);
                }
            });
            let t_other_disk = s.spawn(|| {
                let _p = ser.acquire(HddKey::Disk(1));
                if active_hdd0.load(Ordering::SeqCst) == 1 {
                    other_hdd_finished_while_hdd0_busy.store(true, Ordering::Release);
                }
            });
            t_ssd.join().unwrap();
            t_other_disk.join().unwrap();
            t1.join().unwrap();
            t2.join().unwrap();
        });

        assert_eq!(peak_hdd0.load(Ordering::SeqCst), 1);
        assert!(ssd_finished_while_hdd_busy.load(Ordering::Acquire));
        assert!(other_hdd_finished_while_hdd0_busy.load(Ordering::Acquire));
    }

    #[test]
    fn acquire_until_cancels_cleanly_while_another_worker_holds_permit() {
        let ser = HddSerializer::new();
        let cancel = AtomicBool::new(false);
        let holder = ser.acquire(HddKey::Slot(2));
        std::thread::scope(|s| {
            let t = s.spawn(|| {
                ser.acquire_until(HddKey::Slot(2), || cancel.load(Ordering::Acquire)).is_some()
            });
            std::thread::sleep(Duration::from_millis(20));
            cancel.store(true, Ordering::Release);
            assert!(!t.join().unwrap(), "cancelled waiter must withdraw its ticket and return None");
        });
        drop(holder);
        assert!(ser.queues.lock().unwrap().is_empty());
    }

    #[test]
    fn permit_releases_cleanly_after_drop_or_unwind() {
        let ser = HddSerializer::new();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _p = ser.acquire(HddKey::Slot(3));
            panic!("simulated worker failure");
        }));
        assert!(res.is_err());
        let _next = ser.acquire(HddKey::Slot(3));
        assert_eq!(ser.queues.lock().unwrap().len(), 1);
    }
}
