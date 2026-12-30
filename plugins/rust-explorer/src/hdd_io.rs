//! Shared 1-slot RAII serializer for spinning-disk (HDD) background I/O.
//! Both thumbnail extraction (`sh/later.rs`) and per-file disk icon reads (`rowicons`) acquire this
//! permit only for paths on volumes with seek penalty, keyed by physical disk number (fallback: drive slot).
//! SSD/NVMe/network paths and memory/extension-only lookups never acquire a permit.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};

/// Identifies a spinning-disk queue: physical disk number when known, else drive-letter slot `0..26`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum HddKey {
    Disk(u32),
    Slot(usize),
}

static DISK_NUM_CACHE: [AtomicU32; 26] = [const { AtomicU32::new(u32::MAX) }; 26];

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

/// 1-slot-per-key RAII serializer backed by a small active list + Condvar (at most 26 drives).
pub(crate) struct HddSerializer {
    active: Mutex<Vec<HddKey>>,
    cv: Condvar,
}

/// RAII guard that releases its `HddKey` on drop (including early return or panic).
pub(crate) struct HddPermit<'a> {
    owner: &'a HddSerializer,
    key: HddKey,
}

impl Drop for HddPermit<'_> {
    fn drop(&mut self) {
        let mut active = self.owner.active.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = active.iter().position(|&k| k == self.key) {
            active.swap_remove(pos);
        }
        self.owner.cv.notify_all();
    }
}

impl HddSerializer {
    pub(crate) const fn new() -> Self {
        Self { active: Mutex::new(Vec::new()), cv: Condvar::new() }
    }

    /// Blocks until no other worker holds a permit for `key`, then returns an RAII permit.
    /// Callers MUST NOT hold any queue mutex while calling this.
    pub(crate) fn acquire(&self, key: HddKey) -> HddPermit<'_> {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        while active.contains(&key) {
            active = self.cv.wait(active).unwrap_or_else(|e| e.into_inner());
        }
        active.push(key);
        HddPermit { owner: self, key }
    }
}

pub(crate) static HDD_IO: HddSerializer = HddSerializer::new();

/// Acquires the shared 1-slot HDD permit for `path` if it resides on a spinning disk; returns `None` immediately for SSD/NVMe.
pub(crate) fn acquire_for_path(path: &Path) -> Option<HddPermit<'static>> {
    hdd_key_for_path(path).map(|key| HDD_IO.acquire(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn same_hdd_key_serializes_while_ssd_and_other_disk_run_in_parallel() {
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
                // SSD path acquires no permit and must complete while Disk(0) is busy.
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

        assert_eq!(peak_hdd0.load(Ordering::SeqCst), 1, "at most one worker may hold a given HDD disk permit");
        assert!(ssd_finished_while_hdd_busy.load(Ordering::Acquire), "SSD work must never wait for HDD");
        assert!(other_hdd_finished_while_hdd0_busy.load(Ordering::Acquire), "a separate HDD must not block on Disk(0)");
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
        assert_eq!(ser.active.lock().unwrap().len(), 1);
    }
}
