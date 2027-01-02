//! Direct `WM_COPYDATA` (`APPBARMSGDATAV2`) AppBar registration with Explorer's `Shell_TrayWnd` (#3875).
//! Bypasses `SHAppBarMessage` (which routes to topbar's own `Shell_TrayWnd` first) so native Windows
//! snapping sees every bar's reserved strip without `SPI_SETWORKAREA` workarounds.

use super::*;
pub(crate) use super::edge_geometry::*;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{ERROR_TIMEOUT, GetLastError, SetLastError};
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::UI::WindowsAndMessaging::{SMTO_BLOCK, SMTO_ERRORONEXIT};

type ShAllocShared = unsafe extern "system" fn(*const core::ffi::c_void, u32, u32) -> HANDLE;
type ShLockShared = unsafe extern "system" fn(HANDLE, u32) -> *mut core::ffi::c_void;
type ShUnlockShared = unsafe extern "system" fn(*mut core::ffi::c_void) -> i32;
type ShFreeShared = unsafe extern "system" fn(HANDLE, u32) -> i32;

const APPBAR_DATA_V2_SIZE: u32 = 0x28;
const TIMEOUT_MS: u32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BarSlot { hwnd: isize, mon: [i32; 4], last_pos: Option<(u32, [i32; 4])> }

#[derive(Default)]
struct Slots { tray: isize, bars: Vec<BarSlot> }

impl Slots {
    fn sync_tray(&mut self, tray: isize) { if self.tray != tray { self.tray = tray; self.bars.clear(); } }
    fn has(&self, hwnd: isize) -> bool { self.bars.iter().any(|b| b.hwnd == hwnd) }
    fn insert(&mut self, hwnd: isize, mon: [i32; 4]) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) { slot.mon = mon; }
        else { self.bars.push(BarSlot { hwnd, mon, last_pos: None }); }
    }
    fn last_pos(&self, hwnd: isize) -> Option<(u32, [i32; 4])> { self.bars.iter().find(|b| b.hwnd == hwnd).and_then(|b| b.last_pos) }
    fn set_pos(&mut self, hwnd: isize, mon: [i32; 4], pos: (u32, [i32; 4])) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) { slot.mon = mon; slot.last_pos = Some(pos); }
    }
    fn invalidate_pos(&mut self, hwnd: isize) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) { slot.last_pos = None; }
    }
    fn remove(&mut self, hwnd: isize) -> bool {
        let before = self.bars.len();
        self.bars.retain(|b| b.hwnd != hwnd);
        self.bars.len() != before
    }
    fn manages_hwnd(&self, hwnd: isize) -> bool { self.bars.iter().any(|b| b.hwnd == hwnd && b.last_pos.is_some()) }
    fn manages_monitor(&self, mon: [i32; 4]) -> bool { self.bars.iter().any(|b| b.mon == mon && b.last_pos.is_some()) }
}

thread_local! {
    static SLOTS: RefCell<Slots> = RefCell::new(Slots::default());
}

/// Always on so primary and secondary bars register directly with Explorer (#5052).
/// Falls back to `SHAppBarMessage` / `SPI_SETWORKAREA`; `Opt::WinSnap` only suspends drag snapping.
pub(crate) fn enabled() -> bool { true }

pub(crate) fn edge_code(edge: workarea::Edge) -> u32 {
    match edge {
        workarea::Edge::Left => ABE_LEFT,
        workarea::Edge::Top => ABE_TOP,
        workarea::Edge::Right => ABE_RIGHT,
        workarea::Edge::Bottom => ABE_BOTTOM,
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
        let alloc = GetProcAddress(lib, c"SHAllocShared".as_ptr().cast())?;
        let lock = GetProcAddress(lib, c"SHLockShared".as_ptr().cast())?;
        let unlock = GetProcAddress(lib, c"SHUnlockShared".as_ptr().cast())?;
        let free = GetProcAddress(lib, c"SHFreeShared".as_ptr().cast())?;
        Some((
            std::mem::transmute::<_, ShAllocShared>(alloc),
            std::mem::transmute::<_, ShLockShared>(lock),
            std::mem::transmute::<_, ShUnlockShared>(unlock),
            std::mem::transmute::<_, ShFreeShared>(free),
        ))
    })
}

struct SharedAppBar { handle: HANDLE, owner_pid: u32, lock: ShLockShared, unlock: ShUnlockShared, free: ShFreeShared }

impl SharedAppBar {
    unsafe fn new(init: &[u8], target_pid: u32) -> Option<Self> {
        if init.len() < APPBAR_DATA_V2_SIZE as usize { return None; }
        let (alloc, lock, unlock, free) = shlwapi_fns()?;
        // Allocate in Explorer's PID so unelevated Explorer can lock it; bail if PID is unknown.
        if target_pid == 0 { return None; }
        let owner_pid = target_pid;
        let handle = alloc(init.as_ptr().cast(), APPBAR_DATA_V2_SIZE, owner_pid);
        if handle.is_null() { return None; }
        Some(Self { handle, owner_pid, lock, unlock, free })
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum SendOutcome { Ok, Failed, TimedOut }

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

unsafe fn send_simple_outcome(tray: HWND, hwnd: HWND, callback: u32, message: u32) -> SendOutcome {
    let buf = pack_appbar_msg(hwnd as usize as u32, callback, 0, [0; 4], message, 0, std::process::id());
    send_raw(tray, hwnd, &buf)
}
unsafe fn send_simple(tray: HWND, hwnd: HWND, callback: u32, message: u32) -> bool { send_simple_outcome(tray, hwnd, callback, message) == SendOutcome::Ok }

unsafe fn send_with_shared(tray: HWND, hwnd: HWND, callback: u32, edge: u32, rc: [i32; 4], message: u32) -> Option<[i32; 4]> {
    let init = pack_appbar_msg(hwnd as usize as u32, callback, edge, rc, message, 0, 0);
    let shared = SharedAppBar::new(&init[..APPBAR_DATA_V2_SIZE as usize], pid_of(tray))?;
    let buf = pack_appbar_msg(hwnd as usize as u32, callback, edge, rc, message, shared.handle as usize, shared.owner_pid);
    match send_raw(tray, hwnd, &buf) {
        SendOutcome::Ok => shared.read_rc(),
        // Explorer may still be reading or writing the shared handle after a timeout; avoid freeing it underneath.
        SendOutcome::TimedOut => { std::mem::forget(shared); None }
        SendOutcome::Failed => None,
    }
}

unsafe fn live_tray() -> Option<HWND> {
    let tray = crate::tray::find_other("Shell_TrayWnd");
    (!tray.is_null() && IsWindow(tray) != 0).then_some(tray)
}

unsafe fn ensure_registered(tray: HWND, hwnd: HWND, callback: u32, mon: [i32; 4]) -> bool {
    if SLOTS.with_borrow_mut(|s| { s.sync_tray(tray as isize); s.has(hwnd as isize) }) { return true; }
    // If the bar was previously registered via legacy SHAppBarMessage,
    // remove the stale entry once and retry ABM_NEW cleanly.
    let ok = match send_simple_outcome(tray, hwnd, callback, ABM_NEW) {
        SendOutcome::Ok => true, SendOutcome::TimedOut => false,
        SendOutcome::Failed => send_simple(tray, hwnd, 0, ABM_REMOVE) && send_simple(tray, hwnd, callback, ABM_NEW),
    };
    if ok { SLOTS.with_borrow_mut(|s| s.insert(hwnd as isize, mon)); }
    ok
}

/// Registers (if needed) and positions `hwnd` directly with Explorer's `Shell_TrayWnd`.
/// Returns `Some(applied_bar_rect)` on success, or `None` when Explorer is absent or rejects the call.
pub(crate) unsafe fn sync_bar(hwnd: HWND, callback: u32, mon: [i32; 4], edge: workarea::Edge, strip: i32) -> Option<[i32; 4]> {
    if !enabled() || hwnd.is_null() || strip <= 0 { return None; }
    let tray = live_tray()?;
    if !ensure_registered(tray, hwnd, callback, mon) { return None; }
    let code = edge_code(edge);
    let queried = send_with_shared(tray, hwnd, callback, code, edge_rect(mon, edge, strip), ABM_QUERYPOS)?;
    let want = strip_after_queried(mon, edge, strip, queried, hidden_stock_strip(mon, edge));
    let own_work = work_excluding_bar(mon, edge, want);
    if SLOTS.with_borrow(|s| s.last_pos(hwnd as isize)) == Some((code, want))
        && current_work_area(mon).is_some_and(|cur| strip_intact(mon, own_work, cur))
    {
        SLOTS.with_borrow_mut(|s| s.set_pos(hwnd as isize, mon, (code, want)));
        return Some(want);
    }
    let Some(applied) = send_with_shared(tray, hwnd, callback, code, want, ABM_SETPOS) else {
        let _ = send_simple(tray, hwnd, 0, ABM_REMOVE);
        SLOTS.with_borrow_mut(|s| { s.remove(hwnd as isize); });
        return None;
    };
    let final_rc = clamp_queried_rect(mon, edge, strip, applied);
    SLOTS.with_borrow_mut(|s| s.set_pos(hwnd as isize, mon, (code, final_rc)));
    Some(final_rc)
}

/// Unregisters `hwnd` directly from Explorer if tracked. Returns `true` if `hwnd` was managed by Explorer.
pub(crate) unsafe fn remove(hwnd: HWND) -> bool {
    if hwnd.is_null() { return false; }
    let (tray, was) = SLOTS.with_borrow_mut(|s| (s.tray as HWND, s.remove(hwnd as isize)));
    if was && !tray.is_null() && IsWindow(tray) != 0 {
        let _ = send_simple(tray, hwnd, 0, ABM_REMOVE);
        return true;
    }
    false
}

/// Unregisters every tracked bar (primary and secondary) from Explorer.
pub(crate) unsafe fn remove_all() {
    let (tray, bars) = SLOTS.with_borrow_mut(|s| { let t = s.tray as HWND; s.tray = 0; (t, std::mem::take(&mut s.bars)) });
    if !tray.is_null() && IsWindow(tray) != 0 {
        for slot in bars { let _ = send_simple(tray, slot.hwnd as HWND, 0, ABM_REMOVE); }
    }
}

unsafe fn current_work_area(mon: [i32; 4]) -> Option<[i32; 4]> {
    let r = RECT { left: mon[0], top: mon[1], right: mon[2], bottom: mon[3] };
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    (GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut mi) != 0)
        .then_some([mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom])
}

/// Clears cached AppBar coordinates for `hwnd` so the next `sync_bar` re-sends `ABM_SETPOS`.
pub(crate) fn invalidate_pos(hwnd: HWND) {
    if !hwnd.is_null() { SLOTS.with_borrow_mut(|s| s.invalidate_pos(hwnd as isize)); }
}

pub(crate) fn has_any() -> bool { SLOTS.with_borrow(|s| !s.bars.is_empty()) }

unsafe fn tracked_tray_alive() -> bool {
    let tray = SLOTS.with_borrow(|s| s.tray as HWND);
    !tray.is_null() && IsWindow(tray) != 0
}

pub(crate) unsafe fn manages_hwnd(hwnd: HWND) -> bool {
    enabled() && !hwnd.is_null() && tracked_tray_alive() && SLOTS.with_borrow(|s| s.manages_hwnd(hwnd as isize))
}

pub(crate) unsafe fn manages_monitor(mon: [i32; 4]) -> bool {
    enabled() && tracked_tray_alive() && SLOTS.with_borrow(|s| s.manages_monitor(mon))
}

#[cfg(test)]
#[path = "explorer_appbar_tests.rs"]
mod tests;
