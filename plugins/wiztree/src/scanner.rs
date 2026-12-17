//! One worker per window. Requests supersede outstanding work between reads.
//! The message only wakes the UI. Closing with a reply in flight drops its tree.
use super::{Tree, WM_DONE, records};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

pub enum Reply {
    Preview(Tree),
    Complete(Result<Tree, String>),
}

#[derive(Default)]
struct State {
    // One atomic word so an obsolete scan can never overwrite a newer scan's percentage.
    progress: AtomicU64,
    result: Mutex<Option<Reply>>,
}

const PERCENT: u64 = 0xff;

impl State {
    fn generation(&self) -> u64 { self.progress.load(Relaxed) & !PERCENT }

    // Requests and shutdown are issued only on the UI thread.
    fn reset(&self) -> u64 {
        let generation = self.generation().wrapping_add(PERCENT + 1);
        self.progress.store(generation, Relaxed);
        generation
    }

    fn report(&self, generation: u64, percent: u32) {
        let old = self.progress.load(Relaxed);
        let new = generation | u64::from(percent.min(100));
        if old & !PERCENT == generation && old != new {
            // The scanner is the only writer within a generation. A failed CAS means cancellation.
            let _ = self.progress.compare_exchange(old, new, Relaxed, Relaxed);
        }
    }
}

pub struct Scanner {
    state: Arc<State>,
    sender: Option<Sender<(u64, char, bool)>>,
    worker: Option<JoinHandle<()>>,
}

impl Scanner {
    pub fn new(hwnd: HWND) -> Self {
        let hwnd = hwnd as isize;
        let state = Arc::new(State::default());
        let shared = state.clone();
        let (sender, jobs) = mpsc::channel::<(u64, char, bool)>();
        let worker = thread::spawn(move || {
            for (generation, drive, preview) in jobs {
                let stale = || generation != shared.generation();
                if stale() {
                    continue;
                }
                let publish = |reply| {
                    let mut result = shared.result.lock().unwrap();
                    if !stale() {
                        *result = Some(reply);
                        unsafe { PostMessageW(hwnd as HWND, WM_DONE, 0, 0) };
                    }
                };
                let tree = records::scan(
                    drive,
                    stale,
                    |n| shared.report(generation, n),
                    preview.then_some(|tree: Tree| {
                        if tree.size(super::ROOT) != 0 {
                            publish(Reply::Preview(tree));
                        }
                    }),
                );
                publish(Reply::Complete(tree));
            }
        });
        Self {
            state,
            sender: Some(sender),
            worker: Some(worker),
        }
    }

    pub fn request(&self, drive: char, preview: bool) {
        let generation = self.state.reset();
        *self.state.result.lock().unwrap() = None;
        let _ = self.sender.as_ref().unwrap().send((generation, drive, preview));
    }

    pub fn take(&self) -> Option<Reply> {
        self.state.result.lock().unwrap().take()
    }

    pub fn percent(&self) -> u32 {
        (self.state.progress.load(Relaxed) & PERCENT) as u32
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        self.state.reset();
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_progress_cannot_replace_reset_or_new_progress() {
        let s = State::default();
        let first = s.reset();
        s.report(first, 80);
        let second = s.reset();
        s.report(first, 99);
        assert_eq!(s.progress.load(Relaxed), second);
        s.report(second, 3);
        s.report(first, 100);
        assert_eq!(s.progress.load(Relaxed), second | 3);
    }
}
