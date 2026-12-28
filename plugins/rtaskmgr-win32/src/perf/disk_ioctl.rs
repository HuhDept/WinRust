//! Differential physical-disk telemetry via `IOCTL_DISK_PERFORMANCE` (no elevation required)
//! with clean fallback to PDH when counters are disabled (e.g. Windows Server without `EnableCounterForIoctl`).
use std::{collections::HashMap, mem::size_of, ptr::null_mut};
use winapi::um::{
    fileapi::{CreateFileW, OPEN_EXISTING},
    handleapi::{CloseHandle, INVALID_HANDLE_VALUE},
    ioapiset::DeviceIoControl,
    winnt::{FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, HANDLE},
};
use super::wide;

/// `CTL_CODE(IOCTL_DISK_BASE=0x07, 0x08, METHOD_BUFFERED=0, FILE_ANY_ACCESS=0)`.
const IOCTL_DISK_PERFORMANCE: u32 = 0x0007_0020;
/// 100 ns ticks per second (`KeQuerySystemTime`).
const TICKS_PER_SEC: f64 = 10_000_000.0;
/// Discard deltas longer than 60 s (sleep/hibernate or NTP clock jump).
pub(crate) const MAX_DT_TICKS: i64 = 600_000_000;

/// Win32 `DISK_PERFORMANCE` (`winioctl.h`), 88 bytes including 4-byte trailing padding.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct DiskPerformanceRaw {
    pub bytes_read: i64,
    pub bytes_written: i64,
    pub read_time: i64,
    pub write_time: i64,
    pub idle_time: i64,
    pub read_count: u32,
    pub write_count: u32,
    pub queue_depth: u32,
    pub split_count: u32,
    pub query_time: i64,
    pub storage_device_number: u32,
    pub storage_manager_name: [u16; 8],
}

/// Computed per-tick metrics from two consecutive `DISK_PERFORMANCE` snapshots.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct DiskDelta {
    pub rd_bps: f64,
    pub wr_bps: f64,
    pub avg_sec_per_transfer: f64,
    pub avg_queue_length: f64,
    pub idle_pct: f32,
    pub active_pct: f32,
    pub split_io_per_sec: f64,
    pub transfers: u64,
}

/// Real saturation state of a physical disk combining latency, queue depth, and RAM↔HDD paging correlation.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum DiskSaturation {
    #[default]
    Normal,
    Saturated,
    PagingThrash,
}

/// Pure RAM↔HDD paging thrash detector: `pages_per_sec > 5.0 && avg_transfer_sec * pages_per_sec > 0.1`.
pub fn is_paging_thrashing(avg_transfer_sec: f64, pages_per_sec: f64) -> bool {
    avg_transfer_sec.is_finite()
        && pages_per_sec.is_finite()
        && avg_transfer_sec >= 0.0
        && pages_per_sec > 5.0
        && (avg_transfer_sec * pages_per_sec) > 0.1
}

/// Classifies per-disk real saturation. Requires this disk to host a pagefile, have real activity, AND
/// system memory pressure (`mem_pct >= 80%`) before attributing system-wide `Pages/sec` to RAM↔disk
/// paging thrash, avoiding false positives on idle or non-pagefile secondary drives.
pub fn classify_saturation(active_pct: f32, ms: f32, queue_len: f32, pages_per_sec: f64, mem_pct: f32, has_pagefile: bool) -> DiskSaturation {
    let avg_sec = (ms as f64) / 1000.0;
    let disk_busy = active_pct > 15.0 || queue_len >= 0.25;
    if has_pagefile && mem_pct >= 80.0 && disk_busy && is_paging_thrashing(avg_sec, pages_per_sec) {
        DiskSaturation::PagingThrash
    } else if queue_len >= 2.0 || (active_pct > 80.0 && ms > 50.0) {
        DiskSaturation::Saturated
    } else {
        DiskSaturation::Normal
    }
}

/// Pure differential calculation between `prev` and `cur` `DISK_PERFORMANCE` snapshots.
/// Returns `None` on invalid/jumped `QueryTime` or when all three time counters (`ReadTime`,
/// `WriteTime`, `IdleTime`) show zero delta (Windows Server without `EnableCounterForIoctl`).
pub fn compute_delta(prev: &DiskPerformanceRaw, cur: &DiskPerformanceRaw) -> Option<DiskDelta> {
    let dt_ticks = cur.query_time.checked_sub(prev.query_time)?;
    if dt_ticks <= 0 || dt_ticks > MAX_DT_TICKS {
        return None;
    }
    let d_read_time = cur.read_time.saturating_sub(prev.read_time).max(0);
    let d_write_time = cur.write_time.saturating_sub(prev.write_time).max(0);
    let d_idle_ticks = cur.idle_time.saturating_sub(prev.idle_time).max(0);
    // Exact Server fallback: only when ALL THREE time deltas are simultaneously zero.
    if d_read_time == 0 && d_write_time == 0 && d_idle_ticks == 0 {
        return None;
    }
    let dt_f = dt_ticks as f64;
    let dt_secs = dt_f / TICKS_PER_SEC;
    let d_reads = cur.read_count.saturating_sub(prev.read_count);
    let d_writes = cur.write_count.saturating_sub(prev.write_count);
    let d_splits = cur.split_count.saturating_sub(prev.split_count);
    let transfers = u64::from(d_reads) + u64::from(d_writes);
    let d_io_ticks = d_read_time.saturating_add(d_write_time);
    let avg_sec_per_transfer = if transfers > 0 {
        (d_io_ticks as f64 / TICKS_PER_SEC) / transfers as f64
    } else {
        0.0
    };
    // Queue length legitimately exceeds 1.0 under concurrent/deep I/O queues.
    let avg_queue_length = (d_io_ticks as f64 / dt_f).max(0.0);
    let idle_pct = (d_idle_ticks as f64 / dt_f * 100.0).clamp(0.0, 100.0) as f32;
    let active_pct = (100.0 - idle_pct).clamp(0.0, 100.0);
    let d_rd_bytes = cur.bytes_read.saturating_sub(prev.bytes_read).max(0) as f64;
    let d_wr_bytes = cur.bytes_written.saturating_sub(prev.bytes_written).max(0) as f64;
    Some(DiskDelta {
        rd_bps: d_rd_bytes / dt_secs,
        wr_bps: d_wr_bytes / dt_secs,
        avg_sec_per_transfer,
        avg_queue_length,
        idle_pct,
        active_pct,
        split_io_per_sec: d_splits as f64 / dt_secs,
        transfers,
    })
}

/// RAII handle guard so `PhysicalDrive{n}` is closed immediately after each query (never blocks USB safe removal).
struct DeviceHandle(HANDLE);

impl Drop for DeviceHandle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Queries `IOCTL_DISK_PERFORMANCE` for `\\.\PhysicalDrive{number}` with zero desired access.
/// Kept separate from `hw::disk::open_device` so every poll uses `FILE_SHARE_DELETE` and a short-lived RAII guard
/// that never blocks USB safe removal.
fn query_raw(number: u32) -> Option<DiskPerformanceRaw> {
    let path = wide(&format!(r"\\.\PhysicalDrive{number}"));
    let h = unsafe {
        CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null_mut(), OPEN_EXISTING, 0, null_mut())
    };
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let _guard = DeviceHandle(h);
    let mut raw = DiskPerformanceRaw::default();
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_DISK_PERFORMANCE,
            null_mut(),
            0,
            (&mut raw as *mut DiskPerformanceRaw).cast(),
            size_of::<DiskPerformanceRaw>() as u32,
            &mut returned,
            null_mut(),
        )
    };
    (ok != 0 && returned as usize >= size_of::<DiskPerformanceRaw>()).then_some(raw)
}

/// Stateful per-disk differential sampler for `IOCTL_DISK_PERFORMANCE`.
#[derive(Default)]
pub struct DiskIoctlSampler {
    prev: HashMap<u32, DiskPerformanceRaw>,
}

impl DiskIoctlSampler {
    /// Updates baseline for `number` and returns `Some(DiskDelta)` from the second valid sample onward.
    pub fn sample_disk(&mut self, number: u32) -> Option<DiskDelta> {
        let cur = query_raw(number)?;
        self.push_raw(number, cur)
    }

    /// Pure state transition for unit tests and live sampling.
    pub(crate) fn push_raw(&mut self, number: u32, cur: DiskPerformanceRaw) -> Option<DiskDelta> {
        let prev = self.prev.insert(number, cur)?;
        compute_delta(&prev, &cur)
    }

    /// Drops baselines of disks that disappeared so a hot-plugged drive with the same number starts clean.
    pub fn retain_disks(&mut self, live: &[u32]) {
        self.prev.retain(|num, _| live.contains(num));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    fn snap(q_secs: i64, rd_t: i64, wr_t: i64, idle_t: i64, rc: u32, wc: u32, sc: u32, rb: i64, wb: i64) -> DiskPerformanceRaw {
        DiskPerformanceRaw {
            bytes_read: rb,
            bytes_written: wb,
            read_time: rd_t,
            write_time: wr_t,
            idle_time: idle_t,
            read_count: rc,
            write_count: wc,
            queue_depth: 0,
            split_count: sc,
            query_time: q_secs * 10_000_000,
            storage_device_number: 0,
            storage_manager_name: [0; 8],
        }
    }

    #[test]
    fn disk_performance_raw_matches_win32_layout() {
        assert_eq!(size_of::<DiskPerformanceRaw>(), 88);
        assert_eq!(offset_of!(DiskPerformanceRaw, bytes_read), 0);
        assert_eq!(offset_of!(DiskPerformanceRaw, bytes_written), 8);
        assert_eq!(offset_of!(DiskPerformanceRaw, read_time), 16);
        assert_eq!(offset_of!(DiskPerformanceRaw, write_time), 24);
        assert_eq!(offset_of!(DiskPerformanceRaw, idle_time), 32);
        assert_eq!(offset_of!(DiskPerformanceRaw, read_count), 40);
        assert_eq!(offset_of!(DiskPerformanceRaw, write_count), 44);
        assert_eq!(offset_of!(DiskPerformanceRaw, queue_depth), 48);
        assert_eq!(offset_of!(DiskPerformanceRaw, split_count), 52);
        assert_eq!(offset_of!(DiskPerformanceRaw, query_time), 56);
        assert_eq!(offset_of!(DiskPerformanceRaw, storage_device_number), 64);
        assert_eq!(offset_of!(DiskPerformanceRaw, storage_manager_name), 68);
    }

    #[test]
    fn differential_formulas_compute_latency_queue_idle_and_splits() {
        // 1 s window: 2.5 s cumulative IO time (queue depth = 2.5), 0.2 s idle (80% active),
        // 50 reads + 50 writes = 100 transfers -> 25 ms/transfer, 12 split IO/s, 10 MB/s rd, 4 MB/s wr.
        let p = snap(100, 1_000_000, 2_000_000, 5_000_000, 10, 20, 5, 1_000, 2_000);
        let c = snap(101, 16_000_000, 12_000_000, 7_000_000, 60, 70, 17, 1_000 + 10_000_000, 2_000 + 4_000_000);
        let d = compute_delta(&p, &c).expect("valid delta");
        assert!((d.avg_sec_per_transfer - 0.025).abs() < 1e-9, "avg={}", d.avg_sec_per_transfer);
        assert!((d.avg_queue_length - 2.5).abs() < 1e-9, "q={}", d.avg_queue_length);
        assert!((d.idle_pct - 20.0).abs() < 1e-4, "idle={}", d.idle_pct);
        assert!((d.active_pct - 80.0).abs() < 1e-4, "active={}", d.active_pct);
        assert!((d.split_io_per_sec - 12.0).abs() < 1e-9, "split={}", d.split_io_per_sec);
        assert!((d.rd_bps - 10_000_000.0).abs() < 1e-3);
        assert!((d.wr_bps - 4_000_000.0).abs() < 1e-3);
        assert_eq!(d.transfers, 100);
    }

    #[test]
    fn counter_reset_saturates_to_zero_and_u64_transfer_sum_avoids_overflow() {
        // Counter reset (cur < prev) saturates to 0 instead of spiking to ~4.29e9.
        let p = snap(10, 0, 0, 0, 500, 600, 70, 0, 0);
        let c = snap(11, 3_000_000, 0, 7_000_000, 5, 10, 4, 0, 0);
        let d = compute_delta(&p, &c).expect("reset delta");
        assert_eq!(d.transfers, 0);
        assert_eq!(d.split_io_per_sec, 0.0);

        // Both d_reads and d_writes near u32::MAX must sum in u64 without wrapping.
        let p2 = snap(10, 0, 0, 0, 0, 0, 0, 0, 0);
        let c2 = snap(11, 10_000_000, 10_000_000, 0, u32::MAX, u32::MAX, 0, 0, 0);
        let d2 = compute_delta(&p2, &c2).expect("u64 transfer sum");
        assert_eq!(d2.transfers, (u32::MAX as u64) * 2);
        assert!(d2.avg_sec_per_transfer.is_finite() && d2.avg_sec_per_transfer > 0.0);
    }

    #[test]
    fn server_fallback_only_when_all_three_time_deltas_are_zero() {
        let base = snap(10, 500, 600, 700, 1, 2, 3, 0, 0);
        // Case 1: EnableCounterForIoctl disabled (all 3 time deltas == 0, dt > 0) -> None (fallback to PDH).
        let disabled = snap(11, 500, 600, 700, 1, 2, 3, 0, 0);
        assert!(compute_delta(&base, &disabled).is_none());

        // Case 2: 100% busy disk (d_idle == 0, d_read + d_write > 0) -> valid Some, NOT fallback.
        let busy = snap(11, 500 + 15_000_000, 600, 700, 11, 2, 3, 0, 0);
        let db = compute_delta(&base, &busy).expect("100% busy must not fallback");
        assert_eq!(db.idle_pct, 0.0);
        assert_eq!(db.active_pct, 100.0);
        assert!((db.avg_queue_length - 1.5).abs() < 1e-9);

        // Case 3: 100% idle disk (d_read + d_write == 0, d_idle > 0) -> valid Some, NOT fallback.
        let idle = snap(11, 500, 600, 700 + 10_500_000, 1, 2, 3, 0, 0); // slight overshoot clamped to 100%
        let di = compute_delta(&base, &idle).expect("100% idle must not fallback");
        assert_eq!(di.idle_pct, 100.0);
        assert_eq!(di.active_pct, 0.0);
        assert_eq!(di.avg_sec_per_transfer, 0.0);
        assert_eq!(di.avg_queue_length, 0.0);
    }

    #[test]
    fn first_sample_and_clock_jumps_return_none_and_update_baseline() {
        let mut s = DiskIoctlSampler::default();
        // First sample stores baseline and returns None.
        assert!(s.push_raw(0, snap(100, 0, 0, 0, 0, 0, 0, 0, 0)).is_none());
        // Clock jump > 60s returns None and updates baseline to t=200.
        assert!(s.push_raw(0, snap(200, 50_000_000, 0, 50_000_000, 10, 0, 0, 0, 0)).is_none());
        // Next sample 1s after t=200 computes clean delta from t=200.
        let d = s.push_raw(0, snap(201, 52_000_000, 0, 58_000_000, 20, 0, 0, 0, 0)).expect("delta after jump");
        assert_eq!(d.transfers, 10);
        assert!((d.idle_pct - 80.0).abs() < 1e-4);
        // Backwards/zero dt returns None.
        assert!(s.push_raw(0, snap(201, 52_000_000, 0, 58_000_000, 20, 0, 0, 0, 0)).is_none());
        assert!(s.push_raw(0, snap(190, 52_000_000, 0, 58_000_000, 20, 0, 0, 0, 0)).is_none());
    }

    #[test]
    fn paging_thrash_and_saturation_boundaries() {
        // Exact formula edges: pages_per_sec > 5.0 && avg_transfer_sec * pages_per_sec > 0.1
        assert!(!is_paging_thrashing(0.05, 5.0));       // pages == 5.0 -> false
        assert!(is_paging_thrashing(0.05, 5.1));        // 0.05 * 5.1 = 0.255 > 0.1 -> true
        assert!(!is_paging_thrashing(0.01, 10.0));      // 0.01 * 10.0 = 0.1 (not > 0.1) -> false
        assert!(is_paging_thrashing(0.011, 10.0));      // 0.11 > 0.1 -> true
        assert!(!is_paging_thrashing(f64::NAN, 20.0));
        assert!(!is_paging_thrashing(0.05, f64::INFINITY));
        assert!(!is_paging_thrashing(-0.05, 20.0));

        // Idle secondary drive must NOT be marked PagingThrash even under high RAM pressure and Pages/sec.
        assert_eq!(classify_saturation(5.0, 25.0, 0.05, 50.0, 90.0, true), DiskSaturation::Normal);
        // Busy non-pagefile drive (e.g. second HDD loading a game) must NOT be marked PagingThrash.
        assert_eq!(classify_saturation(40.0, 25.0, 0.5, 50.0, 90.0, false), DiskSaturation::Normal);
        // Normal app/game load from HDD (plenty of free RAM, mem_pct < 80%) must NOT be marked PagingThrash.
        assert_eq!(classify_saturation(40.0, 25.0, 0.5, 50.0, 55.0, true), DiskSaturation::Normal);
        // Busy pagefile drive with high memory pressure and paging correlation -> PagingThrash.
        assert_eq!(classify_saturation(40.0, 25.0, 0.5, 50.0, 85.0, true), DiskSaturation::PagingThrash);
        // High queue depth without paging -> Saturated.
        assert_eq!(classify_saturation(90.0, 15.0, 2.5, 0.0, 50.0, true), DiskSaturation::Saturated);
        // High latency + high active without paging -> Saturated.
        assert_eq!(classify_saturation(85.0, 60.0, 1.0, 0.0, 50.0, true), DiskSaturation::Saturated);
    }

    #[test]
    fn retain_disks_resets_baseline_for_removed_and_readded_disk() {
        let mut s = DiskIoctlSampler::default();
        assert!(s.push_raw(1, snap(10, 0, 0, 0, 0, 0, 0, 0, 0)).is_none());
        assert!(s.push_raw(1, snap(11, 2_000_000, 0, 8_000_000, 5, 0, 0, 0, 0)).is_some());
        s.retain_disks(&[0]); // disk 1 unplugged
        // Re-plugged disk 1 must start from a fresh baseline (first sample returns None).
        assert!(s.push_raw(1, snap(12, 0, 0, 0, 0, 0, 0, 0, 0)).is_none());
    }
}
