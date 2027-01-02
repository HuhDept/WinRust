//! Network speed and traffic, and how busy the disks are.
use super::*;

fn read_octets() -> (u64, u64, String, i64) {
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
    let mut t: *mut MIB_IF_TABLE2 = null_mut();
    let (mut rx, mut tx) = (0u64, 0u64);
    let mut best_name = String::new();
    let mut best_link = 0u64;
    let mut best_traffic = 0u64;
    unsafe {
        if GetIfTable2(&mut t) != 0 || t.is_null() {
            return (0, 0, String::new(), 0);
        }
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        for r in rows.iter().filter(|r| r.OperStatus == 1 && r.InterfaceAndOperStatusFlags._bitfield & 1 != 0) {
            rx += r.InOctets;
            tx += r.OutOctets;
            let tot = r.InOctets.saturating_add(r.OutOctets);
            let link = r.ReceiveLinkSpeed.max(r.TransmitLinkSpeed);
            if tot > best_traffic || (best_name.is_empty() && link > 0) {
                best_traffic = tot;
                best_link = link;
                let end = r.Alias.iter().position(|&c| c == 0).unwrap_or(r.Alias.len());
                best_name = String::from_utf16_lossy(&r.Alias[..end]).trim().to_string();
            }
        }
        FreeMibTable(t as _);
    }
    (rx, tx, best_name, (best_link / 1_000_000) as i64)
}

struct NetCache {
    at: Instant,
    start_rx: u64,
    start_tx: u64,
    rx: u64,
    tx: u64,
    down: i64,
    up: i64,
    adapter: String,
    link_mbps: i64,
}

static NET_CACHE: Mutex<Option<NetCache>> = Mutex::new(None);

pub(crate) fn net_rates() -> (i64, i64) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    let (cur, stale) = {
        let g = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref() {
            Some(c) => ((c.down, c.up), c.at.elapsed() >= Duration::from_millis(REFRESH_MS)),
            None => ((0, 0), true),
        }
    };
    if stale {
        spawn_refresh(&BUSY, || {
            let (rx, tx, adapter, link_mbps) = read_octets();
            let now = Instant::now();
            let mut g = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            let (start_rx, start_tx, down, up) = match g.as_ref() {
                Some(prev) if now > prev.at => {
                    let dt = (now - prev.at).as_secs_f64();
                    let rate = |a: u64, b: u64| ((a.saturating_sub(b) as f64 / dt).round() as i64).max(0);
                    (prev.start_rx, prev.start_tx, rate(rx, prev.rx), rate(tx, prev.tx))
                }
                Some(prev) => (prev.start_rx, prev.start_tx, prev.down, prev.up),
                None => (rx, tx, 0, 0),
            };
            *g = Some(NetCache { at: now, start_rx, start_tx, rx, tx, down, up, adapter, link_mbps });
        });
    }
    cur
}

pub(crate) fn net_totals() -> (i64, i64) {
    let _ = net_rates();
    let g = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_ref() {
        Some(c) => (c.rx.saturating_sub(c.start_rx) as i64, c.tx.saturating_sub(c.start_tx) as i64),
        None => (0, 0),
    }
}

pub(crate) fn net_meta() -> (String, i64) {
    let _ = net_rates();
    let g = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_ref() {
        Some(c) => (c.adapter.clone(), c.link_mbps),
        None => (String::new(), 0),
    }
}

fn disk_sample() -> i64 {
    use windows_sys::Win32::System::Performance::*;
    static QUERY: OnceLock<Option<(usize, usize)>> = OnceLock::new();
    let &Some((query, counter)) = QUERY.get_or_init(|| unsafe { open_counter(r"\PhysicalDisk(_Total)\% Disk Time") }) else {
        return -1;
    };
    unsafe {
        if PdhCollectQueryData(query as _) != 0 {
            return -1;
        }
        let mut val: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
        if PdhGetFormattedCounterValue(counter as _, PDH_FMT_DOUBLE, null_mut(), &mut val) != 0 {
            return -1;
        }
        let v = val.Anonymous.doubleValue;
        if !v.is_finite() { -1 } else { v.clamp(0.0, 100.0).round() as i64 }
    }
}

pub(crate) fn disk_load() -> i64 {
    static CACHE: Mutex<Option<(Instant, i64)>> = Mutex::new(None);
    static BUSY: AtomicBool = AtomicBool::new(false);
    let cur = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let stale = cur.is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(REFRESH_MS));
    if stale {
        spawn_refresh(&BUSY, || {
            let v = disk_sample();
            *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
        });
    }
    cur.map_or(0, |(_, v)| v)
}
