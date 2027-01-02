//! Async COM worker pool, visible-row / sort-scan queues, and `WM_MEDIA_META` drain for `media_props`.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, OnceLock, atomic::Ordering::Relaxed},
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::{
    cache::{CacheKey, MAX_CACHE, cache, get_or_read, norm},
    is_duration_media, is_media_file, is_video,
};

const MAX_QUEUE: usize = 256;

struct MetaAsk {
    era: u32,
    hwnd: isize,
    row: Option<usize>,
    path: PathBuf,
    size: u64,
    time: u64,
}

struct MetaQueue {
    asks: VecDeque<MetaAsk>,
    sort_asks: VecDeque<MetaAsk>,
    in_flight: HashSet<CacheKey>,
    last_era: u32,
}

struct WorkerState {
    q: Mutex<MetaQueue>,
    cv: Condvar,
}

struct ReadyItem {
    era: u32,
    row: Option<usize>,
    path: PathBuf,
    size: u64,
    time: u64,
    duration: Option<u64>,
}

struct ReadyInbox {
    items: Vec<ReadyItem>,
    wake_posted: bool,
}

static WORKER: OnceLock<WorkerState> = OnceLock::new();
static READY: Mutex<ReadyInbox> = Mutex::new(ReadyInbox { items: Vec::new(), wake_posted: false });

fn start_workers() -> &'static WorkerState {
    WORKER.get_or_init(|| WorkerState {
        q: Mutex::new(MetaQueue {
            asks: VecDeque::new(),
            sort_asks: VecDeque::new(),
            in_flight: HashSet::new(),
            last_era: 0,
        }),
        cv: Condvar::new(),
    })
}

fn ensure_threads_running() {
    static SPAWNED: OnceLock<()> = OnceLock::new();
    SPAWNED.get_or_init(|| {
        let ws = start_workers();
        for i in 0..2 {
            let _ = std::thread::Builder::new()
                .name(format!("media-props-{i}"))
                .spawn(move || unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    loop {
                        let ask = {
                            let mut g = ws.q.lock().unwrap_or_else(|e| e.into_inner());
                            loop {
                                let cur = crate::wm::LISTING.current();
                                g.sync_era(cur);
                                if let Some(a) = g.pop_next() { break a; }
                                g = ws.cv.wait(g).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        if !crate::wm::LISTING.is_live(ask.era) { continue; }
                        let meta = get_or_read(&ask.path, ask.size, ask.time);
                        let key = (norm(&ask.path), ask.size, ask.time);
                        ws.q.lock().unwrap_or_else(|e| e.into_inner()).in_flight.remove(&key);
                        if crate::wm::LISTING.is_live(ask.era) && ask.hwnd != 0 {
                            let post = {
                                let mut r = READY.lock().unwrap_or_else(|e| e.into_inner());
                                r.items.push(ReadyItem {
                                    era: ask.era,
                                    row: ask.row,
                                    path: ask.path,
                                    size: ask.size,
                                    time: ask.time,
                                    duration: meta.duration_100ns,
                                });
                                if !r.wake_posted { r.wake_posted = true; true } else { false }
                            };
                            if post {
                                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                                    ask.hwnd as _,
                                    crate::wm::WM_MEDIA_META,
                                    0,
                                    0,
                                );
                            }
                        }
                    }
                });
        }
    });
}

impl MetaQueue {
    fn sync_era(&mut self, era: u32) {
        if self.last_era != era {
            self.asks.retain(|a| a.era == era);
            self.sort_asks.retain(|a| a.era == era);
            self.in_flight.clear();
            self.last_era = era;
        }
    }

    fn pop_next(&mut self) -> Option<MetaAsk> {
        self.asks.pop_front().or_else(|| self.sort_asks.pop_front())
    }

    fn enqueue(&mut self, era: u32, ask: MetaAsk) -> bool {
        self.sync_era(era);
        let key = (norm(&ask.path), ask.size, ask.time);
        if !self.in_flight.insert(key) { return false; }
        if self.asks.len() >= MAX_QUEUE
            && let Some(evicted) = self.asks.pop_front() {
            self.in_flight.remove(&(norm(&evicted.path), evicted.size, evicted.time));
        }
        self.asks.push_back(ask);
        true
    }

    fn enqueue_sort(&mut self, era: u32, ask: MetaAsk) -> bool {
        self.sync_era(era);
        if self.sort_asks.len() >= MAX_CACHE { return false; }
        let key = (norm(&ask.path), ask.size, ask.time);
        if !self.in_flight.insert(key) { return false; }
        self.sort_asks.push_back(ask);
        true
    }
}

fn eligible_for_sort_col(col: usize, path: &Path) -> bool {
    match col {
        6 | 9 => is_duration_media(path),
        7 => is_media_file(path),
        8 => is_video(path),
        _ => false,
    }
}

/// Queues async `IPropertyStore` loading for a visible Details row if not already cached or in flight.
pub(crate) fn request_async(hwnd: isize, row: usize, path: PathBuf, size: u64, time: u64) {
    if hwnd == 0 || !is_media_file(&path) { return; }
    let key = (norm(&path), size, time);
    if cache().lock().unwrap_or_else(|e| e.into_inner()).map.contains_key(&key) { return; }
    ensure_threads_running();
    let ws = start_workers();
    let era = crate::wm::LISTING.current();
    let mut g = ws.q.lock().unwrap_or_else(|e| e.into_inner());
    if g.enqueue(era, MetaAsk { era, hwnd, row: Some(row), path, size, time }) {
        ws.cv.notify_one();
    }
}

/// Ensures media metadata is cached or queued for every eligible row in the active folder when sorting
/// by Length (6), Dimensions (7), Frame rate (8), or Total bitrate (9).
pub(crate) fn ensure_for_sort(h: windows_sys::Win32::Foundation::HWND) {
    let col = crate::SORT_COL.load(Relaxed);
    if crate::desk() || crate::ui::searching() || !matches!(col, 6..=9) { return; }
    let dir = crate::cur_dir();
    if dir.as_os_str().is_empty()
        || crate::no_folder(&dir)
        || crate::zipx::split_zip(&dir).is_some()
        || crate::sh::is_portable(&dir)
        || dir.to_string_lossy().starts_with(r"\\")
    {
        return;
    }
    let mut missing: Vec<(PathBuf, u64, u64)> = Vec::new();
    let mut filled_any = false;
    crate::ST.with_borrow_mut(|st| {
        if st.dir != dir { return; }
        let c = cache().lock().unwrap_or_else(|e| e.into_inner());
        for r in st.rows.iter_mut().chain(st.hidden.iter_mut().flatten()) {
            if r.hdr || r.dir || r.size == crate::SIZE_UNKNOWN || r.avail == crate::availability::ONLINE {
                continue;
            }
            let path = crate::exact::row_path(&dir, &r.name);
            if !eligible_for_sort_col(col, &path) { continue; }
            let time = r.shown_time();
            let key = (norm(&path), r.size, time);
            if let Some(meta) = c.map.get(&key) {
                if col == 6 && r.duration != meta.duration_100ns && meta.duration_100ns.is_some() {
                    r.duration = meta.duration_100ns;
                    filled_any = true;
                }
            } else {
                missing.push((path, r.size, time));
            }
        }
    });
    if filled_any {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(h, crate::RESORT_TIMER, 120, None); }
    }
    if missing.is_empty() { return; }
    ensure_threads_running();
    let ws = start_workers();
    let era = crate::wm::LISTING.current();
    let mut queued = 0usize;
    let mut g = ws.q.lock().unwrap_or_else(|e| e.into_inner());
    for (path, size, time) in missing {
        if g.enqueue_sort(era, MetaAsk { era, hwnd: h as isize, row: None, path, size, time }) {
            queued += 1;
        }
    }
    if queued > 0 { ws.cv.notify_all(); }
}

/// Drains finished metadata arrivals on `WM_MEDIA_META`, updates cached row durations, repaints visible rows,
/// and schedules a debounced re-sort when sorted by a media metadata column (`6..=9`).
pub(crate) unsafe fn drain(h: windows_sys::Win32::Foundation::HWND) {
    let items = {
        let mut r = READY.lock().unwrap_or_else(|e| e.into_inner());
        r.wake_posted = false;
        std::mem::take(&mut r.items)
    };
    if items.is_empty() { return; }
    let era = crate::wm::LISTING.current();
    let mut durations: HashMap<(String, u64, u64), u64> = HashMap::new();
    let mut redraw_rows: Vec<usize> = Vec::new();
    let mut any = false;
    for item in items {
        if item.era != era { continue; }
        any = true;
        if let Some(row) = item.row { redraw_rows.push(row); }
        if let Some(dur) = item.duration {
            durations.insert((norm(&item.path), item.size, item.time), dur);
        }
    }
    if !any { return; }
    let list = crate::ST.with_borrow_mut(|st| {
        if !durations.is_empty() {
            let dir = st.dir.clone();
            for r in st.rows.iter_mut().chain(st.hidden.iter_mut().flatten()) {
                if r.hdr || r.dir || r.duration.is_some() { continue; }
                let key = (norm(&crate::exact::row_path(&dir, &r.name)), r.size, r.shown_time());
                if let Some(&dur) = durations.get(&key) { r.duration = Some(dur); }
            }
        }
        st.list
    });
    if !list.is_null() {
        for row in redraw_rows {
            crate::put(list, crate::LVM_REDRAWITEMS, row, row as isize);
        }
    }
    crate::details::refresh();
    let col = crate::SORT_COL.load(Relaxed);
    if matches!(col, 6..=9) && !crate::desk() && !crate::ui::searching() {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(h, crate::RESORT_TIMER, 120, None); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_eviction_releases_in_flight_key_for_requeue() {
        let mut q = MetaQueue {
            asks: VecDeque::new(),
            sort_asks: VecDeque::new(),
            in_flight: HashSet::new(),
            last_era: 1,
        };
        let mk = |i: usize| MetaAsk {
            era: 1,
            hwnd: 1,
            row: Some(i),
            path: PathBuf::from(format!(r"C:\media\clip_{i}.mp4")),
            size: 100,
            time: 10,
        };
        for i in 0..=MAX_QUEUE {
            assert!(q.enqueue(1, mk(i)));
        }
        assert_eq!(q.asks.len(), MAX_QUEUE);
        assert_eq!(q.in_flight.len(), MAX_QUEUE);
        assert!(q.enqueue(1, mk(0)));
        assert!(!q.enqueue(1, mk(0)), "active queued item must remain deduplicated");
    }

    #[test]
    fn interactive_asks_preempt_sort_scan_and_era_change_clears_both() {
        let mut q = MetaQueue {
            asks: VecDeque::new(),
            sort_asks: VecDeque::new(),
            in_flight: HashSet::new(),
            last_era: 1,
        };
        assert!(q.enqueue_sort(1, MetaAsk {
            era: 1, hwnd: 1, row: None, path: PathBuf::from(r"C:\media\sort.mp4"), size: 1, time: 1,
        }));
        assert!(q.enqueue(1, MetaAsk {
            era: 1, hwnd: 1, row: Some(3), path: PathBuf::from(r"C:\media\vis.mp4"), size: 2, time: 2,
        }));
        assert_eq!(q.pop_next().unwrap().row, Some(3), "visible row must be served before sort scan");
        assert_eq!(q.pop_next().unwrap().row, None);
        assert!(q.enqueue_sort(1, MetaAsk {
            era: 1, hwnd: 1, row: None, path: PathBuf::from(r"C:\media\stale.mp4"), size: 3, time: 3,
        }));
        q.sync_era(2);
        assert!(q.pop_next().is_none() && q.in_flight.is_empty());
    }
}
