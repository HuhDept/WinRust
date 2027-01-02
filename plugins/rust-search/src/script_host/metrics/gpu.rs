//! GPU load and video memory, from the performance counters and DXGI.
use super::*;

const REAL_VRAM_MIN: u64 = 256 * 1024 * 1024;

#[derive(Clone)]
struct AdapterMem {
    luid: (u32, i32),
    name: String,
    dedicated: u64,
    shared: u64,
}

fn busiest_engine(items: impl Iterator<Item = (String, f64)>) -> i64 {
    let mut sum = HashMap::new();
    for (name, v) in items {
        if !v.is_finite() || v < 0.0 {
            continue;
        }
        let engine = name.find("luid_").map_or(name.as_str(), |i| &name[i..]).to_string();
        *sum.entry(engine).or_insert(0.0) += v;
    }
    sum.into_values().fold(0.0, f64::max).clamp(0.0, 100.0).round() as i64
}

fn gpu_sample() -> i64 {
    use windows_sys::Win32::System::Performance::*;
    static QUERY: OnceLock<Option<(usize, usize)>> = OnceLock::new();
    let &Some((query, counter)) = QUERY.get_or_init(|| unsafe { open_counter(r"\GPU Engine(*)\Utilization Percentage") }) else {
        return -1;
    };
    unsafe {
        if PdhCollectQueryData(query as _) != 0 {
            return -1;
        }
        busiest_engine(pdh_array(counter).into_iter())
    }
}

pub(crate) fn gpu_load() -> i64 {
    static CACHE: Mutex<Option<(Instant, i64)>> = Mutex::new(None);
    static BUSY: AtomicBool = AtomicBool::new(false);
    let cur = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let stale = cur.is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(REFRESH_MS));
    if stale {
        spawn_refresh(&BUSY, || {
            let v = gpu_sample();
            *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
        });
    }
    cur.map_or(0, |(_, v)| v)
}

fn dxgi_adapters() -> Vec<AdapterMem> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_REMOTE, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return Vec::new() };
    let skip_flags = DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 | DXGI_ADAPTER_FLAG_REMOTE.0 as u32;
    let mut out = Vec::new();
    for i in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        let Ok(d) = (unsafe { adapter.GetDesc1() }) else { continue };
        if d.Flags & skip_flags != 0 {
            continue;
        }
        let luid = (d.AdapterLuid.LowPart, d.AdapterLuid.HighPart);
        if out.iter().any(|a: &AdapterMem| a.luid == luid) {
            continue;
        }
        let end = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
        let name = String::from_utf16_lossy(&d.Description[..end]).trim().to_string();
        out.push(AdapterMem { luid, name, dedicated: d.DedicatedVideoMemory as u64, shared: d.SharedSystemMemory as u64 });
    }
    out
}

fn cached_adapters() -> Vec<AdapterMem> {
    static CACHE: Mutex<Vec<AdapterMem>> = Mutex::new(Vec::new());
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_empty() {
        *guard = dxgi_adapters();
    }
    guard.clone()
}

fn parse_luid(name: &str) -> Option<(u32, i32)> {
    let rest = name.split("luid_").nth(1)?;
    let mut it = rest.split('_');
    fn strip_hex(s: &str) -> Option<&str> {
        s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
    }
    let high = u32::from_str_radix(strip_hex(it.next()?)?, 16).ok()?;
    let low = u32::from_str_radix(strip_hex(it.next()?)?, 16).ok()?;
    Some((low, high as i32))
}

fn luid_bytes(items: impl IntoIterator<Item = (String, f64)>) -> HashMap<(u32, i32), u64> {
    let mut out = HashMap::new();
    for (name, v) in items {
        if !v.is_finite() || v <= 0.0 {
            continue;
        }
        if let Some(luid) = parse_luid(&name) {
            let entry = out.entry(luid).or_insert(0u64);
            *entry = entry.saturating_add(v.round() as u64);
        }
    }
    out
}

fn pct(used: u64, total: u64) -> i64 {
    if total == 0 {
        return 0;
    }
    ((used as u128 * 100 + total as u128 / 2) / total as u128).min(100) as i64
}

fn vram_sample_info() -> (i64, i64, i64) {
    use windows_sys::Win32::System::Performance::*;
    static QUERY: OnceLock<Option<(usize, usize, Option<usize>)>> = OnceLock::new();
    let &Some((query, ded_c, shr_c)) = QUERY.get_or_init(|| unsafe {
        let (mut q, mut ded, mut shr) = (null_mut(), null_mut(), null_mut());
        let ded_path = wide(r"\GPU Adapter Memory(*)\Dedicated Usage");
        let shr_path = wide(r"\GPU Adapter Memory(*)\Shared Usage");
        if PdhOpenQueryW(null(), 0, &mut q) != 0 {
            return None;
        }
        if PdhAddEnglishCounterW(q, ded_path.as_ptr(), 0, &mut ded) != 0 {
            PdhCloseQuery(q);
            return None;
        }
        let shr_opt = (PdhAddEnglishCounterW(q, shr_path.as_ptr(), 0, &mut shr) == 0).then_some(shr as usize);
        Some((q as usize, ded as usize, shr_opt))
    }) else {
        return (-1, 0, 0);
    };
    let adapters = cached_adapters();
    if adapters.is_empty() {
        return (-1, 0, 0);
    }
    unsafe {
        if PdhCollectQueryData(query as _) != 0 {
            return (-1, 0, 0);
        }
        let ded = luid_bytes(pdh_array(ded_c));
        let max_ded = adapters.iter().map(|a| a.dedicated).max().unwrap_or(0);
        if max_ded >= REAL_VRAM_MIN {
            let min_ded = max_ded / 2;
            adapters
                .iter()
                .filter(|a| a.dedicated >= min_ded)
                .map(|a| {
                    let used = ded.get(&a.luid).copied().unwrap_or(0);
                    (pct(used, a.dedicated), (used / 1_048_576) as i64, (a.dedicated / 1_048_576) as i64)
                })
                .max_by_key(|x| x.0)
                .unwrap_or((0, 0, 0))
        } else {
            let shr = shr_c.map(|c| luid_bytes(pdh_array(c))).unwrap_or_default();
            adapters
                .iter()
                .filter(|a| a.shared > 0)
                .map(|a| {
                    let used = shr.get(&a.luid).copied().unwrap_or(0);
                    (pct(used, a.shared), (used / 1_048_576) as i64, (a.shared / 1_048_576) as i64)
                })
                .max_by_key(|x| x.0)
                .unwrap_or((0, 0, 0))
        }
    }
}

pub(crate) fn vram_info() -> (i64, i64, i64) {
    static CACHE: Mutex<Option<(Instant, (i64, i64, i64))>> = Mutex::new(None);
    static BUSY: AtomicBool = AtomicBool::new(false);
    let cur = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let stale = cur.is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(REFRESH_MS));
    if stale {
        spawn_refresh(&BUSY, || {
            let v = vram_sample_info();
            *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
        });
    }
    cur.map_or((0, 0, 0), |(_, v)| v)
}

pub(crate) fn vram_load() -> i64 {
    vram_info().0
}

pub(crate) fn primary_gpu_name() -> String {
    let adapters = cached_adapters();
    adapters
        .into_iter()
        .max_by_key(|a| (a.dedicated, a.shared))
        .map(|a| a.name)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_luid_and_sums_busiest_engine() {
        assert_eq!(parse_luid("pid_123_luid_0x00000000_0x0001234A_phys_0_eng_0_engtype_3D"), Some((0x0001234A, 0)));
        assert_eq!(parse_luid("bad_name"), None);
        let load = busiest_engine(
            vec![
                ("pid_1_luid_0x0_0x1_eng_0_engtype_3D".into(), 22.4),
                ("pid_2_luid_0x0_0x1_eng_0_engtype_3D".into(), 31.6),
                ("pid_3_luid_0x0_0x1_eng_1_engtype_Copy".into(), 12.0),
                ("pid_4_nan".into(), f64::NAN),
            ]
            .into_iter(),
        );
        assert_eq!(load, 54);
        let mem = luid_bytes(vec![
            ("luid_0x0_0x00010000_phys_0".into(), 1024.0),
            ("luid_0x0_0x00010000_phys_0".into(), 2048.0),
            ("luid_0x0_0x00010000_phys_0".into(), -5.0),
        ]);
        assert_eq!(mem.get(&(0x00010000, 0)), Some(&3072));
        assert_eq!(pct(512, 1024), 50);
        assert_eq!(pct(2048, 1024), 100);
        assert_eq!(pct(10, 0), 0);
    }
}
