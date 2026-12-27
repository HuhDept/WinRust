//! The desktop's icons, read on loader threads: at a sign-in the shell needs up to a second for one of them, and the desktop
//! stood still until it had them all. Until an icon arrives the desktop draws the one it had last: in this run
//! (`LAST`), or in the run before, from %LOCALAPPDATA%\WinRust\desk-icons.bin.
#![allow(unsafe_op_in_unsafe_fn)]

use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet, VecDeque}, path::{Path, PathBuf}, ptr, sync::{Condvar, LazyLock, Mutex}};
use windows_sys::Win32::Graphics::GdiPlus::{GdipCreateBitmapFromScan0, GdipDisposeImage, GpBitmap, GpImage};
use winrust_common::pictures::{self, Kept, Pictures};
use crate::{ST, desk_alpha, desk_icons::{self, PX_PARGB}, rowicons::ICON_ASKED, wm};

const FILE: &str = "desk-icons.bin";
const THREADS: usize = 4; // one slow icon must not hold up the others

struct Job { main: isize, dir: PathBuf, name: String, is_dir: bool, px: i32 }

/// A loader's answer, posted to the desktop window.
pub(crate) struct PicResult { dir: PathBuf, name: String, is_dir: bool, px: i32, icon: i32, buf: Option<Box<[u32]>> }

/// A picture of the last run, made into a bitmap when it is drawn first.
struct Old { px: i32, buf: Box<[u32]>, gp: Cell<*mut GpBitmap> }
impl Drop for Old {
    fn drop(&mut self) { if !self.gp.get().is_null() { unsafe { GdipDisposeImage(self.gp.get() as *mut GpImage); } } }
}

thread_local! {
    static OLD: RefCell<HashMap<PathBuf, Old>> = RefCell::new(HashMap::new());
    static LAST: RefCell<HashMap<PathBuf, i32>> = RefCell::new(HashMap::new()); // system icon index
    static ON_DISK: RefCell<HashMap<PathBuf, u64>> = RefCell::new(HashMap::new()); // what the file has, as hashes
    static NEW: RefCell<Pictures> = RefCell::new(Pictures::new()); // goes to the file when nothing is on its way any more
    static PENDING: Cell<usize> = const { Cell::new(0) };
    static FIRST: Cell<bool> = const { Cell::new(true) };
}

struct Queue { jobs: VecDeque<Job>, waiting: HashSet<PathBuf>, running: bool }
static WORK: LazyLock<Mutex<Queue>> = LazyLock::new(|| Mutex::new(Queue { jobs: VecDeque::new(), waiting: HashSet::new(), running: false }));
static MORE: Condvar = Condvar::new();

fn key(path: &Path) -> Vec<u16> { path.to_string_lossy().encode_utf16().collect() }

fn hash(px: i32, buf: &[u32]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (px, buf).hash(&mut h);
    h.finish()
}

fn to_kept(px: i32, buf: &[u32]) -> Kept { Kept { asked: px, w: px, h: px, px: buf.iter().flat_map(|p| p.to_le_bytes()).collect() } }

fn of_kept(k: &Kept) -> Option<Box<[u32]>> {
    (k.w == k.asked && k.h == k.asked && k.px.len() == (k.w * k.h * 4) as usize)
        .then(|| k.px.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

/// Reads the pictures of the last run; before the desktop draws first.
pub(crate) fn begin() { take_old(pictures::load(FILE)); }

fn take_old(all: Pictures) {
    for (path, k) in all {
        let Some(buf) = of_kept(&k) else { continue };
        let path = PathBuf::from(String::from_utf16_lossy(&path));
        ON_DISK.with_borrow_mut(|m| m.insert(path.clone(), hash(k.asked, &buf)));
        OLD.with_borrow_mut(|m| m.insert(path, Old { px: k.asked, buf, gp: Cell::new(ptr::null_mut()) }));
    }
}

/// The system icon `path` had last in this run, -1 when it is not known.
pub(crate) fn last(path: &Path) -> i32 { LAST.with_borrow(|m| m.get(path).copied().unwrap_or(-1)) }

/// The last run's picture of `path`; null when there is none of this size.
pub(crate) unsafe fn old(path: &Path, px: i32) -> *mut GpBitmap {
    OLD.with_borrow(|m| {
        let Some(o) = m.get(path).filter(|o| o.px == px) else { return ptr::null_mut() };
        if o.gp.get().is_null() {
            let mut gp = ptr::null_mut();
            if GdipCreateBitmapFromScan0(px, px, px * 4, PX_PARGB, o.buf.as_ptr() as *mut u8, &mut gp) == 0 { o.gp.set(gp); }
        }
        o.gp.get()
    })
}

/// Asks the loaders for the icon of `dir`\`name`. False when there is no loader: the caller reads it itself then.
pub(crate) fn ask(main: isize, dir: &Path, name: &str, is_dir: bool, px: i32) -> bool {
    let mut q = WORK.lock().unwrap_or_else(|e| e.into_inner());
    if !q.running {
        q.running = (0..THREADS).filter(|_| std::thread::Builder::new().spawn(load).is_ok()).count() > 0;
        if !q.running { return false; }
    }
    // the same one still waits its turn: that answer serves both
    if q.waiting.insert(dir.join(name)) {
        q.jobs.push_back(Job { main, dir: dir.to_path_buf(), name: name.into(), is_dir, px });
        PENDING.set(PENDING.get() + 1);
        MORE.notify_one();
    }
    true
}

fn load() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    loop {
        let job = {
            let mut q = WORK.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(j) = q.jobs.pop_front() { q.waiting.remove(&j.dir.join(&j.name)); break j; }
                q = MORE.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let Job { main, dir, name, is_dir, px } = job;
        let icon = crate::icon_of(&dir.join(&name), is_dir);
        let buf = if icon >= 0 { unsafe { desk_icons::icon_pixels(icon, px) } } else { None };
        let _ = wm::DESKPIC.post(main, PicResult { dir, name, is_dir, px, icon, buf });
    }
}

/// An icon has arrived (UI thread).
pub(crate) unsafe fn on_result(list: *mut core::ffi::c_void, res: PicResult) {
    let path = res.dir.join(&res.name);
    ST.with(|c| if let Ok(mut st) = c.try_borrow_mut() && st.dir == res.dir {
        let row = st.rows.iter_mut().find(|r| !r.hdr && r.dir == res.is_dir && r.name == res.name);
        if let Some(r) = row { r.icon = res.icon.max(0); } // the shell always gives one; 0 is its plain file
    });
    LAST.with_borrow_mut(|m| m.insert(path.clone(), res.icon.max(0)));
    if let Some(buf) = res.buf {
        if ON_DISK.with_borrow(|m| m.get(&path) != Some(&hash(res.px, &buf))) {
            ON_DISK.with_borrow_mut(|m| m.insert(path.clone(), hash(res.px, &buf)));
            NEW.with_borrow_mut(|m| m.insert(key(&path), to_kept(res.px, &buf)));
        }
        desk_icons::put(res.icon, res.px, buf);
    }
    desk_alpha::request_render(list);
    PENDING.set(PENDING.get().saturating_sub(1));
    if PENDING.get() > 0 { return; }
    if FIRST.replace(false) { winrust_common::startlog::mark("desktop", "icons read"); }
    let new = NEW.take();
    if !new.is_empty() && !cfg!(test) { std::thread::spawn(move || keep(new)); }
}

/// Puts `new` into the file, and takes out what is no longer on the desktop.
fn keep(new: Pictures) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(file) = pictures::file(FILE) else { return };
    let mut all = pictures::load(FILE);
    all.extend(new);
    all.retain(|p, _| { let p = String::from_utf16_lossy(p); special(&p) || Path::new(&p).exists() });
    let _ = pictures::save(&file, &all);
}

/// The bin and the other rows that are no files.
fn special(path: &str) -> bool { Path::new(path).file_name().is_some_and(|n| crate::is_special_row(&n.to_string_lossy())) || path.contains("::{") }

/// The rows without an icon, with what stands in for each; every one of them is asked for once.
pub(crate) fn fill(main: isize, dir: &Path, px: i32, rows: &mut [(String, String, bool, bool, i32)]) {
    if rows.iter().all(|r| r.4 >= 0 || r.3) { return OLD.with_borrow_mut(|m| m.clear()); } // none is drawn from now on
    let mut asked = HashSet::new();
    for (name, _, is_dir, _, icon) in rows.iter_mut().filter(|r| r.4 < 0 && !r.3) {
        let path = dir.join(name.as_str());
        if *icon != ICON_ASKED {
            if ask(main, dir, name, *is_dir, px) { asked.insert(name.clone()); } else { *icon = crate::icon_of(&path, *is_dir); continue; }
        }
        *icon = last(&path);
    }
    ST.with(|c| if let Ok(mut st) = c.try_borrow_mut() && st.dir == dir {
        st.rows.iter_mut().filter(|r| r.icon == -1 && !r.hdr && asked.contains(&r.name)).for_each(|r| r.icon = ICON_ASKED);
    });
}

#[cfg(test)]
#[path = "desk_pics_tests.rs"]
mod tests;
