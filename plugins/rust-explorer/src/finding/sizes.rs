pub(crate) mod smart;
mod session;
use session::sizes;
pub(crate) use session::{fill_known_sizes, forget_sizes, remember_size};

use super::*;
use super::local::{Listed, scan_dir, scan_entries, walkable, wide_path};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, OnceLock, atomic::{AtomicU32, AtomicU64, Ordering::{AcqRel, Acquire}}};
use std::time::{Duration, Instant};

// Navigating or closing an Explorer test window cancels all walks in this process.
// Serialize those tests with the live NTFS tests, which also share a volume journal.
#[cfg(test)]
pub(crate) static SIZE_TEST: Mutex<()> = Mutex::new(());

static DIRSIZE_GEN: AtomicU32 = AtomicU32::new(0);

pub(crate) fn dir_size_era() -> u32 { DIRSIZE_GEN.load(Relaxed) }

pub(crate) fn cancel_dir_sizes() {
    DIRSIZE_GEN.fetch_add(1, Relaxed);
    smart::clear_previews();
}

pub(crate) const SKIP_NOTICE_TIMER: usize = 23;
const SKIP_NOTICE_MS: u32 = 5000;

fn report_size_skip(era: u32, name: &str, time: u64, capped: bool, hw: usize) {
    if dir_size_era() != era { return; }
    let posted = inflight().lock().ok().is_some_and(|mut st| st.report_skip(era, name, time, capped));
    if posted && hw != 0 { unsafe { PostMessageW(hw as HWND, wm::WM_SIZE_SKIPPED, 0, 0); } }
}

pub(crate) fn size_skip_notice() -> bool {
    let era = dir_size_era();
    inflight().lock().ok().is_some_and(|st| st.era == era && st.notice_active())
}

pub(crate) fn size_skip_shown(h: HWND) {
    let era = dir_size_era();
    let first = inflight().lock().ok().is_some_and(|mut st| st.show_notice(era, Instant::now()));
    if first && !h.is_null() {
        unsafe {
            SetTimer(h, SKIP_NOTICE_TIMER, SKIP_NOTICE_MS, None);
            ui::status_dirty(h);
        }
    }
}

fn handle_skip_timer(h: HWND, now: Instant) {
    let era = dir_size_era();
    let action = inflight().lock().ok().map_or(SkipTimer::Stop, |mut st| st.on_timer(era, now));
    if h.is_null() { return; }
    unsafe {
        match action {
            SkipTimer::Stop => { KillTimer(h, SKIP_NOTICE_TIMER); }
            SkipTimer::Wait(delay) => {
                let ms = delay.as_millis().clamp(1, u128::from(u32::MAX)) as u32;
                SetTimer(h, SKIP_NOTICE_TIMER, ms, None);
            }
            SkipTimer::Expired => {
                KillTimer(h, SKIP_NOTICE_TIMER);
                ui::status_dirty(h);
            }
        }
    }
}

pub(crate) fn size_skip_expired(h: HWND) { handle_skip_timer(h, Instant::now()); }

pub(crate) fn size_skip_text() -> Option<String> {
    size_skip_notice().then(|| t!("Размеры папок пропущены на этом жёстком диске (HDD), чтобы не замедлять работу",
        "Folder sizes were skipped on this HDD to avoid slow seeks",
        ar: "تم تخطي أحجام المجلدات على محرك الأقراص الصلبة (HDD) لتجنب البحث البطيء",
        ja: "遅いシークを避けるため、この HDD ではフォルダーのサイズをスキップしました",
        pt: "Tamanhos das pastas ignorados neste HDD para evitar buscas lentas",
        zh: "为避免缓慢寻道，已跳过此 HDD 上的文件夹大小",
        cs: "Velikosti složek byly na tomto HDD přeskočeny, aby se předešlo pomalému hledání",
        es: "Se omitieron los tamaños de las carpetas en este HDD para evitar búsquedas lentas",
        de: "Ordnergrößen wurden auf dieser Festplatte (HDD) übersprungen, um langsame Suchzugriffe zu vermeiden",
        fr: "La taille des dossiers a été ignorée sur ce disque dur (HDD) pour éviter des recherches lentes",
        tr: "Yavaş aramaları önlemek için bu HDD'de klasör boyutları atlandı",
        tw: "為避免緩慢搜尋，已略過此 HDD 上的資料夾大小",
        ko: "느린 탐색을 피하기 위해 이 HDD에서 폴더 크기를 건너뛰었습니다",
        uk: "Розміри тек пропущено на цьому жорсткому диску (HDD), щоб уникнути повільних пошуків",
        pl: "Rozmiary folderów pominięto na tym dysku HDD, aby uniknąć powolnych wyszukiwań").to_string())
}

pub(crate) const AUTO_SIZE_MAX_DIRS: usize = 5_000;
pub(super) const MAX_QUEUED_CHUNKS: usize = 128;

#[cfg(test)]
thread_local! {
    static TEST_SIZE_STRATEGY: std::cell::Cell<Option<(bool, bool)>> = const { std::cell::Cell::new(None) };
}

fn smart_folder_sizes_enabled() -> bool {
    #[cfg(test)]
    if let Some((smart, _)) = TEST_SIZE_STRATEGY.with(|c| c.get()) { return smart; }
    smart::enabled()
}

pub(crate) fn everything_sizes_enabled() -> bool {
    #[cfg(test)]
    if let Some((_, index)) = TEST_SIZE_STRATEGY.with(|c| c.get()) { return index; }
    winrust_common::reg::get_dword(r"HKCU\Software\WinRust\Enhancements", "IndexSizes") == Some(1)
}

pub(crate) fn should_auto_calc_folder_sizes(
    auto_on: bool,
    thumbs: bool,
    minimized: bool,
    searching: bool,
    can_calc: bool,
    drive_root: bool,
    indexed: bool,
) -> bool {
    auto_on && !thumbs && !minimized && !searching && can_calc && (!drive_root || indexed)
}

pub(super) fn dir_count_within_limit(seen: &AtomicUsize, added: usize, max_dirs: Option<usize>) -> bool {
    let Some(max) = max_dirs else { return true };
    seen.fetch_add(added, Relaxed).saturating_add(added) <= max
}

pub(super) fn can_spill(pending_len: usize, idle: usize, queued_chunks: usize) -> bool {
    pending_len >= SPILL && idle > 0 && queued_chunks < MAX_QUEUED_CHUNKS
}

struct Work { time: u64, capped: bool, running: bool, request: u32 }
enum SkipTimer { Stop, Wait(Duration), Expired }
#[derive(Default)]
struct InFlight { era: u32, active: HashMap<String, Work>, next_request: u32, current_request: u32, notice_request: u32, notice_deadline: Option<Instant> }

impl InFlight {
    fn sync_era(&mut self, era: u32) {
        if self.era != era {
            self.era = era;
            self.active.clear();
            self.current_request = 0;
            self.notice_request = 0;
            self.notice_deadline = None;
        }
    }

    fn begin_explicit(&mut self, era: u32) -> (u32, bool) {
        self.sync_era(era);
        let had_notice = self.notice_active();
        self.next_request = self.next_request.wrapping_add(1);
        if self.next_request == 0 { self.next_request = 1; }
        self.current_request = self.next_request;
        self.notice_request = 0;
        self.notice_deadline = None;
        (self.current_request, had_notice)
    }

    fn claim_or_bind(&mut self, era: u32, name: &str, time: u64, capped: bool, request: u32) -> bool {
        self.sync_era(era);
        if let Some(w) = self.active.get_mut(name) && w.time == time && (w.capped == capped || !w.capped) {
            if request != 0 { w.request = request; }
            return false;
        }
        self.active.insert(name.to_owned(), Work { time, capped, running: true, request });
        true
    }

    fn report_skip(&mut self, era: u32, name: &str, time: u64, capped: bool) -> bool {
        if self.era != era { return false; }
        let Some(w) = self.active.get(name) else { return false };
        if w.time != time || w.capped != capped || w.request == 0 || w.request != self.current_request { return false; }
        if self.notice_request == w.request { return false; }
        self.notice_request = w.request;
        self.notice_deadline = None;
        true
    }

    fn show_notice(&mut self, era: u32, now: Instant) -> bool {
        if self.era != era || !self.notice_active() || self.notice_deadline.is_some() { return false; }
        self.notice_deadline = Some(now + Duration::from_millis(SKIP_NOTICE_MS as u64));
        true
    }

    fn on_timer(&mut self, era: u32, now: Instant) -> SkipTimer {
        if self.era != era || !self.notice_active() { return SkipTimer::Stop; }
        let Some(deadline) = self.notice_deadline else { return SkipTimer::Stop; };
        if now < deadline { return SkipTimer::Wait(deadline.duration_since(now)); }
        self.clear_notice();
        SkipTimer::Expired
    }

    fn notice_active(&self) -> bool {
        self.notice_request != 0 && self.notice_request == self.current_request
    }

    fn clear_notice(&mut self) {
        self.notice_request = 0;
        self.notice_deadline = None;
    }
}

fn inflight() -> &'static Mutex<InFlight> {
    static ACTIVE: OnceLock<Mutex<InFlight>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(InFlight::default()))
}

#[cfg(test)]
pub(super) fn claim_inflight(era: u32, name: &str, time: u64, capped: bool) -> bool {
    inflight().lock().map_or(true, |mut st| st.claim_or_bind(era, name, time, capped, 0))
}

pub(super) fn clear_inflight(era: u32, name: &str, time: u64, capped: bool) {
    let Ok(mut st) = inflight().lock() else { return };
    if st.era == era && st.active.get(name).is_some_and(|w| w.time == time && w.capped == capped) {
        st.active.remove(name);
    }
}

/// A capped scan that gave up remains blocked until F5. A live one gets
/// another pass if an edit arrived before it finished.
pub(crate) fn folder_size_running(era: u32, name: &str, time: u64) -> bool {
    inflight().try_lock().map_or(true, |s| s.era == era && s.active.get(name).is_some_and(|w| w.running && w.time == time))
}

pub(super) struct Flight { pub(super) era: u32, pub(super) name: String, pub(super) time: u64, pub(super) capped: bool }

impl Drop for Flight {
    fn drop(&mut self) {
        if !self.capped { clear_inflight(self.era, &self.name, self.time, false); }
        else if let Ok(mut s) = inflight().lock() && s.era == self.era
            && let Some(w) = s.active.get_mut(&self.name) && w.time == self.time && w.capped { w.running = false; }
    }
}

/// One folder row being counted: bytes found so far and how many walkers are still busy with a part of it.
struct Agg {
    flight: Flight,
    hw: usize,
    total: AtomicU64,
    remaining: AtomicUsize,
    dirs_seen: AtomicUsize,
    max_dirs: Option<usize>,
    aborted: AtomicBool,
}

/// The jobs of the folder-size walkers: one folder row to start, or a bundle of directories a busy walker handed over.
enum Job {
    Root { flight: Flight, hw: usize, dir: Arc<PathBuf>, max_dirs: Option<usize>, use_index: bool },
    Chunk { agg: Arc<Agg>, dirs: Vec<Vec<u16>> },
}

struct WorkQueue { roots: VecDeque<Job>, chunks: VecDeque<Job>, idle: usize }

struct Pool { q: Mutex<WorkQueue>, cv: Condvar }

/// A walker with this many directories in hand hands half of them to a free walker: one huge folder (Windows, WinSxS,
/// Program Files) is shared by all four, while a small folder finishes in one go.
pub(super) const SPILL: usize = 24;

/// True when `dir` is a local folder where folder size walks make sense.
pub(crate) fn can_calc_folder_sizes(dir: &Path) -> bool {
    !desk() && !no_folder(dir) && !sh::is_portable(&dir.to_path_buf())
        && !dir.to_string_lossy().starts_with(r"\\") && zipx::split_zip(dir).is_none()
}

/// Fills the Size column of `items` `(name, time)` in `dir` with the selected strategy.
/// `max_dirs` caps auto-walks so huge trees bail out blank instead of saturating disk I/O.
/// The default walks with FindFirstFileEx (no MFT, no cache); a spinning HDD is skipped so walking folders does
/// not saturate mechanical disks with recursive seeks.
pub(crate) fn folder_sizes(h: HWND, dir: PathBuf, items: Vec<(String, u64)>, max_dirs: Option<usize>, explicit: bool) {
    // a running copy or delete job is using the disks: do not add folder-size walks on top of it
    if items.is_empty() || !can_calc_folder_sizes(&dir) { return; }
    // Recheck the actual queued directory and strategy, even if the view or setting changed.
    let index_only = !allow_walk(&dir, max_dirs.is_some());
    if smart_folder_sizes_enabled() {
        if index_only { return; }
        return smart::schedule(h, dir, items, max_dirs);
    }
    let use_index = everything_sizes_enabled();
    if index_only && !use_index { return; }
    if jobs::busy() { return; }
    static DIRSIZE_POOL: OnceLock<Arc<Pool>> = OnceLock::new();
    let pool = DIRSIZE_POOL.get_or_init(|| {
        let pool = Arc::new(Pool { q: Mutex::new(WorkQueue { roots: VecDeque::new(), chunks: VecDeque::new(), idle: 0 }), cv: Condvar::new() });
        for _ in 0..4 {
            let pool = pool.clone();
            std::thread::spawn(move || {
                use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
                unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
                loop {
                    let job = {
                        let Ok(mut q) = pool.q.lock() else { break };
                        loop {
                            if let Some(job) = q.chunks.pop_front().or_else(|| q.roots.pop_front()) {
                                break job;
                            }
                            q.idle += 1;
                            q = match pool.cv.wait(q) { Ok(g) => g, Err(_) => return };
                            q.idle = q.idle.saturating_sub(1);
                        }
                    };
                    let mut budget = 32;
                    match job {
                        Job::Root { flight, hw, dir, max_dirs, use_index } => {
                            if dir_size_era() != flight.era { continue; }
                            let folder = dir.join(&flight.name);
                            if use_index {
                                if !walkable(&folder) { continue; }
                                if let Some(size) = lookup_size(&folder) {
                                    if dir_size_era() != flight.era { continue; }
                                    post_size(flight.era, hw, &flight.name, flight.time, size);
                                    continue;
                                }
                            }
                            // An unavailable or incomplete index must never trigger a whole-drive walk.
                            if !allow_walk(&dir, flight.capped) { continue; }
                            // Probing the volume can block. Keep it off the UI thread and skip HDDs before stat-ing subfolders.
                            if jobs::seek_penalty(&dir) {
                                report_size_skip(flight.era, &flight.name, flight.time, flight.capped, hw);
                                continue;
                            }
                            if !use_index && !walkable(&folder) { continue; }
                            let era = flight.era;
                            let (bytes, subs) = match scan_dir(&wide_path(&folder), &mut budget, &|| dir_size_era() != era) {
                                Listed::Ok(bytes, subs) => (bytes, subs),
                                _ => continue,
                            };
                            let dirs_seen = AtomicUsize::new(1);
                            if !dir_count_within_limit(&dirs_seen, subs.len(), max_dirs) { continue; }
                            let agg = Arc::new(Agg { flight, hw, total: AtomicU64::new(bytes), remaining: AtomicUsize::new(1), dirs_seen, max_dirs, aborted: AtomicBool::new(false) });
                            walk(&pool, &agg, subs, &mut budget);
                        }
                        Job::Chunk { agg, dirs } => {
                            if dir_size_era() != agg.flight.era || agg.aborted.load(Acquire) { continue; }
                            walk(&pool, &agg, dirs, &mut budget);
                        }
                    }
                }
            });
        }
        pool
    });
    let dir = Arc::new(dir);
    let era = dir_size_era();
    let capped = max_dirs.is_some();
    let Ok(mut st) = inflight().lock() else { return };
    let (request, had_notice) = if explicit { st.begin_explicit(era) } else { (0, false) };
    let mut queued = Vec::new();
    for (name, time) in items {
        if st.claim_or_bind(era, &name, time, capped, request) {
            queued.push(Job::Root { flight: Flight { era, name, time, capped }, hw: h as usize, dir: dir.clone(), max_dirs, use_index });
        }
    }
    drop(st);
    if had_notice && !h.is_null() { unsafe { KillTimer(h, SKIP_NOTICE_TIMER); ui::status_dirty(h); } }
    if queued.is_empty() { return; }
    if let Ok(mut q) = pool.q.lock() {
        q.roots.extend(queued);
    }
    pool.cv.notify_all();
}

/// Walks the directories in `dirs` depth-first, spilling half only when another worker is idle and the chunk queue has room.
fn walk(pool: &Arc<Pool>, agg: &Arc<Agg>, mut dirs: Vec<Vec<u16>>, budget: &mut usize) {
    let stale = || dir_size_era() != agg.flight.era || agg.aborted.load(Acquire);
    let mut bytes = 0u64;
    while let Some(dir) = dirs.pop() {
        match scan_dir(&dir, budget, &stale) {
            Listed::Cancelled => return,
            Listed::Unreadable => {}
            Listed::Ok(n, subs) => {
                if !dir_count_within_limit(&agg.dirs_seen, subs.len(), agg.max_dirs) {
                    agg.aborted.store(true, std::sync::atomic::Ordering::Release);
                    return;
                }
                bytes = bytes.saturating_add(n);
                dirs.extend(subs);
                if dirs.len() >= SPILL {
                    let mut pushed = false;
                    if let Ok(mut q) = pool.q.lock() {
                        if can_spill(dirs.len(), q.idle, q.chunks.len()) {
                            let chunk: Vec<Vec<u16>> = dirs.drain(dirs.len() / 2..).collect();
                            agg.remaining.fetch_add(1, Relaxed);
                            q.chunks.push_back(Job::Chunk { agg: agg.clone(), dirs: chunk });
                            pushed = true;
                        }
                    }
                    if pushed { pool.cv.notify_one(); }
                }
            }
        }
    }
    if stale() { return; }
    agg.total.fetch_add(bytes, Relaxed);
    finish(agg);
}

fn finish(agg: &Agg) {
    if agg.remaining.fetch_sub(1, AcqRel) == 1 && !agg.aborted.load(Acquire) && dir_size_era() == agg.flight.era {
        post_size(agg.flight.era, agg.hw, &agg.flight.name, agg.flight.time, agg.total.load(Acquire));
    }
}

/// Hands a folder size to the UI thread (`WM_DIRSIZE`); the window frees the box. If the window is gone, free it here.
fn post_size(era: u32, hw: usize, name: &str, time: u64, bytes: u64) {
    // Completed automatic walks can be queued again for a descendant edit.
    clear_inflight(era, name, time, true);
    let _ = wm::DIRSIZE.post(hw as isize, (era, name.to_string(), time, bytes));
}

fn allow_walk(dir: &Path, automatic: bool) -> bool {
    !automatic || !is_drive_root(dir)
}

fn lookup_size(path: &std::path::Path) -> Option<u64> {
    let results = crate::everything::query(&format!("folder:wfn:\"{}\"", path.to_str()?), 1, true, 1)?;
    matching_size(path, results)
}

fn matching_size(path: &std::path::Path, results: crate::everything::Results) -> Option<u64> {
    if results.total != 1 || results.items.len() != 1 { return None; }
    let (found, size) = results.items.into_iter().next()?;
    if found != path { return None; }
    size
}

#[cfg(test)]
mod index_tests {
    use super::*;
    use std::{env, fs, time::Duration};
    #[test]
    fn automatic_root_index_misses_never_walk() {
        for root in [r"C:\", r"F:\"] {
            let dir = Path::new(root);
            assert!(!allow_walk(dir, true));
            assert!(allow_walk(dir, false));
            assert!(allow_walk(&dir.join("child"), true));
        }
    }

    #[test]
    fn port_index_rejects_missing_ambiguous_and_unrelated_results() {
        let path = std::path::Path::new(r"C:\target");
        let check = |total, found: &str, size| matching_size(path, crate::everything::Results {
            total, items: vec![(found.into(), size)],
        });
        assert_eq!(check(1, r"C:\target", Some(0)), Some(0));
        assert_eq!(check(1, r"C:\target", None), None);
        assert_eq!(check(2, r"C:\target", Some(11)), None);
        assert_eq!(check(1, r"C:\other", Some(11)), None);
    }
    #[test]
    #[ignore = "requires live Everything index"]
    fn port_live_index() {
        let root = env::temp_dir().join(format!("wr-index-тест {}", std::process::id()));
        let folder = root.join("child");
        let nested = folder.join("nested");
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(&nested).unwrap();
        let file = nested.join("new.txt");
        fs::write(&file, b"newest").unwrap();
        let old = folder.join("old.txt");
        fs::write(&old, b"old").unwrap();
        let time = std::time::SystemTime::now() - Duration::from_secs(3600);
        fs::File::options().write(true).open(&old).unwrap().set_modified(time - Duration::from_secs(100)).unwrap();
        fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
        let mut size = None;
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(300));
            size = lookup_size(&folder);
            if size == Some(9) { break; }
        }
        fs::remove_dir_all(root).unwrap();
        assert_eq!(size, Some(9));
    }
}

#[cfg(test)]
mod skip_tests {
    use super::*;
    use std::{env, fs, time::{Duration, Instant}};

    struct StrategyGuard;
    impl StrategyGuard {
        fn new(smart: bool, index: bool) -> Self {
            TEST_SIZE_STRATEGY.with(|c| c.set(Some((smart, index))));
            Self
        }
    }
    impl Drop for StrategyGuard {
        fn drop(&mut self) { TEST_SIZE_STRATEGY.with(|c| c.set(None)); }
    }

    struct ForcedHdd;
    impl ForcedHdd {
        fn new(p: &Path) -> Self {
            jobs::force_seek_penalty(Some(p));
            Self
        }
    }
    impl Drop for ForcedHdd {
        fn drop(&mut self) { jobs::force_seek_penalty(None); }
    }

    fn temp_case(tag: &str) -> PathBuf {
        for i in 0..1000 {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let p = env::temp_dir().join(format!("wr-explorer-{tag}-{}-{nanos}-{i}", std::process::id()));
            if fs::create_dir(&p).is_ok() { return p; }
        }
        panic!("could not create a unique temp test directory");
    }

    fn wait_until(mut f: impl FnMut() -> bool, deadline: Instant) -> bool {
        while !f() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        f()
    }

    #[test]
    fn explicit_seek_skip_reports_status_and_leaves_sizes_unknown() {
        let _guard = SIZE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let _strategy = StrategyGuard::new(false, false);
        let dir = temp_case("size-skip");
        fs::create_dir(dir.join("one")).unwrap();
        let _hdd = ForcedHdd::new(&dir);
        cancel_dir_sizes();
        let era = dir_size_era();
        ST.with_borrow_mut(|st| {
            st.dir = dir.clone();
            st.rows = vec![Row { avail: 0, display_date: None, name: "one".into(), dir: true, size: SIZE_UNKNOWN, time: 1, icon: 0, thumb: 0, hdr: false, grp: -1 }];
        });
        calc_dir_folder_sizes(ptr::null_mut(), true, None, true);
        let deadline = Instant::now() + Duration::from_secs(5);
        assert!(wait_until(size_skip_notice, deadline), "explicit HDD skip must report status");
        assert!(wait_until(|| !folder_size_running(era, "one", 1), deadline), "worker must finish");
        ST.with_borrow(|st| assert_eq!(st.rows[0].size, SIZE_UNKNOWN, "skip must not set a size"));
        size_skip_shown(ptr::null_mut());
        handle_skip_timer(ptr::null_mut(), Instant::now() + Duration::from_secs(6));
        assert!(!size_skip_notice(), "the brief notice must expire");
        assert!(size_skip_text().is_none());
        calc_dir_folder_sizes(ptr::null_mut(), true, None, true);
        let deadline = Instant::now() + Duration::from_secs(5);
        assert!(wait_until(size_skip_notice, deadline), "a fresh explicit request reports again");
        cancel_dir_sizes();
        assert!(!size_skip_notice(), "stale navigation must drop the status");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn automatic_and_sort_skips_do_not_report_status() {
        let _guard = SIZE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let _strategy = StrategyGuard::new(false, false);
        let dir = temp_case("size-skip-auto");
        fs::create_dir(dir.join("one")).unwrap();
        let _hdd = ForcedHdd::new(&dir);
        cancel_dir_sizes();
        let era = dir_size_era();
        ST.with_borrow_mut(|st| {
            st.dir = dir.clone();
            st.rows = vec![Row { avail: 0, display_date: None, name: "one".into(), dir: true, size: SIZE_UNKNOWN, time: 1, icon: 0, thumb: 0, hdr: false, grp: -1 }];
        });
        calc_dir_folder_sizes(ptr::null_mut(), true, None, false);
        let deadline = Instant::now() + Duration::from_secs(5);
        assert!(wait_until(|| !folder_size_running(era, "one", 1), deadline), "worker must finish");
        assert!(!size_skip_notice(), "automatic and sort skips must not show status");
        ST.with_borrow(|st| assert_eq!(st.rows[0].size, SIZE_UNKNOWN, "skip must not set a size"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn explicit_request_binds_to_matching_inflight_work_only() {
        let era = 42;
        let mut st = InFlight::default();
        assert!(st.claim_or_bind(era, "sorted", 1, false, 0));
        assert!(st.claim_or_bind(era, "other", 1, false, 0));
        let (req, had_notice) = st.begin_explicit(era);
        assert!(!had_notice);
        assert!(!st.claim_or_bind(era, "sorted", 1, false, req), "matching work is reused");
        assert!(st.claim_or_bind(era, "fresh", 1, false, req), "unmatched work is queued");
        assert!(!st.report_skip(era, "other", 1, false), "unrelated automatic work must stay silent");
        assert!(st.report_skip(era, "sorted", 1, false), "matched in-flight skip reports");
        assert!(st.notice_active());
        assert!(!st.report_skip(era, "fresh", 1, false), "one request reports at most once");
    }

    #[test]
    fn older_skip_cannot_replace_newer_notice() {
        let era = 43;
        let mut st = InFlight::default();
        let (old, _) = st.begin_explicit(era);
        assert!(st.claim_or_bind(era, "old", 1, false, old));
        let (new, had_notice) = st.begin_explicit(era);
        assert!(!had_notice);
        assert!(st.claim_or_bind(era, "new", 1, false, new));
        assert!(st.report_skip(era, "new", 1, false));
        assert!(st.notice_active());
        assert!(!st.report_skip(era, "old", 1, false), "an older worker cannot replace the newer notice");
        assert!(st.notice_active());
        assert!(!st.claim_or_bind(era, "old", 1, false, new), "new request can bind the same work");
        assert!(!st.report_skip(era, "old", 1, false), "the request already reported once");
        st.clear_notice();
        assert!(!st.notice_active());
    }

    #[test]
    fn stale_timer_does_not_expire_newer_notice() {
        let era = 44;
        let t0 = Instant::now();
        let mut st = InFlight::default();
        let (old, _) = st.begin_explicit(era);
        assert!(st.claim_or_bind(era, "one", 1, false, old));
        assert!(st.report_skip(era, "one", 1, false));
        assert!(st.show_notice(era, t0));
        assert!(!st.show_notice(era, t0 + Duration::from_secs(1)), "a duplicate message must not extend the notice");
        let (new, had_notice) = st.begin_explicit(era);
        assert!(had_notice);
        assert!(!st.claim_or_bind(era, "one", 1, false, new));
        assert!(st.report_skip(era, "one", 1, false));
        let t1 = t0 + Duration::from_millis(4_000);
        assert!(st.show_notice(era, t1));
        assert!(!st.show_notice(era, t1), "only the first message starts the notice");
        match st.on_timer(era, t0 + Duration::from_millis(5_000)) {
            SkipTimer::Wait(delay) => assert!(delay > Duration::from_millis(3_900) && delay <= Duration::from_secs(4)),
            _ => panic!("an old timer must not expire the newer notice"),
        }
        assert!(st.notice_active());
        assert!(matches!(st.on_timer(era, t1 + Duration::from_millis(5_000)), SkipTimer::Expired));
        assert!(!st.notice_active());
    }
}
