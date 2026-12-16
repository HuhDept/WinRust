//! One worker per window. Requests supersede outstanding work between reads.
//! The message only wakes the UI. Closing with a reply in flight drops its tree.
use super::{Tree, WM_DONE};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

#[derive(Default)]
struct State {
    generation: AtomicU64,
    result: Mutex<Option<Result<Tree, String>>>,
}

pub struct Scanner {
    state: Arc<State>,
    sender: Option<Sender<(u64, char)>>,
    worker: Option<JoinHandle<()>>,
}

impl Scanner {
    pub fn new(hwnd: HWND) -> Self {
        let hwnd = hwnd as isize;
        let state = Arc::new(State::default());
        let shared = state.clone();
        let (sender, jobs) = mpsc::channel();
        let worker = thread::spawn(move || {
            for (generation, drive) in jobs {
                let stale = || generation != shared.generation.load(Relaxed);
                if stale() {
                    continue;
                }
                let tree = Tree::scan(drive, stale);
                let mut result = shared.result.lock().unwrap();
                if !stale() {
                    *result = Some(tree);
                    unsafe { PostMessageW(hwnd as HWND, WM_DONE, 0, 0) };
                }
            }
        });
        Self { state, sender: Some(sender), worker: Some(worker) }
    }

    pub fn request(&self, drive: char) {
        let generation = self.state.generation.fetch_add(1, Relaxed) + 1;
        *self.state.result.lock().unwrap() = None;
        let _ = self.sender.as_ref().unwrap().send((generation, drive));
    }

    pub fn take(&self) -> Option<Result<Tree, String>> {
        self.state.result.lock().unwrap().take()
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        self.state.generation.fetch_add(1, Relaxed);
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
