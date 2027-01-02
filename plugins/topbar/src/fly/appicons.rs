//! topbar flyouts: loading icons of the Start list in the background.
//! (split out of fly.rs; shares its items through `super::*`).

use super::*;

const ICON_CACHE_CAP: usize = 1024; // every Start entry is pre-warmed now: the cache must hold the whole list

#[derive(Default)]
struct IconQueue {
    generation: u64,
    fifo: VecDeque<(Vec<u16>, i32, u64)>,
    queued: HashSet<Vec<u16>>,
    painted: usize, // how many at the front the current paint asked for
}

impl IconQueue {
    fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.fifo.clear();
        self.queued.clear();
        self.painted = 0;
    }

    /// False when it already waits; `first`: it is on screen, so before the rest, in the order it is painted (top first).
    fn add(&mut self, path: Vec<u16>, px: i32, first: bool) -> bool {
        let new = self.queued.insert(path.clone());
        if first {
            let waits = self.fifo.iter().position(|q| q.0 == path);
            if !new && waits.is_none() { return false; } // being loaded right now
            if waits.is_some_and(|i| i < self.painted) { return false; } // painted twice: keeps its first place
            if let Some(i) = waits { self.fifo.remove(i); }
            self.fifo.insert(self.painted, (path, px, self.generation));
            self.painted += 1;
        } else if new {
            self.fifo.push_back((path, px, self.generation));
        }
        new
    }

    fn next(&mut self) -> Option<(Vec<u16>, i32, u64)> {
        self.painted = self.painted.saturating_sub(1);
        self.fifo.pop_front()
    }

    fn finish(&mut self, path: &[u16], generation: u64) -> bool {
        generation == self.generation && self.queued.remove(path)
    }
}

static ICON_WORK: OnceLock<(Mutex<IconQueue>, Condvar)> = OnceLock::new();
static ICON_DONE: Mutex<Vec<(Vec<u16>, isize)>> = Mutex::new(Vec::new());

fn icon_worker() -> &'static (Mutex<IconQueue>, Condvar) {
    ICON_WORK.get_or_init(|| {
        // several: the shell takes up to a second for some icons it has not cached, and all the others waited behind them
        for _ in 0..4 { crate::shared::spawn(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let (lock, cvar) = icon_worker(); // waits until the pair below is in place
            loop {
                let item = {
                    let mut q = lock.lock().unwrap();
                    loop {
                        if let Some(item) = q.next() { break item; }
                        q = cvar.wait(q).unwrap();
                    }
                };
                let ic = lnk_icon_at(&item.0, item.1);
                {
                    let mut q = lock.lock().unwrap();
                    if !q.finish(&item.0, item.2) {
                        if !ic.is_null() { DestroyIcon(ic); }
                        continue;
                    }
                    ICON_DONE.lock().unwrap().push((item.0, ic as isize));
                }
                // Post for every finished icon: a single post that lands on a panel being closed (or is handled while
                // the panel is not the current one) must not silence the worker for the rest of the session.
                let hw = START_HW.load(Relaxed);
                if hw != 0 {
                    PostMessageW(hw as HWND, WM_APP_ICON, 0, 0);
                }
            }
        }); }
        (Mutex::new(IconQueue::default()), Condvar::new())
    })
}

pub(super) fn enqueue_icon(path: Vec<u16>, px: i32, first: bool) {
    let (lock, cvar) = icon_worker();
    if lock.lock().unwrap().add(path, px, first) {
        cvar.notify_one();
    }
}

/// A new paint of Start begins: what it asks for goes before what an earlier one did (rows scrolled away since).
pub(super) fn icons_new_paint() {
    if let Some((lock, _)) = ICON_WORK.get() { lock.lock().unwrap().painted = 0; }
}

/// Queues every app icon that is not cached yet (UI thread only: `ICONS` is thread-local). Opening Start warms the
/// whole list in the background, so scrolling down finds the icons already there instead of iconless rows.
pub(super) fn enqueue_missing_icons() {
    let px = icon_px().max(sc(48));
    let apps = lock_apps();
    let pin_paths: Vec<Vec<u16>> = lock_pins().all_paths().into_iter().map(wide).collect();
    ICONS.with_borrow_mut(|m| {
        for a in apps.iter().filter(|a| !a.is_group && start::setting_rows::line(&a.path_str).is_none()) {
            if !m.contains_key(&a.path) {
                enqueue_icon(a.path.clone(), px, false);
            }
        }
        for path in pin_paths {
            if !m.contains_key(&path) {
                enqueue_icon(path, px, false);
            }
        }
    });
}

/// Clears cached Start icons (e.g. when the user changes icon size) so they reload at the new size: right away, not when
/// Start opens next.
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
    enqueue_missing_icons();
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
            if let Some(old) = m.insert(path, ic)
                && !old.is_null() && old != ic {
                    DestroyIcon(old);
                }
        }
    });
    true
}

#[test]
fn old_icon_result_cannot_consume_a_new_request_for_the_same_path() {
    let mut q = IconQueue::default();
    let path = vec![65, 0];
    q.queued.insert(path.clone());
    let old = q.generation;
    q.fifo.push_back((path.clone(), 24, old));
    q.reset();
    assert!(q.fifo.is_empty());
    assert!(q.queued.insert(path.clone()));
    assert!(!q.finish(&path, old));
    assert!(q.finish(&path, q.generation));
}

#[test]
fn icons_on_screen_are_loaded_before_the_rest_of_the_list() {
    let mut q = IconQueue::default();
    let order = |q: &IconQueue| q.fifo.iter().map(|x| x.0[0]).collect::<Vec<_>>();
    assert!(q.add(vec![1], 48, false) && q.add(vec![2], 48, false) && q.add(vec![3], 48, false));
    assert!(!q.add(vec![2], 48, false));
    assert!(!q.add(vec![3], 48, true)); // waited: moves up, once
    assert!(q.add(vec![4], 48, true));
    assert_eq!(order(&q), [3, 4, 1, 2]); // as painted: the top row first
    assert_eq!(q.next().unwrap().0, [3]);
    assert!(!q.add(vec![3], 48, true)); // being loaded: not a second time
    assert!(!q.add(vec![4], 48, true)); // painted twice
    assert!(q.add(vec![5], 48, true));
    assert_eq!(order(&q), [4, 5, 1, 2]);
    q.painted = 0; // the list was scrolled: the rows of the new paint come first
    assert!(q.add(vec![6], 48, true) && !q.add(vec![2], 48, true));
    assert_eq!(order(&q), [6, 2, 4, 5, 1]);
}
