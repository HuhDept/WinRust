//! topbar flyouts: loading icons of the Start list in the background.
//! (split out of fly.rs; shares its items through `super::*`).

use super::*;

const ICON_CACHE_CAP: usize = 1024; // every Start entry is pre-warmed now: the cache must hold the whole list

const LOADERS: usize = 4; // one slow icon (seconds, for some shell extensions) must not hold up the others
const CHECK_AFTER: std::time::Duration = std::time::Duration::from_secs(15); // sign-in is over before kept icons are compared

struct Job {
    path: Vec<u16>,
    px: i32,
    generation: u64,
    check: bool, // its kept picture is shown already: is it still what the shell gives?
}

#[derive(Default)]
struct IconQueue {
    generation: u64,
    shown: VecDeque<Job>, // asked for by a drawing: on screen right now
    fifo: VecDeque<Job>, // the rest of the list, loaded ahead
    checks: VecDeque<Job>,
    checked: HashSet<Vec<u16>>, // compared in this run (or about to be)
    waiting: HashSet<Vec<u16>>, // in `shown` or `fifo`, not taken yet
    queued: HashSet<Vec<u16>>, // the same and those being loaded
    kept: Option<iconstore::Pictures>, // from the disk, only while there is work
    changed: bool,
    busy: usize,
}

impl IconQueue {
    fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.shown.clear();
        self.fifo.clear();
        self.waiting.clear();
        self.checks.clear();
        self.checked.clear();
        self.queued.clear();
    }

    fn finish(&mut self, path: &[u16], generation: u64) -> bool {
        generation == self.generation && self.queued.remove(path)
    }

    /// Queues `path`. One already waiting in the long list is moved up when it is `now` on screen. True for new work.
    fn ask(&mut self, path: Vec<u16>, px: i32, now: bool) -> bool {
        let fresh = self.queued.insert(path.clone());
        if fresh {
            self.waiting.insert(path.clone());
        } else if !now || !self.waiting.contains(&path) || self.shown.iter().any(|j| j.path == path) {
            return false;
        }
        let job = Job { path, px, generation: self.generation, check: false };
        if now { self.shown.push_back(job) } else { self.fifo.push_back(job) }
        fresh
    }

    /// The next icon to load: what is on screen, then the list, then (`checks` allowed) a comparison.
    fn next(&mut self, checks: bool) -> Option<Job> {
        while let Some(job) = self.shown.pop_front().or_else(|| self.fifo.pop_front()) {
            if self.waiting.remove(&job.path) { return Some(job); } // else it was moved up and is taken
        }
        if checks { self.checks.pop_front() } else { None }
    }
}

static ICON_WORK: OnceLock<(Mutex<IconQueue>, Condvar)> = OnceLock::new();
static ICON_DONE: Mutex<Vec<(Vec<u16>, isize)>> = Mutex::new(Vec::new());

fn icon_worker() -> &'static (Mutex<IconQueue>, Condvar) {
    let mut first = false;
    let pair = ICON_WORK.get_or_init(|| {
        first = true;
        (Mutex::new(IconQueue::default()), Condvar::new())
    });
    if first {
        for i in 0..LOADERS {
            crate::shared::spawn(move || unsafe { load_icons(&pair.0, &pair.1, i == 0) });
        }
    }
    pair
}

/// One loader. Only `checker` compares kept icons with the shell's, one by one, while nothing is waited for.
unsafe fn load_icons(lock: &Mutex<IconQueue>, cvar: &Condvar, checker: bool) {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let from = std::time::Instant::now() + CHECK_AFTER;
    loop {
        let (job, kept) = {
            let mut q = lock.lock().unwrap();
            let job = loop {
                let left = from.saturating_duration_since(std::time::Instant::now());
                if let Some(job) = q.next(checker && left.is_zero()) { break job; }
                q = if checker && !left.is_zero() && !q.checks.is_empty() { cvar.wait_timeout(q, left).unwrap().0 } else { cvar.wait(q).unwrap() };
            };
            q.busy += 1;
            let kept = q.kept.get_or_insert_with(iconstore::load).get(&job.path).filter(|k| k.asked == job.px).cloned();
            (job, kept)
        };
        let mut ic = match &kept {
            Some(k) if !job.check => k.icon(),
            _ => null_mut(),
        };
        let from_disk = !ic.is_null();
        if !from_disk { ic = lnk_icon_at(&job.path, job.px); }
        let new = if from_disk || ic.is_null() { None } else { iconstore::Kept::of(ic, job.px) };
        let mut q = lock.lock().unwrap();
        q.busy -= 1;
        let same = job.check && (new.is_none() || new == kept); // an icon the shell cannot give now stays as it was
        if let Some(new) = new.filter(|n| Some(n) != kept.as_ref()) {
            q.kept.get_or_insert_default().insert(job.path.clone(), new);
            q.changed = true;
        }
        let wanted = if job.check { job.generation == q.generation && !same } else { q.finish(&job.path, job.generation) };
        if from_disk && q.checked.insert(job.path.clone()) {
            q.checks.push_back(Job { path: job.path.clone(), check: true, ..job });
            cvar.notify_all(); // any one loader could be the one woken
        }
        if wanted {
            ICON_DONE.lock().unwrap().push((job.path, ic as isize));
        } else if !ic.is_null() {
            DestroyIcon(ic);
        }
        // all done: the pictures go to the disk, not into memory
        let rest = q.busy == 0 && q.shown.is_empty() && q.fifo.is_empty() && q.checks.is_empty();
        let write = if rest { q.kept.take().filter(|_| std::mem::take(&mut q.changed)) } else { None };
        drop(q);
        if let Some(all) = write { iconstore::keep(all); }
        // Post for every finished icon: a single post that lands on a panel being closed (or is handled while
        // the panel is not the current one) must not silence the worker for the rest of the session.
        let hw = START_HW.load(Relaxed);
        if wanted && hw != 0 {
            PostMessageW(hw as HWND, WM_APP_ICON, 0, 0);
        }
    }
}

/// The size Start's icons are loaded at: on the Launchpad exactly the one they are drawn at, so they stay sharp.
pub(super) fn start_icon_px() -> i32 {
    if start::launchpad::on() { sc(start::launchpad::ICON) } else { icon_px().max(sc(48)) }
}

/// Asks for an icon that is being drawn: it comes before the rest of the list.
pub(super) fn enqueue_icon(path: Vec<u16>, px: i32) { ask(path, px, true) }

/// Asks for an icon that may be needed later.
pub(super) fn warm_icon(path: Vec<u16>, px: i32) { ask(path, px, false) }

fn ask(path: Vec<u16>, px: i32, now: bool) {
    let (lock, cvar) = icon_worker();
    if lock.lock().unwrap().ask(path, px, now) { cvar.notify_all(); }
}

/// Queues every app icon that is not cached yet (UI thread only: `ICONS` is thread-local). Opening Start warms the
/// whole list in the background, so scrolling down finds the icons already there instead of iconless rows.
pub(super) fn enqueue_missing_icons() {
    let px = start_icon_px();
    let apps = lock_apps();
    let pin_paths: Vec<Vec<u16>> = lock_pins().all_paths().into_iter().map(wide).collect();
    ICONS.with_borrow_mut(|m| {
        for a in apps.iter().filter(|a| !a.is_group) {
            if !m.contains_key(&a.path) {
                warm_icon(a.path.clone(), px);
            }
        }
        for path in pin_paths {
            if !m.contains_key(&path) {
                warm_icon(path, px);
            }
        }
    });
}

/// Clears cached Start icons (e.g. when the user changes icon size) so they reload at the new size.
pub unsafe fn clear_icons() {
    if let Some((lock, _)) = ICON_WORK.get() {
        lock.lock().unwrap().reset();
    }
    ICONS.with_borrow_mut(|m| {
        for (_, ic) in m.drain() {
            if !ic.is_null() {
                DestroyIcon(ic);
            }
        }
    });
    ICON_RETRY.with_borrow_mut(|r| r.clear());
    for (_, ic) in ICON_DONE.lock().unwrap().drain(..) {
        if ic != 0 {
            DestroyIcon(ic as HICON);
        }
    }
}

pub(super) unsafe fn drain_ready_icons() -> bool {
    let ready: Vec<(Vec<u16>, isize)> = {
        let mut g = ICON_DONE.lock().unwrap();
        if g.is_empty() {
            return false;
        }
        std::mem::take(&mut *g)
    };
    ICONS.with_borrow_mut(|m| {
        if m.len() + ready.len() > ICON_CACHE_CAP {
            for (_, ic) in m.drain() {
                if !ic.is_null() {
                    DestroyIcon(ic);
                }
            }
        }
        for (path, raw) in ready {
            let ic = raw as HICON;
            if !ic.is_null() {
                ICON_RETRY.with_borrow_mut(|r| { r.remove(&path); }); // a retry that worked
            }
            if let Some(old) = m.insert(path, ic) {
                if !old.is_null() && old != ic {
                    crate::mac::forget_icon(old); // Windows gives its handle to another icon
                    DestroyIcon(old);
                }
            }
        }
    });
    true
}

#[cfg(test)]
#[path = "appicons_tests.rs"]
mod tests;
