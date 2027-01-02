//! Transfer session state: staged uploads, atomic quota tracking, async cross-volume save, and shutdown cleanup.
use std::{
    fs::{self, OpenOptions},
    io,
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering::{Relaxed, SeqCst}},
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    Storage::FileSystem::MoveFileExW,
    UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_APP},
};
use crate::{exact, jobs, owner_alive, w, wm::WM_QR_SAVE_DONE};
use super::ui_layout::PendingSummary;

pub(super) const MAX_STAGED_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB total staged + in-flight

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum UploadState { Pending, Saved, Rejected }

impl UploadState {
    pub(super) fn as_str(self) -> &'static str {
        match self { Self::Pending => "pending", Self::Saved => "saved", Self::Rejected => "rejected" }
    }
}

#[derive(Clone, Debug)]
pub(super) struct SharedFile {
    pub index: usize,
    pub name: String,
    pub rel_name: String,
    pub full_path: PathBuf,
    pub size: u64,
    pub size_text: String,
    pub is_media: bool,
}

#[derive(Clone, Debug)]
pub(super) struct PendingUpload {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub size_text: String,
    pub staged_path: PathBuf,
}

#[derive(Clone, Debug)]
pub(super) struct UploadReceipt {
    pub id: u64,
    pub state: UploadState,
}

#[derive(Clone, Debug, Default)]
pub struct AcceptOutcome {
    pub saved: usize,
    pub error: Option<String>,
}

pub struct ShareSession {
    pub(super) token: String,
    pub(super) title: String,
    pub(super) summary: String,
    pub(super) save_dir: PathBuf,
    pub(super) stage_dir: PathBuf,
    pub(super) owner_hwnd: isize,
    pub(super) qr_hwnd: AtomicIsize,
    pub(super) port: u16,
    pub(super) stop: AtomicBool,
    pub(super) active_conns: AtomicUsize,
    pub(super) staged_bytes: AtomicU64,
    pub(super) active_uploads: (Mutex<usize>, Condvar),
    pub(super) items: Mutex<Vec<SharedFile>>,
    pub(super) pending: Mutex<Vec<PendingUpload>>,
    pub(super) receipts: Mutex<Vec<UploadReceipt>>,
    pub(super) last_save: Mutex<Option<AcceptOutcome>>,
    pub(super) active_save: (Mutex<bool>, Condvar),
    pub(super) shutdown_done: (Mutex<bool>, Condvar),
}

struct SaveWorkerGuard(Arc<ShareSession>);
impl Drop for SaveWorkerGuard {
    fn drop(&mut self) {
        let (lock, cv) = &self.0.active_save;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = false;
        cv.notify_all();
    }
}

pub(super) struct UploadWorkerGuard<'a>(&'a ShareSession);
impl<'a> UploadWorkerGuard<'a> {
    pub(super) fn enter(s: &'a ShareSession) -> Self {
        let (lock, _) = &s.active_uploads;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        Self(s)
    }
}
impl Drop for UploadWorkerGuard<'_> {
    fn drop(&mut self) {
        let (lock, cv) = &self.0.active_uploads;
        let mut n = lock.lock().unwrap_or_else(|e| e.into_inner());
        *n = n.saturating_sub(1);
        if *n == 0 { cv.notify_all(); }
    }
}

/// Moves `src` to `dst` without overwriting an existing file at `dst`.
pub(super) fn move_across_volumes(src: &Path, dst: &Path) -> io::Result<()> {
    let (esrc, edst) = (exact::exact(src), exact::exact(dst));
    let (wsrc, wdst) = (w(&esrc.to_string_lossy()), w(&edst.to_string_lossy()));
    if unsafe { MoveFileExW(wsrc.as_ptr(), wdst.as_ptr(), 0) } != 0 { return Ok(()); }
    let err = io::Error::last_os_error();
    if err.kind() == io::ErrorKind::AlreadyExists { return Err(err); }
    let mut dst_f = OpenOptions::new().write(true).create_new(true).open(&edst)?;
    let res = fs::File::open(&esrc).and_then(|mut src_f| io::copy(&mut src_f, &mut dst_f));
    drop(dst_f);
    if let Err(e) = res { let _ = fs::remove_file(&edst); return Err(e); }
    let _ = fs::remove_file(&esrc);
    Ok(())
}

pub(super) fn is_media(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    // SVG is intentionally excluded so script-bearing SVGs are never previewed inline on this origin
    [".jpg", ".jpeg", ".png", ".gif", ".webp", ".mp4", ".mov", ".webm", ".mp3", ".wav", ".pdf", ".txt"]
        .iter().any(|ext| low.ends_with(ext))
}

pub(super) fn format_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if b < 1024 { return format!("{b} B"); }
    let (mut v, mut i) = (b as f64, 0usize);
    while v >= 1024.0 && i + 1 < U.len() { v /= 1024.0; i += 1; }
    format!("{v:.2} {}", U[i])
}

impl ShareSession {
    pub(super) fn post_qr(&self, msg: u32) {
        let qh = self.qr_hwnd.load(Relaxed);
        if qh != 0 && unsafe { IsWindow(qh as HWND) != 0 } {
            unsafe { PostMessageW(qh as HWND, msg, 0, 0) };
        }
    }

    fn set_receipt(&self, id: u64, state: UploadState) {
        let mut r = self.receipts.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(item) = r.iter_mut().find(|x| x.id == id) { item.state = state; }
    }

    pub(super) fn try_reserve_staged(&self, bytes: u64) -> bool {
        let mut cur = self.staged_bytes.load(Relaxed);
        loop {
            let Some(next) = cur.checked_add(bytes) else { return false };
            if next > MAX_STAGED_BYTES { return false; }
            match self.staged_bytes.compare_exchange_weak(cur, next, Relaxed, Relaxed) {
                Ok(_) => return true,
                Err(actual) => cur = actual,
            }
        }
    }

    pub(super) fn release_staged(&self, bytes: u64) {
        let mut cur = self.staged_bytes.load(Relaxed);
        while let Err(actual) = self.staged_bytes.compare_exchange_weak(cur, cur.saturating_sub(bytes), Relaxed, Relaxed) {
            cur = actual;
        }
    }

    pub fn attach_qr_window(&self, hwnd: isize) { self.qr_hwnd.store(hwnd, Relaxed); }

    pub fn pending_summary(&self) -> Option<PendingSummary> {
        let p = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if p.is_empty() { return None; }
        let total: u64 = p.iter().map(|x| x.size).sum();
        let headline = if p.len() == 1 { p[0].name.clone() } else { format!("{} (+{})", p[0].name, p.len() - 1) };
        Some(PendingSummary { count: p.len(), headline, total_size: format_bytes(total) })
    }

    pub fn accept_pending(&self) -> AcceptOutcome {
        let batch: Vec<PendingUpload> = {
            let mut p = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *p)
        };
        if batch.is_empty() { return AcceptOutcome::default(); }
        let (mut saved, mut first_err, mut retry_back) = (0usize, None, Vec::new());
        for up in batch {
            let mut moved: Result<PathBuf, io::Error> = Err(io::Error::new(io::ErrorKind::AlreadyExists, "collision"));
            for _ in 0..8 {
                let dest = jobs::free_name(&self.save_dir, &up.name, false);
                match move_across_volumes(&up.staged_path, &dest) {
                    Ok(()) => { moved = Ok(dest); break; }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => { moved = Err(e); }
                    Err(e) => { moved = Err(e); break; }
                }
            }
            match moved {
                Ok(dest) => {
                    self.release_staged(up.size);
                    let final_name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(up.name);
                    let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
                    let idx = items.len();
                    items.push(SharedFile {
                        index: idx, is_media: is_media(&final_name), size_text: up.size_text,
                        rel_name: final_name.clone(), name: final_name, full_path: dest, size: up.size,
                    });
                    self.set_receipt(up.id, UploadState::Saved);
                    saved += 1;
                }
                Err(e) => {
                    if first_err.is_none() { first_err = Some(e.to_string()); }
                    retry_back.push(up);
                }
            }
        }
        if !retry_back.is_empty() {
            let mut p = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            retry_back.append(&mut *p);
            *p = retry_back;
        }
        if saved > 0 && self.owner_hwnd != 0 && owner_alive() && unsafe { IsWindow(self.owner_hwnd as HWND) != 0 } {
            unsafe { PostMessageW(self.owner_hwnd as HWND, WM_APP, 0, 0) };
        }
        AcceptOutcome { saved, error: first_err }
    }

    /// Offloads potentially large cross-volume saves to a background thread and posts `WM_QR_SAVE_DONE`.
    pub fn start_accept_async(self: &Arc<Self>) -> bool { self.start_accept_with(|| {}) }

    fn start_accept_with(self: &Arc<Self>, before_save: impl FnOnce() + Send + 'static) -> bool {
        let (lock, _) = &self.active_save;
        let mut saving = lock.lock().unwrap_or_else(|e| e.into_inner());
        if *saving || self.stop.load(SeqCst) { return false; }
        *saving = true;
        drop(saving);
        let guard = SaveWorkerGuard(Arc::clone(self));
        std::thread::Builder::new().name("rx-lan-save".into()).spawn(move || {
            let s = Arc::clone(&guard.0);
            before_save();
            let outcome = s.accept_pending();
            *s.last_save.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
            drop(guard);
            s.post_qr(WM_QR_SAVE_DONE);
        }).is_ok()
    }

    pub fn take_save_outcome(&self) -> Option<AcceptOutcome> { self.last_save.lock().unwrap_or_else(|e| e.into_inner()).take() }

    pub fn reject_pending(&self) {
        let batch: Vec<PendingUpload> = {
            let mut p = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *p)
        };
        for up in batch {
            self.release_staged(up.size);
            let _ = fs::remove_file(&up.staged_path);
            self.set_receipt(up.id, UploadState::Rejected);
        }
    }

    pub fn shutdown(&self) {
        if self.stop.swap(true, SeqCst) {
            let (done_lock, done_cv) = &self.shutdown_done;
            let mut done = done_lock.lock().unwrap_or_else(|e| e.into_inner());
            while !*done { done = done_cv.wait(done).unwrap_or_else(|e| e.into_inner()); }
            return;
        }
        let _ = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.port)), Duration::from_millis(200));
        let (lock, cv) = &self.active_uploads;
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        while *guard > 0 {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() { break; }
            let (g, _) = cv.wait_timeout(guard, rem).unwrap_or_else(|e| e.into_inner());
            guard = g;
        }
        drop(guard);
        let (save_lock, save_cv) = &self.active_save;
        let mut saving = save_lock.lock().unwrap_or_else(|e| e.into_inner());
        while *saving { saving = save_cv.wait(saving).unwrap_or_else(|e| e.into_inner()); }
        drop(saving);
        self.reject_pending();
        let _ = fs::remove_dir_all(&self.stage_dir);
        let (done_lock, done_cv) = &self.shutdown_done;
        *done_lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        done_cv.notify_all();
        super::unregister_session(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, sync::mpsc};

    #[test]
    fn shutdown_waits_for_active_save_and_preserves_saved_files() {
        let dir = env::temp_dir().join(format!("rx-lan-save-shutdown-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let running = crate::lan_qr::start(&[], dir.clone(), 0).unwrap();
        let sess = running.session;
        let stage_dir = sess.stage_dir.clone();
        let staged = stage_dir.join("up-1.part");
        fs::write(&staged, b"important upload").unwrap();
        sess.staged_bytes.store(16, Relaxed);
        sess.pending.lock().unwrap().push(PendingUpload {
            id: 1, name: "saved.txt".into(), size: 16, size_text: "16 B".into(), staged_path: staged,
        });
        sess.receipts.lock().unwrap().push(UploadReceipt { id: 1, state: UploadState::Pending });

        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        assert!(sess.start_accept_with(move || {
            let _ = entered_tx.send(());
            let _ = release_rx.recv();
        }));
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        let finished = Arc::new(AtomicBool::new(false));
        let s_shut = Arc::clone(&sess);
        let f_shut = Arc::clone(&finished);
        let shut_th = std::thread::spawn(move || {
            s_shut.shutdown();
            f_shut.store(true, SeqCst);
        });

        std::thread::sleep(Duration::from_millis(80));
        assert!(!finished.load(SeqCst), "shutdown must wait for an in-flight save worker");
        assert!(stage_dir.exists(), "stage_dir must remain intact while saving");

        release_tx.send(()).unwrap();
        shut_th.join().unwrap();
        assert_eq!(fs::read(dir.join("saved.txt")).unwrap(), b"important upload");
        assert!(!stage_dir.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_across_volumes_refuses_to_overwrite_existing_file() {
        let dir = env::temp_dir().join(format!("rx-lan-no-overwrite-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("staged.part");
        let dst = dir.join("existing.txt");
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"original").unwrap();
        let err = move_across_volumes(&src, &dst).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&dst).unwrap(), b"original");
        let _ = fs::remove_dir_all(&dir);
    }
}
