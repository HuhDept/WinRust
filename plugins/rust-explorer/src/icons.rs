//! Phase 8.3: the UI thread never calls SHGetFileInfoW. Rows show a placeholder immediately and a
//! background worker resolves the real system image index for exactly the rows the lists ask for
//! (the visible ones), posting WM_APP_ICON_READY back to the window that queued them.
#![allow(unsafe_op_in_unsafe_fn)]
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// worker -> window: lp = Box<(era: u32, row: usize, sys_idx: i32)>.
pub const WM_APP_ICON_READY: u32 = WM_APP + 11;

const LVM_UPDATE: u32 = 0x1000 + 21; // LVM_FIRST + 21: redraw one item

struct Msg {
    reply: isize, // the window owning the rows; receives WM_APP_ICON_READY
    list: isize,  // the list view whose row gets redrawn
    era: u32,
    row: usize,
    path: PathBuf,
    dir: bool,
}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();
static SYS_IL: OnceLock<isize> = OnceLock::new();
static IN_FLIGHT: Mutex<Vec<(isize, u32, usize)>> = Mutex::new(Vec::new());

fn in_flight() -> std::sync::MutexGuard<'static, Vec<(isize, u32, usize)>> {
    IN_FLIGHT.lock().unwrap()
}

/// The process-wide small system image list, prefetched off the UI thread at startup.
pub fn sys_il() -> Option<isize> {
    SYS_IL.get().copied()
}

/// Queue one visible row: a placeholder now, WM_APP_ICON_READY with the system index later.
pub fn queue_row(reply: isize, list: isize, era: u32, row: usize, path: PathBuf, dir: bool) {
    {
        let mut f = in_flight();
        if f.contains(&(list, era, row)) {
            return; // already queued: one shell lookup per row per listing
        }
        f.push((list, era, row));
        if f.len() > 8192 {
            f.clear(); // a listing long gone: era checks drop its replies anyway
        }
    }
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg {
            reply,
            list,
            era,
            row,
            path,
            dir,
        });
    }
}

/// Called once from main(): prefetches the system image list and runs the worker.
pub fn start() {
    let (tx, rx): (Sender<Msg>, Receiver<Msg>) = std::sync::mpsc::channel();
    let _ = TX.set(tx);
    let _ = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .name("icons".into())
        .spawn(move || {
            // prefetch the small system image list without touching the UI thread
            let mut fi: windows_sys::Win32::UI::Shell::SHFILEINFOW = unsafe { std::mem::zeroed() };
            let root: Vec<u16> = "C:\\".encode_utf16().chain([0]).collect();
            let il = unsafe {
                windows_sys::Win32::UI::Shell::SHGetFileInfoW(
                    root.as_ptr(),
                    0,
                    &mut fi,
                    size_of::<windows_sys::Win32::UI::Shell::SHFILEINFOW>() as u32,
                    windows_sys::Win32::UI::Shell::SHGFI_SYSICONINDEX
                        | windows_sys::Win32::UI::Shell::SHGFI_SMALLICON,
                )
            };
            if il != 0 {
                let _ = SYS_IL.set(il as isize);
            }
            for m in rx {
                let idx = crate::icon_of(&m.path, m.dir);
                let fresh = in_flight()
                    .iter()
                    .position(|k| *k == (m.list, m.era, m.row))
                    .map(|p| in_flight().remove(p))
                    .is_some();
                if !fresh || idx < 0 {
                    continue;
                }
                let payload = Box::into_raw(Box::new((m.era, m.row, idx)));
                unsafe { PostMessageW(m.reply as _, WM_APP_ICON_READY, 0, payload as isize) };
            }
        })
        .ok();
}

/// Unpacks a WM_APP_ICON_READY payload. Returns None for a stale listing (era moved on).
pub fn take_ready(lp: isize, era_now: u32) -> Option<(usize, i32)> {
    let (era, row, idx) = unsafe { *Box::from_raw(lp as *mut (u32, usize, i32)) };
    (era == era_now).then_some((row, idx))
}

/// Redraws one item and its list: cheap, and the row already carries the resolved icon.
pub fn invalidate_row(list: isize, row: usize) {
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(list as _, LVM_UPDATE, row, 0);
    }
}
