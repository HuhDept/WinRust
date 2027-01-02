//! Archive apps in the short menu: WinRAR and 7-Zip add their rows to the shell's own menu,
//! which WinRust keeps behind "Show more options". Querying that menu can run slow shell
//! extensions, so it happens on a background STA worker (`rx-shell-hoist`): the worker lifts the
//! brand rows out of the shell menu and keeps the COM interface and the menu alive, so the quick
//! menu only copies the rows and later asks the worker to run the picked one.

use std::{
    collections::VecDeque,
    ffi::c_void,
    mem::size_of,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, Once, mpsc::{self, Receiver, Sender}},
    time::{Duration, Instant},
};
use windows::{core::*, Win32::{Foundation::*, System::Ole::*, UI::{Shell::*, WindowsAndMessaging::*}}};
use windows_sys::Win32::{Foundation as SF, System::LibraryLoader as SL, UI::WindowsAndMessaging as SW};
use super::{clip::selection_ui, menu_util::{command_verb_offset, invoke_shell_verb_offset, is_plain_command, CMIC_MASK_NOASYNC}};

/// One lifted row: the command id inside the shell menu we keep, its label and copied submenu rows.
#[derive(Clone)]
pub(crate) struct HoistRow {
    pub shell_id: i32,
    pub label: String,
    pub children: Vec<HoistRow>,
}

/// The shell menu kept beside the lifted rows: the COM interface and the menu must outlive the copy.
/// Lives on the hoist worker only; dropped there (`DestroyMenu` included).
struct HoistMenus {
    cm: IContextMenu,
    menu: HMENU,
    rows: Vec<HoistRow>,
    /// Where a lifted command starts: the folder of the first absolute path, as in Explorer (#4352).
    dir: Option<PathBuf>,
}

impl Drop for HoistMenus {
    fn drop(&mut self) { unsafe { let _ = DestroyMenu(self.menu); } }
}

impl HoistMenus {
    /// Runs a lifted row through the shell menu it came from, on the worker STA that owns it.
    fn invoke(&self, owner: HWND, shell_id: i32, pt: POINT) -> Result<()> {
        unsafe { invoke_shell_verb_offset(&self.cm, owner, (shell_id - 1) as usize, pt, CMIC_MASK_NOASYNC, self.dir.as_deref()) }.ok()
    }
}

/// Archive app brands whose rows are lifted into the quick menu (lowercase, substring match),
/// plus the CLSIDs their handlers answer with when a row carries no brand text (WinRAR's
/// sparse-package verb is the CLSID itself, 7-Zip's handler the same).
const BRANDS: [&str; 3] = ["winrar", "7-zip", "7zip"];
const BRAND_CLSIDS: [&str; 2] = [
    "b41db860-64e4-11d2-9906-e49fadc173ca", // WinRAR's context menu handler
    "23170f69-40c1-278a-1000-000100020000", // 7-Zip's context menu handler
];

/// Case-insensitive substring search without allocating; an empty needle matches everything.
/// Works on bytes so labels with non-ASCII text (Spanish shell verbs) never split a character.
fn contains_ascii_icase(hay: &str, needle: &str) -> bool {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    n.is_empty() || (h.len() >= n.len() && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n)))
}

fn is_brand(text: &str) -> bool {
    // The mnemonic '&' is not part of the name; dropped only when present, no allocation when it is not.
    let t: std::borrow::Cow<str> = if text.contains('&') { text.replace('&', "").into() } else { std::borrow::Cow::Borrowed(text) };
    BRANDS.iter().any(|b| contains_ascii_icase(&t, b)) || BRAND_CLSIDS.iter().any(|c| contains_ascii_icase(&t, c))
}

fn menu_label(m: HMENU, pos: u32) -> String {
    unsafe {
        let mut buf = [0u16; 512];
        let n = GetMenuStringW(m, pos, Some(&mut buf), MF_BYPOSITION);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

/// A lifted menu carries at most this many rows, brand submenus included.
const MAX_ROWS: usize = 24;

/// Copies the plain rows of a brand submenu: once the parent matched the brand, every plain row
/// under it is one of the app's own operations ("Add to archive...", "Extract here..."), brand text
/// or not. Nested submenus inside it are left alone: the quick menu draws one level of submenu only.
fn copy_children(sub: HMENU, out: &mut Vec<HoistRow>, budget: &mut usize) {
    unsafe {
        let count = GetMenuItemCount(Some(sub)).max(0) as u32; // read fresh: the handler filled it on WM_INITMENUPOPUP
        for pos in 0..count {
            if *budget == 0 { return; }
            let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU, ..Default::default() };
            if GetMenuItemInfoW(sub, pos, true, &mut mi).is_err() { continue; }
            if !mi.hSubMenu.is_invalid() || !is_plain_command(mi.fType.0, false, mi.wID) { continue; }
            let label = menu_label(sub, pos);
            if label.is_empty() { continue; } // an unreadable row is skipped before it spends the budget
            *budget -= 1;
            out.push(HoistRow { shell_id: mi.wID as i32, label, children: Vec::new() });
        }
    }
}

/// Fills a cascaded submenu the way TrackPopupMenu does: handlers populate their rows (and the
/// row labels) on WM_INITMENUPOPUP; without it a brand submenu stays empty and its rows unreadable.
unsafe fn init_popup(cm: &IContextMenu, m: HMENU) {
    unsafe {
        let wp = WPARAM(m.0 as usize);
        if let Ok(c3) = cm.cast::<IContextMenu3>() {
            let mut result = LRESULT(0);
            let _ = c3.HandleMenuMsg2(crate::WM_INITMENUPOPUP, wp, LPARAM(0), Some(&mut result));
        } else if let Ok(c2) = cm.cast::<IContextMenu2>() {
            let _ = c2.HandleMenuMsg(crate::WM_INITMENUPOPUP, wp, LPARAM(0));
        }
    }
}

/// Outcome of one shell menu query: the lifted rows, a menu with no archive rows, or a shell that did not answer.
enum Collected {
    Rows(HoistMenus),
    NoRows,
    Failed,
}

/// Queries the selection's shell menu once and lifts the WinRAR / 7-Zip rows out of it.
/// Runs on the hoist worker's STA: the caller must not run this on the UI thread.
fn collect_on(hwnd: HWND, paths: &[PathBuf], desktop: bool) -> Collected {
    if paths.is_empty() { return Collected::NoRows; }
    unsafe {
        let cm: IContextMenu = match selection_ui(hwnd, paths, desktop) {
            Ok(cm) => cm,
            Err(_) => return Collected::Failed,
        };
        let menu = match CreatePopupMenu() {
            Ok(m) => m,
            Err(_) => return Collected::Failed,
        };
        let hr = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
        let count = GetMenuItemCount(Some(menu));
        if !hr.is_ok() && count <= 0 { let _ = DestroyMenu(menu); return Collected::Failed; }
        init_popup(&cm, menu);
        let count = GetMenuItemCount(Some(menu)).max(0) as u32; // read fresh: handlers may have added or removed rows
        let mut rows: Vec<HoistRow> = Vec::new();
        let mut budget = MAX_ROWS;
        for pos in 0..count {
            if budget == 0 { break; }
            let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU, ..Default::default() };
            if GetMenuItemInfoW(menu, pos, true, &mut mi).is_err() { continue; }
            if !mi.hSubMenu.is_invalid() {
                // a cascaded brand submenu ("WinRAR", "7-Zip") keeps its shape
                let title = menu_label(menu, pos);
                if title.is_empty() || !is_brand(&title) { continue; }
                let sub = mi.hSubMenu;
                init_popup(&cm, sub);
                let mut children = Vec::new();
                copy_children(sub, &mut children, &mut budget);
                if children.is_empty() { continue; } // an empty submenu would be a broken leaf row: skip it
                budget -= 1;
                rows.push(HoistRow { shell_id: mi.wID as i32, label: title, children });
            } else if is_plain_command(mi.fType.0, false, mi.wID) {
                // a plain brand row (non-cascaded mode): lift it directly; the label first, the verb only if it fails
                let label = menu_label(menu, pos);
                if label.is_empty() { continue; }
                if !is_brand(&label) {
                    let verb = command_verb_offset(&cm, (mi.wID as i32 - 1) as usize).unwrap_or_default();
                    if !is_brand(&verb) { continue; }
                }
                budget -= 1;
                rows.push(HoistRow { shell_id: mi.wID as i32, label, children: Vec::new() });
            }
        }
        if rows.is_empty() {
            let _ = DestroyMenu(menu);
            return if hr.is_ok() { Collected::NoRows } else { Collected::Failed };
        }
        let dir = paths.iter().find(|p| p.is_absolute()).and_then(|p| p.parent()).map(|d| d.to_path_buf());
        Collected::Rows(HoistMenus { cm, menu, rows, dir })
    }
}

const WAKE_MSG: u32 = SW::WM_APP + 1;
const DEBOUNCE_TIMER: usize = 1;
/// Quiet time after the last selection change before the worker queries the shell.
const DEBOUNCE_MS: u32 = 150;
/// How many selections known to have no archive rows are remembered without asking the shell again.
const NEGATIVE_CACHE_MAX: usize = 64;
/// A selection remembered as empty is asked again after this long: the app may have been installed since.
const NEGATIVE_TTL: Duration = Duration::from_secs(90);
/// Ready selections kept in memory for the quick menu. Hover prefetches add entries instead of replacing
/// the selection's, so crossing other rows on the way to the selection never loses its rows.
const SNAPSHOT_MAX: usize = 8;
/// Shell menus kept alive on the worker: every snapshot the UI can still show must have its menu here.
const SESSION_MAX: usize = 16;

static HOIST_HOST_REG: Once = Once::new();

enum Cmd {
    Prefetch { seq: u64, key: String, paths: Vec<PathBuf>, desktop: bool, query: bool, delay_ms: u32 },
    Invoke { key: String, shell_id: i32, pt: POINT, owner: isize },
}

impl Clone for Cmd {
    fn clone(&self) -> Self {
        match self {
            Self::Prefetch { seq, key, paths, desktop, query, delay_ms } => Self::Prefetch { seq: *seq, key: key.clone(), paths: paths.clone(), desktop: *desktop, query: *query, delay_ms: *delay_ms },
            Self::Invoke { key, shell_id, pt, owner } => Self::Invoke { key: key.clone(), shell_id: *shell_id, pt: *pt, owner: *owner },
        }
    }
}

#[derive(Clone)]
struct Link {
    tx: Sender<Cmd>,
    host: isize,
}

impl Link {
    fn send(&self, cmd: Cmd) -> bool {
        if self.tx.send(cmd).is_err() { return false; }
        unsafe { SW::PostMessageW(self.host as SF::HWND, WAKE_MSG, 0, 0) != 0 }
    }
}

struct Snapshot {
    key: String,
    rows: Arc<Vec<HoistRow>>,
    link: Link,
}

struct HoistState {
    /// Bumped on every new request; results carrying an older generation are discarded.
    seq: u64,
    /// Key of the request last sent or in flight (empty: a request to drop pending work).
    requested: Option<String>,
    /// `seq` of the request the worker finished (rows, no rows or failure): equal to `seq` means nothing is in flight.
    finished: u64,
    /// Ready rows by selection key, oldest first. A hover prefetch adds entries without hiding the selection's.
    snapshots: VecDeque<Snapshot>,
    negative: VecDeque<(String, Instant)>,
    worker: Option<Link>,
}

impl HoistState {
    const fn new() -> Self {
        Self { seq: 0, requested: None, finished: 0, snapshots: VecDeque::new(), negative: VecDeque::new(), worker: None }
    }
}

static STATE: Mutex<HoistState> = Mutex::new(HoistState::new());

fn state() -> MutexGuard<'static, HoistState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn negative_add(cache: &mut VecDeque<(String, Instant)>, key: &str, now: Instant) {
    cache.retain(|(k, _)| k != key);
    if cache.len() >= NEGATIVE_CACHE_MAX { cache.pop_front(); }
    cache.push_back((key.to_string(), now));
}

fn negative_contains(cache: &mut VecDeque<(String, Instant)>, key: &str, now: Instant) -> bool {
    cache.retain(|(_, at)| now.saturating_duration_since(*at) < NEGATIVE_TTL);
    cache.iter().any(|(k, _)| k == key)
}

fn negative_remove(cache: &mut VecDeque<(String, Instant)>, key: &str) {
    if let Some(i) = cache.iter().position(|(k, _)| k == key) { cache.remove(i); }
}

fn store_snapshot(cache: &mut VecDeque<Snapshot>, snap: Snapshot) {
    if let Some(i) = cache.iter().position(|s| s.key == snap.key) { cache.remove(i); }
    cache.push_back(snap);
    while cache.len() > SNAPSHOT_MAX { cache.pop_front(); }
}

/// The cache key of a selection: desktop flag plus the normalized paths in order.
pub(crate) fn hoist_key(paths: &[PathBuf], desktop: bool) -> String {
    if paths.is_empty() { return String::new(); }
    let mut key = String::from(if desktop { "D" } else { "F" });
    for p in paths {
        key.push('|');
        key.push_str(&super::path_key(p));
    }
    key
}

/// The ready WinRAR / 7-Zip rows for the quick menu's selection, if the hoist worker already has them.
pub(crate) fn hoisted(paths: &[PathBuf], desktop: bool) -> Option<HoistSnapshot> {
    if paths.is_empty() { return None; }
    let key = hoist_key(paths, desktop);
    let st = state();
    let snap = st.snapshots.iter().find(|s| s.key == key)?;
    Some(HoistSnapshot { key, rows: Arc::clone(&snap.rows), link: snap.link.clone() })
}

/// The lifted rows of a selection, copied out of the hoist worker's menu, and the link to run one.
pub(crate) struct HoistSnapshot {
    key: String,
    rows: Arc<Vec<HoistRow>>,
    link: Link,
}

impl HoistSnapshot {
    pub(crate) fn rows(&self) -> &[HoistRow] { &self.rows }

    /// Asks the worker to run `shell_id` on the menu it came from; failures come back as a posted message to `owner`.
    pub(crate) fn invoke(&self, shell_id: i32, pt: POINT, owner: HWND) {
        let _ = self.link.send(Cmd::Invoke { key: self.key.clone(), shell_id, pt, owner: owner.0 as isize });
    }
}

/// Remembers the selection to prepare the quick menu's archive rows for. Cheap and idempotent:
/// the same selection asks nothing, selection changes replace the request and the worker debounces.
pub(crate) fn prefetch(paths: &[PathBuf], desktop: bool) { request(paths, desktop, DEBOUNCE_MS); }

/// Immediate variant: hovering an item, pressing the right button or opening a menu without rows
/// must not wait behind the selection debounce (a hover can precede the click by less than that).
pub(crate) fn prefetch_now(paths: &[PathBuf], desktop: bool) { request(paths, desktop, 0); }

fn request(paths: &[PathBuf], desktop: bool, delay_ms: u32) {
    let usable: &[PathBuf] = if paths.iter().any(super::is_portable) { &[] } else { paths };
    let key = hoist_key(usable, desktop);
    let mut st = state();
    if usable.is_empty() {
        if st.requested.as_deref() == Some("") { return; }
        st.seq = st.seq.wrapping_add(1);
        let seq = st.seq;
        st.requested = Some(String::new());
        st.finished = seq;
        if let Some(worker) = st.worker.clone() {
            let _ = worker.send(Cmd::Prefetch { seq, key, paths: Vec::new(), desktop, query: false, delay_ms: 0 });
        }
        return;
    }
    if st.snapshots.iter().any(|s| s.key == key) { return; } // ready: hovering another row must not drop or re-query it
    let known_empty = negative_contains(&mut st.negative, &key, Instant::now());
    if st.requested.as_deref() == Some(key.as_str()) {
        let done = st.finished == st.seq;
        if !done || known_empty { return; } // in flight or known empty; a finished failure retries below
    }
    st.seq = st.seq.wrapping_add(1);
    let seq = st.seq;
    st.requested = Some(key.clone());
    if known_empty {
        // known to have no archive rows: drop pending work, no shell query
        st.finished = seq;
        if let Some(worker) = st.worker.clone() {
            let _ = worker.send(Cmd::Prefetch { seq, key, paths: Vec::new(), desktop, query: false, delay_ms: 0 });
        }
        return;
    }
    let cmd = Cmd::Prefetch { seq, key, paths: usable.to_vec(), desktop, query: true, delay_ms };
    let Some(worker) = ensure_worker(&mut st) else {
        st.requested = None; // no worker thread to be had: try again on the next selection
        return;
    };
    if worker.send(cmd.clone()) { return; }
    st.worker = None; // the worker died behind our back: start a fresh one once
    st.snapshots.clear();
    match ensure_worker(&mut st) {
        Some(worker) if worker.send(cmd) => {}
        _ => {
            st.worker = None;
            st.requested = None;
        }
    }
}

fn ensure_worker(st: &mut HoistState) -> Option<Link> {
    if let Some(worker) = &st.worker { return Some(worker.clone()); }
    let link = spawn_worker()?;
    st.worker = Some(link.clone());
    Some(link)
}

fn spawn_worker() -> Option<Link> {
    let (tx, rx) = mpsc::channel::<Cmd>();
    let (ready, ready_rx) = mpsc::channel::<isize>();
    let worker_tx = tx.clone();
    let dpi = (crate::ui::sc(96) as u32).max(96);
    std::thread::Builder::new().name("rx-shell-hoist".into()).spawn(move || worker_main(rx, worker_tx, ready, dpi)).ok()?;
    let host = ready_rx.recv_timeout(Duration::from_millis(1000)).ok()?;
    if host == 0 { return None; }
    Some(Link { tx, host })
}

unsafe extern "system" fn hoist_host_proc(h: SF::HWND, m: u32, wp: SF::WPARAM, lp: SF::LPARAM) -> SF::LRESULT {
    unsafe { SW::DefWindowProcW(h, m, wp, lp) }
}

struct Pending {
    seq: u64,
    key: String,
    paths: Vec<PathBuf>,
    desktop: bool,
    delay_ms: u32,
}

struct Worker {
    host: SF::HWND,
    link: Link,
    rx: Receiver<Cmd>,
    /// Shell menus kept alive beside the lifted rows (newest first), capped at `SESSION_MAX`.
    sessions: VecDeque<(String, HoistMenus)>,
    pending: Option<Pending>,
}

fn worker_main(rx: Receiver<Cmd>, tx: Sender<Cmd>, ready: Sender<isize>, dpi: u32) {
    struct OleGuard(bool);
    impl Drop for OleGuard { fn drop(&mut self) { if self.0 { unsafe { OleUninitialize(); } } } }
    struct WindowGuard(SF::HWND);
    impl Drop for WindowGuard { fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = SW::DestroyWindow(self.0); } } } }

    let ole = unsafe { OleInitialize(None) }.is_ok();
    let _ole = OleGuard(ole);
    crate::ui::set_dpi(dpi);
    let inst = unsafe { SL::GetModuleHandleW(std::ptr::null()) };
    let cls = crate::w("RxShellHoistHost");
    HOIST_HOST_REG.call_once(|| unsafe {
        let wc = SW::WNDCLASSW { lpfnWndProc: Some(hoist_host_proc), hInstance: inst, lpszClassName: cls.as_ptr(), ..std::mem::zeroed() };
        SW::RegisterClassW(&wc);
    });
    let host = unsafe {
        SW::CreateWindowExW(SW::WS_EX_TOOLWINDOW, cls.as_ptr(), std::ptr::null(), SW::WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null())
    };
    if host.is_null() { let _ = ready.send(0); return; }
    let _window = WindowGuard(host);
    let _ = ready.send(host as isize);
    let mut worker = Worker {
        host,
        link: Link { tx, host: host as isize },
        rx,
        sessions: VecDeque::new(),
        pending: None,
    };
    worker.run();
}

impl Worker {
    fn run(&mut self) {
        let mut msg: SW::MSG = unsafe { std::mem::zeroed() };
        loop {
            let r = unsafe { SW::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if r <= 0 { break; }
            if msg.hwnd == self.host && msg.message == WAKE_MSG {
                self.drain();
                continue;
            }
            if msg.hwnd == self.host && msg.message == SW::WM_TIMER && msg.wParam == DEBOUNCE_TIMER {
                unsafe { SW::KillTimer(self.host, DEBOUNCE_TIMER); }
                if let Some(p) = self.pending.take() { self.flush_one(p); }
                continue;
            }
            unsafe { SW::DispatchMessageW(&msg); }
        }
        self.sessions.clear(); // the shell menus and COM interfaces belong to this thread
    }

    /// Applies every queued command, then runs an urgent prefetch once: a pointer crossing several rows
    /// or a selection burst leaves only the newest request to query the shell.
    fn drain(&mut self) {
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                Cmd::Prefetch { seq, key, paths, desktop, query, delay_ms } => {
                    unsafe { SW::KillTimer(self.host, DEBOUNCE_TIMER); }
                    self.pending = None;
                    if !query || paths.is_empty() { continue; }
                    self.pending = Some(Pending { seq, key, paths, desktop, delay_ms });
                    if delay_ms > 0 {
                        unsafe { SW::SetTimer(self.host, DEBOUNCE_TIMER, delay_ms, None); }
                    }
                }
                Cmd::Invoke { key, shell_id, pt, owner } => self.invoke(&key, shell_id, pt, owner),
            }
        }
        if self.pending.as_ref().is_some_and(|p| p.delay_ms == 0)
            && let Some(p) = self.pending.take() { self.flush_one(p); }
    }

    fn invoke(&mut self, key: &str, shell_id: i32, pt: POINT, owner: isize) {
        let Some((_, hm)) = self.sessions.iter().find(|(k, _)| k == key) else {
            if owner != 0 { let _ = crate::wm::HOIST.post(owner, "The archive app menu is no longer available; open it again.".into()); }
            return;
        };
        if let Err(e) = hm.invoke(HWND(owner as *mut c_void), shell_id, pt)
            && owner != 0 { let _ = crate::wm::HOIST.post(owner, super::error_text(&e)); }
    }

    /// Republishes the rows of an already kept session (same key), making it the newest.
    fn reuse_session(&mut self, p: &Pending) -> bool {
        let Some(pos) = self.sessions.iter().position(|(k, _)| *k == p.key) else { return false; };
        let session = self.sessions.remove(pos).unwrap();
        let rows = Arc::new(session.1.rows.clone());
        self.sessions.push_front(session);
        self.publish(p, rows);
        true
    }

    fn publish(&mut self, p: &Pending, rows: Arc<Vec<HoistRow>>) {
        let mut st = state();
        if st.seq != p.seq || st.requested.as_deref() != Some(p.key.as_str()) { return; }
        negative_remove(&mut st.negative, &p.key);
        store_snapshot(&mut st.snapshots, Snapshot { key: p.key.clone(), rows, link: self.link.clone() });
        st.finished = p.seq;
    }

    fn flush_one(&mut self, p: Pending) {
        if self.reuse_session(&p) { return; }
        {
            let st = state();
            if st.seq != p.seq || st.requested.as_deref() != Some(p.key.as_str()) { return; }
        }
        let collected = collect_on(HWND(self.host), &p.paths, p.desktop);
        self.adopt(p, collected);
    }

    fn adopt(&mut self, p: Pending, collected: Collected) {
        let mut st = state();
        if st.seq != p.seq || st.requested.as_deref() != Some(p.key.as_str()) {
            drop(st);
            return; // stale result: `collected` (and its menu) is dropped here, on the worker thread
        }
        match collected {
            Collected::Rows(hm) => {
                let rows = Arc::new(hm.rows.clone());
                negative_remove(&mut st.negative, &p.key);
                store_snapshot(&mut st.snapshots, Snapshot { key: p.key.clone(), rows, link: self.link.clone() });
                st.finished = p.seq;
                drop(st);
                if let Some(pos) = self.sessions.iter().position(|(k, _)| *k == p.key) { self.sessions.remove(pos); }
                self.sessions.push_front((p.key, hm));
                self.sessions.truncate(SESSION_MAX);
            }
            Collected::NoRows => {
                negative_add(&mut st.negative, &p.key, Instant::now());
                st.finished = p.seq;
            }
            Collected::Failed => {
                // the shell did not answer: do not remember it as empty, so the next request retries
                st.finished = p.seq;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_rows_match_the_apps_names_and_clsids_in_any_case() {
        assert!(is_brand("WinRAR"));
        assert!(is_brand("7-Zip"));
        assert!(is_brand("Open with 7ZIP"));
        assert!(is_brand("{B41DB860-64E4-11D2-9906-E49FADC173CA}"));
        assert!(is_brand("{23170f69-40c1-278a-1000-000100020000}"));
        assert!(!is_brand("&Open"));
        assert!(!is_brand("Open with &Visual Studio"));
        assert!(!is_brand("Open Git &GUI here"));
        assert!(!is_brand(""));
    }

    #[test]
    fn brand_matching_ignores_case_and_mnemonics_without_allocating() {
        assert!(contains_ascii_icase("Open WinRAR Here", "winrar"));
        assert!(!contains_ascii_icase("Short", "longer needle"));
        assert!(contains_ascii_icase("anything", "")); // the empty needle matches, no panic
        // non-ASCII labels (Spanish shell verbs) must not panic when a needle boundary lands inside a character
        assert!(contains_ascii_icase("Añadir a WinRAR aquí", "winrar"));
        assert!(contains_ascii_icase("Opción 7-Zip aquí", "7-zip"));
        assert!(!contains_ascii_icase("Solución rápida", "winrar"));
        assert!(!contains_ascii_icase("óóóóóó", "winrar"));
        assert!(is_brand("Añadir a Win&RAR…")); // mnemonic and ellipsis around the name
        assert!(is_brand("Win&RAR")); // the mnemonic '&' is not part of the name
        assert!(is_brand("7-Z&ip"));
        assert!(!is_brand("&")); // nothing left after stripping it
    }

    #[test]
    fn hoist_ids_do_not_collide_with_earlier_match_arms() {
        // share (0x9100..=0x91FF), custom terminals (0x9200..=0x92FF), custom quick-menu choices
        // (0x9400..=0x94FF), Send to (0x9600..=0x96FF) and goto (0x9700..=0x98FF) surround the
        // hoist window (0x9500..=0x95FF); any overlap would let an earlier match arm swallow the pick.
        use crate::{context_menus::terminals, goto, share};
        const {
            assert!(crate::MENU_HOIST_BASE > share::MENU_SHARE_BASE + 0xFF);
            assert!(crate::MENU_HOIST_BASE > terminals::MENU_CUSTOM_TERM_EDIT);
            assert!(crate::MENU_HOIST_BASE > 0x94FF); // custom context-menu items
            assert!(crate::MENU_HOIST_MAX < 0x9600); // Send to ids start at 0x9600
        }
        assert!(!goto::is_goto_id(crate::MENU_HOIST_BASE));
        assert!(!goto::is_goto_id(crate::MENU_HOIST_MAX));
    }

    #[test]
    fn keys_fold_case_trailing_separators_and_keep_desktop_and_order_apart() {
        let a = vec![PathBuf::from(r"C:\Work\File.ZIP")];
        let b = vec![PathBuf::from(r"c:\work\file.zip\\")];
        assert_eq!(hoist_key(&a, false), hoist_key(&b, false));
        assert_ne!(hoist_key(&a, false), hoist_key(&a, true));
        assert_ne!(hoist_key(&a, false), hoist_key(&[], false));
        assert_eq!(hoist_key(&[], false), hoist_key(&[], true));
        let two = vec![PathBuf::from(r"C:\a"), PathBuf::from(r"C:\b")];
        let swapped = vec![PathBuf::from(r"C:\b"), PathBuf::from(r"C:\a")];
        assert_ne!(hoist_key(&two, false), hoist_key(&swapped, false));
    }

    #[test]
    fn negative_cache_is_bounded_and_keeps_the_newest_keys() {
        let now = Instant::now();
        let mut cache = VecDeque::new();
        for i in 0..NEGATIVE_CACHE_MAX + 3 { negative_add(&mut cache, &format!("k{i}"), now); }
        assert_eq!(cache.len(), NEGATIVE_CACHE_MAX);
        assert!(!cache.iter().any(|(k, _)| k == "k0" || k == "k2"));
        assert!(cache.iter().any(|(k, _)| k == &format!("k{}", NEGATIVE_CACHE_MAX + 2)));
        negative_add(&mut cache, "k3", now); // already there: no duplicate, no eviction
        assert_eq!(cache.len(), NEGATIVE_CACHE_MAX);
        assert_eq!(cache.iter().filter(|(k, _)| k == "k3").count(), 1);
        negative_remove(&mut cache, "k3");
        assert!(!cache.iter().any(|(k, _)| k == "k3"));
        negative_remove(&mut cache, "missing");
    }

    #[test]
    fn negative_cache_expires_so_a_later_install_is_seen() {
        let now = Instant::now();
        let mut cache = VecDeque::new();
        negative_add(&mut cache, r"F|c:\a.txt", now);
        assert!(negative_contains(&mut cache, r"F|c:\a.txt", now + NEGATIVE_TTL / 2));
        assert!(!negative_contains(&mut cache, r"F|c:\a.txt", now + NEGATIVE_TTL + Duration::from_secs(1)));
        assert!(cache.is_empty(), "expired entries are dropped");
    }

    #[test]
    fn snapshots_keep_recent_selections_without_a_hover_clobbering_them() {
        let (tx, _rx) = mpsc::channel::<Cmd>();
        let link = Link { tx, host: 0 };
        let snap = |key: &str| Snapshot { key: key.to_string(), rows: Arc::new(Vec::new()), link: link.clone() };
        let mut cache = VecDeque::new();
        store_snapshot(&mut cache, snap("selection"));
        for i in 0..SNAPSHOT_MAX + 2 {
            store_snapshot(&mut cache, snap(&format!("hover-{i}")));
            // hovering other rows never drops a still-needed selection while it fits in the cache
            if i + 2 < SNAPSHOT_MAX { assert!(cache.iter().any(|s| s.key == "selection")); }
        }
        assert_eq!(cache.len(), SNAPSHOT_MAX);
        assert!(!cache.iter().any(|s| s.key == "selection"), "oldest snapshot is the one evicted");
        assert!(cache.iter().any(|s| s.key == format!("hover-{}", SNAPSHOT_MAX + 1)));
        store_snapshot(&mut cache, snap("hover-3")); // same key: moved to newest, no duplicate
        assert_eq!(cache.len(), SNAPSHOT_MAX);
        assert_eq!(cache.back().unwrap().key, "hover-3");
        assert_eq!(cache.iter().filter(|s| s.key == "hover-3").count(), 1);
        const { assert!(SESSION_MAX > SNAPSHOT_MAX) }; // the worker keeps every menu the UI can still show
    }
}
