//! One in-flight decode, one pending request. The window message is only a wake-up,
//! so closing a window with a queued result cannot leak pixels or a raw pointer.
use super::{WM_IMG, decode};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

pub type Image = Result<decode::Picture, String>;

struct Request {
    path: PathBuf,
    fit: (i32, i32),
    neighbour: Option<PathBuf>,
}

#[derive(Default)]
struct State {
    window: isize,
    pending: Option<Request>,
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
            let _com = decode::com_init();
            let mut cached = None;
            loop {
                let work = {
                    let mut state = queue.lock().unwrap();
                    if state.closed {
                        break;
                    }
                    state.pending.take()
                };
                let Some(Request { path, fit, neighbour }) = work else {
                    thread::park();
                    continue;
                };
                let image = decode::open(&path, fit, cached.take()).map_err(|e| e.message());
                let mut state = queue.lock().unwrap();
                if state.closed || state.pending.is_some() {
                    continue;
                }
                let ok = image.is_ok();
                state.ready = Some(image);
                state.notify();
                drop(state);
                if ok && let Some(p) = neighbour {
                    cached = decode::Preview::prepare(p, fit);
                }
            }
        });
        Self { state, worker: Some(worker) }
    }

    pub fn attach(&self, hwnd: HWND) {
        let mut state = self.state.lock().unwrap();
        state.window = hwnd as isize;
        state.notify();
    }

    pub fn load(&self, path: PathBuf, fit: (i32, i32), neighbour: Option<PathBuf>) {
        let mut state = self.state.lock().unwrap();
        state.ready = None;
        state.pending = Some(Request { path, fit, neighbour });
        self.worker.as_ref().unwrap().thread().unpark();
    }

    pub fn take(&self) -> Option<Image> {
        self.state.lock().unwrap().ready.take()
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.state.lock().unwrap().closed = true;
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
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
            loader.load(fixture.0.join(format!("missing-{i}.jpg")), (100, 100), None);
        }
        loader.load(fixture.0.clone(), (3, 2), None);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while loader.state.lock().unwrap().ready.is_none() {
            assert!(std::time::Instant::now() < end);
            thread::sleep(std::time::Duration::from_millis(1));
        }
        let mut last = loader.take().unwrap().unwrap();
        assert_eq!(&last.for_size(3, 2).0.data[..3], &[12, 34, 56]);
        assert!(loader.take().is_none());
        loader.load(fixture.0.clone(), (1, 1), None);
        drop(loader);
        assert!(queue.upgrade().is_none());
    }
}
