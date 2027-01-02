//! Lightweight off-thread cached samplers for GPU, VRAM, network, disk and the sensors, so widget ticks never block.
use super::wide;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[path = "metrics/gpu.rs"]
mod gpu;
#[path = "metrics/hwinfo.rs"]
mod hwinfo;
#[path = "metrics/net.rs"]
mod net;
#[path = "metrics/thermal.rs"]
mod thermal;
pub(super) use gpu::{gpu_load, primary_gpu_name, vram_info, vram_load};
pub(super) use net::{disk_load, net_meta, net_rates, net_totals};
pub(super) use thermal::thermal_power;

const REFRESH_MS: u64 = 900;

fn spawn_refresh(busy: &'static AtomicBool, f: impl FnOnce() + Send + 'static) {
    if busy.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
        let _ = std::thread::Builder::new().name("mod-metrics".into()).spawn(move || {
            struct Reset(&'static AtomicBool);
            impl Drop for Reset {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::Release);
                }
            }
            let _reset = Reset(busy);
            f();
        });
    }
}

unsafe fn pdh_array(counter: usize) -> Vec<(String, f64)> {
    use windows_sys::Win32::System::Performance::*;
    let (mut size, mut count) = (0u32, 0u32);
    if PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut size, &mut count, null_mut()) != PDH_MORE_DATA || size == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u64; size as usize / 8 + 8];
    let buf_bytes = buf.len() * std::mem::size_of::<u64>();
    let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
    if PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
        return Vec::new();
    }
    let max_items = buf_bytes / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    let buf_start = buf.as_ptr() as usize;
    let buf_end = buf_start + buf_bytes;
    (0..(count as usize).min(max_items))
        .filter_map(|i| {
            let it = &*items.add(i);
            if it.szName.is_null() || (it.FmtValue.CStatus != 0 && it.FmtValue.CStatus != 1) {
                return None;
            }
            let name_addr = it.szName as usize;
            if name_addr < buf_start || name_addr >= buf_end {
                return None;
            }
            let max_u16 = (buf_end - name_addr) / 2;
            let n = (0..max_u16).take_while(|&n| *it.szName.add(n) != 0).count();
            Some((String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, n)), it.FmtValue.Anonymous.doubleValue))
        })
        .collect()
}

/// A performance query with the one counter `path`, primed for counters that compare two samples.
unsafe fn open_counter(path: &str) -> Option<(usize, usize)> {
    use windows_sys::Win32::System::Performance::*;
    let (mut q, mut c) = (null_mut(), null_mut());
    if PdhOpenQueryW(null(), 0, &mut q) != 0 {
        return None;
    }
    if PdhAddEnglishCounterW(q, wide(path).as_ptr(), 0, &mut c) != 0 {
        PdhCloseQuery(q);
        return None;
    }
    let _ = PdhCollectQueryData(q);
    Some((q as usize, c as usize))
}
