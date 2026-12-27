//! rust-explorer: which picture of a folder is made next. The rows on screen come first (top to bottom, those Windows has in its
//! thumbnail cache before those that have to be made), then their neighbours: a list scrolled past hundreds of pictures used to
//! make all of them before the ones the user was looking at. What is further away waits until the list comes near it again:
//! a picture of a video costs a tenth of a second of processor time, and most of what is scrolled past is never looked at.

use std::collections::BinaryHeap;
use std::cmp::Reverse;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};

/// One picture: the listing it belongs to (`GEN`), its row, and whether Windows' cache was already asked for it in vain.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Ask { pub era: u32, pub row: usize, pub path: PathBuf, pub make: bool }

/// `view`: the first and the last row on screen. `near`: only pictures no more than a screenful away from them are made.
struct Waiting {
    asks: BinaryHeap<Reverse<((usize, bool, usize), Ask)>>,
    view: (usize, usize),
    near: bool,
    ranked: Option<(u32, (usize, usize))>,
}

pub(crate) struct Queue { waiting: Mutex<Waiting>, more: Condvar }

pub(crate) static THUMBS: Queue = Queue::new();

/// How many rows it is from the screen to `row`.
fn away(row: usize, (first, last): (usize, usize)) -> usize { first.saturating_sub(row).max(row.saturating_sub(last)) }

/// Rows on one screen; `neighbours` reach as far.
fn page((first, last): (usize, usize)) -> usize { last.saturating_sub(first) + 1 }

/// Lower goes first.
fn rank(row: usize, make: bool, view: (usize, usize)) -> (usize, bool, usize) { (away(row, view), make, row) }

impl Queue {
    const fn new() -> Self { Self { waiting: Mutex::new(Waiting { asks: BinaryHeap::new(), ranked: None, view: (0, 0), near: false }), more: Condvar::new() } }

    pub fn push(&self, ask: Ask) {
        let mut w = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        if w.ranked.is_some_and(|(era, _)| era != ask.era) { w.ranked = None; }
        let key = rank(ask.row, ask.make, w.view);
        w.asks.push(Reverse((key, ask)));
        drop(w);
        self.more.notify_one();
    }

    /// The rows on screen now. `all`: there are others on screen besides them, so pictures far from these must not wait.
    pub fn look_at(&self, first: usize, last: usize, all: bool) {
        let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        if waiting.view == (first, last) && waiting.near != all { return; }
        if waiting.view != (first, last) { waiting.ranked = None; }
        (waiting.view, waiting.near) = ((first, last), !all);
        self.more.notify_all(); // rows that were too far away may be near now
    }

    /// How far row `row` is from those on screen.
    pub fn away(&self, row: usize) -> usize { away(row, self.waiting.lock().unwrap_or_else(|e| e.into_inner()).view) }

    /// It is not known which rows are on screen now: every picture asked for is made.
    pub fn look_anywhere(&self) {
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).near = false;
        self.more.notify_all();
    }

    /// The next picture of the listing `now()` that need not wait for the screen to come near; waits for one. Those of older listings are dropped.
    pub fn next(&self, now: impl Fn() -> u32) -> Ask {
        let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let era = now();
            let view = waiting.view;
            // Rebuild once on the worker after scrolling. The UI only publishes the new range.
            if waiting.ranked != Some((era, view)) {
                let mut items = std::mem::take(&mut waiting.asks).into_vec();
                items.retain_mut(|Reverse((key, ask))| {
                    *key = rank(ask.row, ask.make, view);
                    ask.era == era
                });
                if items.capacity() > 1024 && items.len() < items.capacity() / 4 { items.shrink_to_fit(); }
                waiting.asks = BinaryHeap::from(items);
                waiting.ranked = Some((era, view));
            }
            if let Some(Reverse(((distance, _, _), _))) = waiting.asks.peek()
                && (!waiting.near || *distance <= page(view)) {
                let Reverse((_, ask)) = waiting.asks.pop().unwrap();
                return ask;
            }
            waiting = self.more.wait(waiting).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// The rows to have ready beside those on screen: a screenful after them, then one before them.
pub(crate) fn neighbours(first: usize, last: usize, rows: usize) -> impl Iterator<Item = usize> {
    let page = page((first, last));
    (last + 1..(last + 1 + page).min(rows)).chain(first.saturating_sub(page)..first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(q: &Queue, n: usize) -> Vec<(usize, bool)> { (0..n).map(|_| { let a = q.next(|| 1); (a.row, a.make) }).collect() }
    fn ask(row: usize, make: bool) -> Ask { Ask { era: 1, row, path: PathBuf::new(), make } }

    #[test]
    fn rows_on_screen_come_before_the_ones_scrolled_past() {
        let q = Queue::new();
        (0..8).for_each(|row| q.push(ask(row, false)));
        q.look_at(4, 6, false);
        assert_eq!(order(&q, 7).into_iter().map(|a| a.0).collect::<Vec<_>>(), [4, 5, 6, 3, 7, 2, 1]);
    }

    #[test]
    fn rows_far_from_the_screen_wait_until_the_list_is_near_them() {
        let q = Queue::new();
        (0..100).for_each(|row| q.push(ask(row, true)));
        q.look_at(50, 51, false);
        assert_eq!(order(&q, 6).into_iter().map(|a| a.0).collect::<Vec<_>>(), [50, 51, 49, 52, 48, 53]);
        std::thread::scope(|s| {
            let far = s.spawn(|| q.next(|| 1).row); // nothing near is left: waits
            std::thread::sleep(std::time::Duration::from_millis(50));
            assert!(!far.is_finished());
            q.look_at(10, 11, false);
            assert_eq!(far.join().unwrap(), 10);
        });
        q.look_at(10, 11, true);
        assert_eq!(order(&q, 93)[0].0, 11, "all of them, still the ones on screen first");
        assert_eq!(q.away(20), 9);
    }

    #[test]
    fn cached_pictures_do_not_wait_for_the_ones_to_make() {
        let q = Queue::new();
        q.look_at(0, 3, false);
        [ask(0, true), ask(1, false), ask(7, false), ask(2, true), ask(3, false)].into_iter().for_each(|a| q.push(a));
        assert_eq!(order(&q, 5), [(1, false), (3, false), (0, true), (2, true), (7, false)]);
    }

    #[test]
    fn reprioritizes_after_scroll_and_drops_late_stale_work() {
        let q = Queue::new();
        for row in 0..100 { q.push(ask(row, false)); }
        assert_eq!(order(&q, 1)[0].0, 0);
        q.look_at(80, 90, false);
        q.push(Ask { era: 0, ..ask(80, false) });
        assert_eq!(order(&q, 2), [(80, false), (81, false)]);
    }

    #[test]
    fn pictures_of_an_older_listing_are_dropped() {
        let q = Queue::new();
        q.push(Ask { era: 0, ..ask(0, false) });
        q.push(ask(7, false));
        assert_eq!(order(&q, 1), [(7, false)]);
        assert!(q.waiting.lock().unwrap().asks.is_empty());
    }

    #[test]
    fn neighbours_stay_inside_the_folder() {
        assert_eq!(neighbours(4, 5, 100).collect::<Vec<_>>(), [6, 7, 2, 3]);
        assert_eq!(neighbours(0, 2, 4).collect::<Vec<_>>(), [3]);
        assert_eq!(neighbours(0, 0, 0).count(), 0);
    }
}
