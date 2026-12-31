//! Low-level `WM_COPYDATA` (`APPBARMSGDATAV2`) transport and saturated AppBar geometry.

use super::super::*;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{ERROR_TIMEOUT, FreeLibrary, GetLastError, SetLastError};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SMTO_BLOCK, SMTO_ERRORONEXIT};

type ShAllocShared = unsafe extern "system" fn(*const core::ffi::c_void, u32, u32) -> HANDLE;
type ShLockShared = unsafe extern "system" fn(HANDLE, u32) -> *mut core::ffi::c_void;
type ShUnlockShared = unsafe extern "system" fn(*mut core::ffi::c_void) -> i32;
type ShFreeShared = unsafe extern "system" fn(HANDLE, u32) -> i32;

pub(super) const APPBAR_DATA_V2_SIZE: u32 = 0x28;
pub(super) const TIMEOUT_MS: u32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SendOutcome {
    Ok,
    Failed,
    TimedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SendErr {
    Failed,
    TimedOut,
}

pub(crate) fn edge_code(edge: workarea::Edge) -> u32 {
    match edge {
        workarea::Edge::Left => ABE_LEFT,
        workarea::Edge::Top => ABE_TOP,
        workarea::Edge::Right => ABE_RIGHT,
        workarea::Edge::Bottom => ABE_BOTTOM,
    }
}

#[cfg(test)]
fn edge_idx(abe_edge: u32) -> Option<usize> {
    match abe_edge {
        ABE_LEFT => Some(0),
        ABE_TOP => Some(1),
        ABE_RIGHT => Some(2),
        ABE_BOTTOM => Some(3),
        _ => None,
    }
}

/// True when `actual`'s edge for `abe_edge` matches `want` exactly.
#[cfg(test)]
pub(crate) fn edge_matches(abe_edge: u32, want: [i32; 4], actual: [i32; 4]) -> bool {
    edge_idx(abe_edge).is_some_and(|i| want[i] == actual[i])
}

/// True when `actual` keeps at least `own`'s reserved strip on `abe_edge` (allowing co-located AppBars).
pub(crate) fn edge_covers(abe_edge: u32, own: [i32; 4], actual: [i32; 4]) -> bool {
    match abe_edge {
        ABE_LEFT => actual[0] >= own[0],
        ABE_TOP => actual[1] >= own[1],
        ABE_RIGHT => actual[2] <= own[2],
        ABE_BOTTOM => actual[3] <= own[3],
        _ => false,
    }
}

/// True when `cur_work` still respects every edge that `own_work` carved out of `mon`
/// (third-party AppBars may shrink `cur_work` further without counting as drift).
pub(crate) fn strip_intact(mon: [i32; 4], own_work: [i32; 4], cur_work: [i32; 4]) -> bool {
    (own_work[0] <= mon[0] || cur_work[0] >= own_work[0])
        && (own_work[1] <= mon[1] || cur_work[1] >= own_work[1])
        && (own_work[2] >= mon[2] || cur_work[2] <= own_work[2])
        && (own_work[3] >= mon[3] || cur_work[3] <= own_work[3])
}

pub(super) fn rect_thickness(code: u32, rc: [i32; 4]) -> i32 {
    match code {
        ABE_LEFT | ABE_RIGHT => rc[2].saturating_sub(rc[0]),
        ABE_TOP | ABE_BOTTOM => rc[3].saturating_sub(rc[1]),
        _ => 0,
    }
}

/// Work area on `mon` excluding the applied AppBar strip `rc` on `edge`.
pub(crate) fn work_excluding_bar([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, rc: [i32; 4]) -> [i32; 4] {
    match edge {
        workarea::Edge::Left => [rc[2], my, mr, mb],
        workarea::Edge::Right => [mx, my, rc[0], mb],
        workarea::Edge::Top => [mx, rc[3], mr, mb],
        workarea::Edge::Bottom => [mx, my, mr, rc[1]],
    }
}

/// Initial requested AppBar strip rectangle on `mon` for `edge` and thickness `strip`.
pub(crate) fn edge_rect([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, strip: i32) -> [i32; 4] {
    let s = strip.max(0);
    match edge {
        workarea::Edge::Left => [mx, my, mx.saturating_add(s).min(mr), mb],
        workarea::Edge::Right => [mr.saturating_sub(s).max(mx), my, mr, mb],
        workarea::Edge::Top => [mx, my, mr, my.saturating_add(s).min(mb)],
        workarea::Edge::Bottom => [mx, mb.saturating_sub(s).max(my), mr, mb],
    }
}

/// Applies `sane_edge` clamping to Explorer's `ABM_QUERYPOS` reply and restores exact `strip` thickness.
pub(crate) fn clamp_queried_rect([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, strip: i32, q: [i32; 4]) -> [i32; 4] {
    let cx = mr.saturating_sub(mx).max(0);
    let cy = mb.saturating_sub(my).max(0);
    let s = strip.max(0);
    match edge {
        workarea::Edge::Left => {
            let l = mx.saturating_add(sane_edge(q[0].saturating_sub(mx), cx)).min(mr);
            [l, my, l.saturating_add(s).min(mr), mb]
        }
        workarea::Edge::Right => {
            let r = mr.saturating_sub(sane_edge(mr.saturating_sub(q[2]), cx)).max(mx);
            [r.saturating_sub(s).max(mx), my, r, mb]
        }
        workarea::Edge::Top => {
            let t = my.saturating_add(sane_edge(q[1].saturating_sub(my), cy)).min(mb);
            [mx, t, mr, t.saturating_add(s).min(mb)]
        }
        workarea::Edge::Bottom => {
            let b = mb.saturating_sub(sane_edge(mb.saturating_sub(q[3]), cy)).max(my);
            [mx, b.saturating_sub(s).max(my), mr, b]
        }
    }
}

/// Packs `APPBARMSGDATAV2` in native pointer-width layout (0x40 bytes on 64-bit, 0x38 bytes on 32-bit).
pub(crate) fn pack_appbar_msg(hwnd: u32, callback: u32, edge: u32, rc: [i32; 4], message: u32, shared: usize, pid: u32) -> Vec<u8> {
    let mut d = vec![0u8; if size_of::<usize>() >= 8 { 0x40 } else { 0x38 }];
    d[0x00..0x04].copy_from_slice(&APPBAR_DATA_V2_SIZE.to_le_bytes());
    d[0x04..0x08].copy_from_slice(&hwnd.to_le_bytes());
    d[0x08..0x0C].copy_from_slice(&callback.to_le_bytes());
    d[0x0C..0x10].copy_from_slice(&edge.to_le_bytes());
    for (i, v) in rc.into_iter().enumerate() { d[0x10 + i * 4..0x14 + i * 4].copy_from_slice(&v.to_le_bytes()); }
    d[0x28..0x2C].copy_from_slice(&message.to_le_bytes());
    if size_of::<usize>() >= 8 {
        d[0x30..0x38].copy_from_slice(&(shared as u64).to_le_bytes());
        d[0x38..0x3C].copy_from_slice(&pid.to_le_bytes());
    } else {
        d[0x2C..0x30].copy_from_slice(&(shared as u32).to_le_bytes());
        d[0x30..0x34].copy_from_slice(&pid.to_le_bytes());
    }
    d
}

fn shlwapi_fns() -> Option<(ShAllocShared, ShLockShared, ShUnlockShared, ShFreeShared)> {
    static FNS: OnceLock<Option<(ShAllocShared, ShLockShared, ShUnlockShared, ShFreeShared)>> = OnceLock::new();
    *FNS.get_or_init(|| unsafe {
        let lib = LoadLibraryExW(wide("shlwapi.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() { return None; }
        let (Some(alloc), Some(lock), Some(unlock), Some(free)) = (
            GetProcAddress(lib, c"SHAllocShared".as_ptr().cast()),
            GetProcAddress(lib, c"SHLockShared".as_ptr().cast()),
            GetProcAddress(lib, c"SHUnlockShared".as_ptr().cast()),
            GetProcAddress(lib, c"SHFreeShared".as_ptr().cast()),
        ) else {
            FreeLibrary(lib);
            return None;
        };
        Some((
            std::mem::transmute::<_, ShAllocShared>(alloc),
            std::mem::transmute::<_, ShLockShared>(lock),
            std::mem::transmute::<_, ShUnlockShared>(unlock),
            std::mem::transmute::<_, ShFreeShared>(free),
        ))
    })
}

struct SharedAppBar {
    handle: HANDLE,
    owner_pid: u32,
    lock: ShLockShared,
    unlock: ShUnlockShared,
    free: ShFreeShared,
}

impl SharedAppBar {
    unsafe fn new(init: &[u8], target_pid: u32) -> Option<Self> {
        if init.len() < APPBAR_DATA_V2_SIZE as usize || target_pid == 0 { return None; }
        let (alloc, lock, unlock, free) = shlwapi_fns()?;
        let handle = alloc(init.as_ptr().cast(), APPBAR_DATA_V2_SIZE, target_pid);
        if handle.is_null() { return None; }
        Some(Self { handle, owner_pid: target_pid, lock, unlock, free })
    }

    unsafe fn read_rc(&self) -> Option<[i32; 4]> {
        let p = (self.lock)(self.handle, self.owner_pid);
        if p.is_null() { return None; }
        let b = p as *const u8;
        let rc = std::array::from_fn(|i| b.add(0x10 + i * 4).cast::<i32>().read_unaligned());
        (self.unlock)(p);
        Some(rc)
    }
}

impl Drop for SharedAppBar {
    fn drop(&mut self) { unsafe { (self.free)(self.handle, self.owner_pid); } }
}

unsafe fn send_raw(tray: HWND, hwnd: HWND, buf: &[u8]) -> SendOutcome {
    let cd = COPYDATASTRUCT { dwData: 0, cbData: buf.len() as u32, lpData: buf.as_ptr() as *mut _ };
    let mut res = 0usize;
    SetLastError(0);
    if SendMessageTimeoutW(tray, WM_COPYDATA, hwnd as WPARAM, &cd as *const COPYDATASTRUCT as LPARAM, SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT, TIMEOUT_MS, &mut res) != 0 {
        if res != 0 { SendOutcome::Ok } else { SendOutcome::Failed }
    } else if GetLastError() == ERROR_TIMEOUT {
        SendOutcome::TimedOut
    } else {
        SendOutcome::Failed
    }
}

pub(super) unsafe fn send_simple(tray: HWND, hwnd: HWND, callback: u32, message: u32) -> SendOutcome {
    let buf = pack_appbar_msg(hwnd as usize as u32, callback, 0, [0; 4], message, 0, std::process::id());
    send_raw(tray, hwnd, &buf)
}

pub(super) unsafe fn send_with_shared(tray: HWND, target_pid: u32, hwnd: HWND, callback: u32, edge: u32, rc: [i32; 4], message: u32) -> Result<[i32; 4], SendErr> {
    if target_pid == 0 || pid_of(tray) != target_pid { return Err(SendErr::Failed); }
    let init = pack_appbar_msg(hwnd as usize as u32, callback, edge, rc, message, 0, 0);
    let shared = SharedAppBar::new(&init[..APPBAR_DATA_V2_SIZE as usize], target_pid).ok_or(SendErr::Failed)?;
    // Re-check owner identity right before sending in case Explorer exited and the HWND was reused.
    if pid_of(tray) != target_pid { return Err(SendErr::Failed); }
    let buf = pack_appbar_msg(hwnd as usize as u32, callback, edge, rc, message, shared.handle as usize, shared.owner_pid);
    match send_raw(tray, hwnd, &buf) {
        SendOutcome::Ok => shared.read_rc().ok_or(SendErr::Failed),
        // Explorer may still be reading or writing the shared handle after a timeout; avoid freeing it underneath.
        SendOutcome::TimedOut => { std::mem::forget(shared); Err(SendErr::TimedOut) }
        SendOutcome::Failed => Err(SendErr::Failed),
    }
}

pub(super) unsafe fn live_tray() -> Option<(HWND, u32)> {
    let tray = crate::tray::find_other("Shell_TrayWnd");
    if tray.is_null() || IsWindow(tray) == 0 { return None; }
    let pid = pid_of(tray);
    (pid != 0 && pid != std::process::id()).then_some((tray, pid))
}

#[test]
fn shared_appbar_rejects_zero_target_pid() {
    let buf = [0u8; APPBAR_DATA_V2_SIZE as usize];
    assert!(unsafe { SharedAppBar::new(&buf, 0) }.is_none());
}
