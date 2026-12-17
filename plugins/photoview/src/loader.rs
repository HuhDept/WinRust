//! One in-flight decode, one pending request. The window message is only a wake-up,
//! so closing a window with a queued result cannot leak pixels or a raw pointer.
use super::{BG, WM_IMG, decode, snapshot};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

pub type Image = Result<decode::Picture, String>;

enum Request {
    Load(PathBuf, (i32, i32)),
    Prefetch(PathBuf, (i32, i32)),
}

#[derive(Default)]
struct State {
    window: isize,
    pending: Option<Request>,
    first_neighbor: Option<JoinHandle<Option<snapshot::Preview>>>,
    ready: Option<Image>,
    closed: bool,
}

impl State {
    fn notify(&self) {
        if self.window != 0 && self.ready.is_some() {
            unsafe { PostMessageW(self.window as HWND, WM_IMG, 0, 0) };
        }
    }
}

pub struct Loader {
    state: Arc<Mutex<State>>,
    worker: Option<JoinHandle<()>>,
}

impl Loader {
    pub fn new(hwnd: HWND) -> Self {
        let state = Arc::new(Mutex::new(State { window: hwnd as isize, ..State::default() }));
        let queue = state.clone();
        let worker = thread::spawn(move || {
            let _com = crate::Apartment::worker();
            let mut cached = None;
            let mut first = true;
            loop {
                let (work, neighbor) = {
                    let mut state = queue.lock().unwrap_or_else(|e| e.into_inner());
                    if state.closed {
                        break;
                    }
                    let work = state.pending.take();
                    let neighbor = if !first && matches!(work, Some(Request::Load(..))) { state.first_neighbor.take() } else { None };
                    (work, neighbor)
                };
                let (path, fit) = match work {
                    None => {
                        thread::park();
                        continue;
                    }
                    Some(Request::Prefetch(path, fit)) => {
                        cached = snapshot::Preview::prepare(path, fit, BG);
                        continue;
                    }
                    Some(Request::Load(path, fit)) => (path, fit),
                };
                first = false;
                if let Some(job) = neighbor { cached = job.join().ok().flatten(); }
                let image = snapshot::open(&path, fit, cached.take(), BG).map_err(|e| e.message());
                let mut state = queue.lock().unwrap_or_else(|e| e.into_inner());
                if state.closed || state.pending.is_some() {
                    continue;
                }
                state.ready = Some(image);
                state.notify();
            }
        });
        Self { state, worker: Some(worker) }
    }

    pub fn attach(&self, hwnd: HWND, neighbor: Option<PathBuf>, fit: (i32, i32)) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.window = hwnd as isize;
        state.notify();
        // Fast navigation can arrive before the first paint. Overlap just this first
        // neighbor with the display decode. A failed spawn falls back to the ordinary queue.
        if let Some(path) = neighbor.filter(|_| thread::available_parallelism().is_ok_and(|n| n.get() >= 4)) {
            state.first_neighbor = thread::Builder::new().spawn(move || {
                let _com = crate::Apartment::worker();
                snapshot::Preview::prepare(path, fit, BG)
            }).ok();
        }
    }

    pub fn prefetch(&self, path: PathBuf, fit: (i32, i32)) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.first_neighbor.is_some() { return; }
        state.pending.get_or_insert(Request::Prefetch(path, fit));
        self.worker.as_ref().unwrap().thread().unpark();
    }

    pub fn load(&self, path: PathBuf, fit: (i32, i32)) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.ready = None;
        state.pending = Some(Request::Load(path, fit));
        self.worker.as_ref().unwrap().thread().unpark();
    }

    pub fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        state.window = 0;
        state.pending = None;
        state.ready = None;
        if let Some(worker) = &self.worker { worker.thread().unpark(); }
    }

    pub fn take(&self) -> Option<Image> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).ready.take()
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.close();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let neighbor = self.state.lock().unwrap_or_else(|e| e.into_inner()).first_neighbor.take();
        if let Some(job) = neighbor { let _ = job.join(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn rapid_requests_only_publish_the_last_result_and_shutdown_releases_the_queue() {
        let path = std::env::temp_dir().join(format!("photoview-{}.bmp", std::process::id()));
        let mut file = fs::File::create_new(&path).unwrap();
        let fixture = Fixture(path);
        file.write_all(&decode::tests::bitmap([12, 34, 56])).unwrap();
        drop(file);
        let loader = Loader::new(std::ptr::null_mut());
        let queue = Arc::downgrade(&loader.state);
        for i in 0..100 {
            loader.load(fixture.0.join(format!("missing-{i}.jpg")), (100, 100));
        }
        loader.load(fixture.0.clone(), (3, 2));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while loader.state.lock().unwrap_or_else(|e| e.into_inner()).ready.is_none() {
            assert!(std::time::Instant::now() < end);
            thread::sleep(std::time::Duration::from_millis(1));
        }
        let mut last = loader.take().unwrap().unwrap();
        assert_eq!(&last.for_size(3, 2).0.data[..3], &[12, 34, 56]);
        assert!(loader.take().is_none());
        loader.load(fixture.0.clone(), (1, 1));
        loader.close();
        assert!(loader.take().is_none());
        drop(loader);
        assert!(queue.upgrade().is_none());
    }
}
