//! Direct `WM_COPYDATA` (`APPBARMSGDATAV2`) AppBar registration and taskbar state queries with
//! Explorer's `Shell_TrayWnd` (#3875, #5006).
//! Bypasses `SHAppBarMessage` (which routes to topbar's own `Shell_TrayWnd` first) so native Windows
//! snapping sees every bar's reserved strip without `SPI_SETWORKAREA` workarounds or `SMTO_BLOCK`
//! cross-process deadlocks.

use super::*;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{ERROR_TIMEOUT, GetLastError, SetLastError};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::UI::WindowsAndMessaging::SMTO_ERRORONEXIT;

mod state;
#[cfg(test)]
use state::{APPBAR_DATA_V2_SIZE, BUSY_COOLDOWN_MS, FALLBACK_AFTER_TIMEOUTS, STATE_TIMEOUT_MS, Slots, TIMEOUT_MS, taskbar_state_timeout_ms};
#[cfg(not(test))]
use state::{APPBAR_DATA_V2_SIZE, Slots, TIMEOUT_MS, taskbar_state_timeout_ms};
pub(crate) use state::{
    SyncResult, clamp_queried_rect, edge_code, edge_rect, pack_appbar_msg, pack_appbar_msg_full,
    strip_intact, work_excluding_bar,
};

type ShAllocShared = unsafe extern "system" fn(*const core::ffi::c_void, u32, u32) -> HANDLE;
type ShLockShared = unsafe extern "system" fn(HANDLE, u32) -> *mut core::ffi::c_void;
type ShUnlockShared = unsafe extern "system" fn(*mut core::ffi::c_void) -> i32;
type ShFreeShared = unsafe extern "system" fn(HANDLE, u32) -> i32;

// Never pass SMTO_BLOCK: Explorer's ABM_SETPOS / ABM_SETSTATE synchronously broadcasts
// WM_SETTINGCHANGE back to topbar's windows, which deadlocks our UI thread under SMTO_BLOCK (#5006).
// Incoming WM_SETTINGCHANGE / ABN_POSCHANGED are safely short-circuited by `PlacementGuard`.
const SEND_FLAGS: u32 = SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT;

thread_local! {
    static SLOTS: RefCell<Slots> = RefCell::new(Slots::default());
}

/// Always on so primary and secondary bars register directly with Explorer (#5052).
/// Falls back to `SPI_SETWORKAREA`; `Opt::WinSnap` only suspends drag snapping.
pub(crate) fn enabled() -> bool { true }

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
enum SendOutcome { Ok(usize), Failed, TimedOut }

#[derive(Clone, Copy, PartialEq, Eq)]
enum SharedOutcome { Ok([i32; 4]), Rejected, TimedOut }

#[derive(Clone, Copy, PartialEq, Eq)]
enum RegisterOutcome { Ok, Rejected, TimedOut }

unsafe fn send_raw(tray: HWND, hwnd: HWND, buf: &[u8], timeout_ms: u32) -> SendOutcome {
    let cd = COPYDATASTRUCT { dwData: 0, cbData: buf.len() as u32, lpData: buf.as_ptr() as *mut _ };
    let mut res = 0usize;
    SetLastError(0);
    if SendMessageTimeoutW(tray, WM_COPYDATA, hwnd as WPARAM, &cd as *const COPYDATASTRUCT as LPARAM, SEND_FLAGS, timeout_ms, &mut res) != 0 {
        SendOutcome::Ok(res)
    } else if GetLastError() == ERROR_TIMEOUT {
        SendOutcome::TimedOut
    } else {
        SendOutcome::Failed
    }
}

unsafe fn send_simple(tray: HWND, hwnd: HWND, callback: u32, message: u32) -> SendOutcome {
    let buf = pack_appbar_msg(hwnd as usize as u32, callback, 0, [0; 4], message, 0, std::process::id());
    send_raw(tray, hwnd, &buf, TIMEOUT_MS)
}

unsafe fn send_with_shared(tray: HWND, hwnd: HWND, callback: u32, edge: u32, rc: [i32; 4], message: u32) -> SharedOutcome {
    let init = pack_appbar_msg(hwnd as usize as u32, callback, edge, rc, message, 0, 0);
    let Some(shared) = SharedAppBar::new(&init[..APPBAR_DATA_V2_SIZE as usize], pid_of(tray)) else {
        return SharedOutcome::Rejected;
    };
    let buf = pack_appbar_msg(hwnd as usize as u32, callback, edge, rc, message, shared.handle as usize, shared.owner_pid);
    match send_raw(tray, hwnd, &buf, TIMEOUT_MS) {
        SendOutcome::Ok(res) if res != 0 => shared.read_rc().map_or(SharedOutcome::Rejected, SharedOutcome::Ok),
        // Explorer may still be reading or writing the shared handle after a timeout; avoid freeing it underneath.
        SendOutcome::TimedOut => { std::mem::forget(shared); SharedOutcome::TimedOut }
        SendOutcome::Ok(_) | SendOutcome::Failed => SharedOutcome::Rejected,
    }
}

unsafe fn live_tray() -> Option<HWND> {
    let tray = crate::tray::find_other("Shell_TrayWnd");
    (!tray.is_null() && IsWindow(tray) != 0).then_some(tray)
}

pub(crate) unsafe fn has_live_tray() -> bool { live_tray().is_some() }

/// True while a live Explorer `Shell_TrayWnd` is in busy cooldown after an IPC timeout.
pub(crate) unsafe fn is_busy() -> bool {
    let Some(tray) = live_tray() else { return false; };
    let now = now_ms();
    SLOTS.with_borrow_mut(|s| { s.sync_tray(tray as isize); s.is_busy(now) })
}

/// True once Explorer has timed out across `FALLBACK_AFTER_TIMEOUTS` consecutive cooldown cycles.
pub(crate) fn allows_spi_fallback() -> bool {
    SLOTS.with_borrow(Slots::allows_spi_fallback)
}

unsafe fn note_timeout() -> SyncResult {
    let now = now_ms();
    SLOTS.with_borrow_mut(|s| { s.note_timeout(now); s.timeout_result() })
}

unsafe fn note_responsive() {
    SLOTS.with_borrow_mut(Slots::note_responsive);
}

unsafe fn ensure_registered(tray: HWND, hwnd: HWND, callback: u32, mon: [i32; 4]) -> RegisterOutcome {
    if SLOTS.with_borrow_mut(|s| { s.sync_tray(tray as isize); s.has(hwnd as isize) }) {
        return RegisterOutcome::Ok;
    }
    // If the bar was previously registered via a stale entry, remove once and retry ABM_NEW cleanly.
    let res = match send_simple(tray, hwnd, callback, ABM_NEW) {
        SendOutcome::Ok(r) if r != 0 => RegisterOutcome::Ok,
        SendOutcome::TimedOut => { let _ = note_timeout(); RegisterOutcome::TimedOut }
        SendOutcome::Ok(_) | SendOutcome::Failed => match send_simple(tray, hwnd, 0, ABM_REMOVE) {
            SendOutcome::TimedOut => { let _ = note_timeout(); RegisterOutcome::TimedOut }
            SendOutcome::Ok(r) if r != 0 => match send_simple(tray, hwnd, callback, ABM_NEW) {
                SendOutcome::Ok(r) if r != 0 => RegisterOutcome::Ok,
                SendOutcome::TimedOut => { let _ = note_timeout(); RegisterOutcome::TimedOut }
                SendOutcome::Ok(_) | SendOutcome::Failed => RegisterOutcome::Rejected,
            },
            SendOutcome::Ok(_) | SendOutcome::Failed => RegisterOutcome::Rejected,
        },
    };
    if res == RegisterOutcome::Ok {
        note_responsive();
        SLOTS.with_borrow_mut(|s| s.insert(hwnd as isize, mon));
    }
    res
}

/// Registers (if needed) and positions `hwnd` directly with Explorer's `Shell_TrayWnd`.
pub(crate) unsafe fn sync_bar(hwnd: HWND, callback: u32, mon: [i32; 4], edge: workarea::Edge, strip: i32) -> SyncResult {
    if !enabled() || hwnd.is_null() || strip <= 0 { return SyncResult::Rejected; }
    let Some(tray) = live_tray() else { return SyncResult::NoExplorer; };
    let now = now_ms();
    if let Some(busy_res) = SLOTS.with_borrow_mut(|s| { s.sync_tray(tray as isize); s.is_busy(now).then(|| s.timeout_result()) }) {
        return busy_res;
    }
    let _guard = PlacementGuard::enter();
    match ensure_registered(tray, hwnd, callback, mon) {
        RegisterOutcome::Ok => {}
        RegisterOutcome::TimedOut => return SLOTS.with_borrow(Slots::timeout_result),
        RegisterOutcome::Rejected => return SyncResult::Rejected,
    }
    let code = edge_code(edge);
    let queried = match send_with_shared(tray, hwnd, callback, code, edge_rect(mon, edge, strip), ABM_QUERYPOS) {
        SharedOutcome::Ok(rc) => { note_responsive(); rc }
        SharedOutcome::TimedOut => return note_timeout(),
        SharedOutcome::Rejected => return SyncResult::Rejected,
    };
    let want = clamp_queried_rect(mon, edge, strip, queried);
    let own_work = work_excluding_bar(mon, edge, want);
    if SLOTS.with_borrow(|s| s.last_pos(hwnd as isize)) == Some((code, want))
        && current_work_area(mon).is_some_and(|cur| strip_intact(mon, own_work, cur))
    {
        SLOTS.with_borrow_mut(|s| s.set_pos(hwnd as isize, mon, (code, want)));
        return SyncResult::Applied(want);
    }
    let applied = match send_with_shared(tray, hwnd, callback, code, want, ABM_SETPOS) {
        SharedOutcome::Ok(rc) => { note_responsive(); rc }
        // Never send ABM_REMOVE on timeout: Explorer may still be finishing ABM_SETPOS, and removing
        // it right after would bounce rcWork back to full screen and stack another 300 ms stall (#5006).
        SharedOutcome::TimedOut => return note_timeout(),
        SharedOutcome::Rejected => {
            let _ = send_simple(tray, hwnd, 0, ABM_REMOVE);
            SLOTS.with_borrow_mut(|s| { s.remove(hwnd as isize); });
            return SyncResult::Rejected;
        }
    };
    let final_rc = clamp_queried_rect(mon, edge, strip, applied);
    SLOTS.with_borrow_mut(|s| s.set_pos(hwnd as isize, mon, (code, final_rc)));
    SyncResult::Applied(final_rc)
}

/// Queries Explorer's taskbar state (`ABM_GETSTATE`) directly, returning `None` on timeout or error
/// so callers never misread a timeout as mode `0` and trigger spurious `ABM_SETSTATE` toggles.
/// Set `force = true` on startup/restore to bypass busy cooldown and use the full 300 ms timeout.
pub(crate) unsafe fn get_taskbar_state(target: HWND, force: bool) -> Option<usize> {
    let tray = live_tray()?;
    let now = now_ms();
    if SLOTS.with_borrow_mut(|s| { s.sync_tray(tray as isize); !force && s.is_busy(now) }) {
        return None;
    }
    let buf = pack_appbar_msg_full(target as usize as u32, 0, 0, [0; 4], 0, ABM_GETSTATE, 0, std::process::id());
    match send_raw(tray, target, &buf, taskbar_state_timeout_ms(false, force)) {
        SendOutcome::Ok(state) => { note_responsive(); Some(state) }
        SendOutcome::TimedOut => { let _ = note_timeout(); None }
        SendOutcome::Failed => None,
    }
}

/// Sets Explorer's taskbar state (`ABM_SETSTATE`) directly with the full 300 ms timeout. Set
/// `force = true` on shutdown/restore so the busy cooldown never skips restoring the user's mode.
pub(crate) unsafe fn set_taskbar_state(target: HWND, state: usize, force: bool) -> bool {
    let Some(tray) = live_tray() else { return false; };
    let now = now_ms();
    if SLOTS.with_borrow_mut(|s| { s.sync_tray(tray as isize); !force && s.is_busy(now) }) {
        return false;
    }
    let _guard = PlacementGuard::enter();
    let buf = pack_appbar_msg_full(target as usize as u32, 0, 0, [0; 4], state as i64, ABM_SETSTATE, 0, std::process::id());
    match send_raw(tray, target, &buf, taskbar_state_timeout_ms(true, force)) {
        SendOutcome::Ok(_) => { note_responsive(); true }
        SendOutcome::TimedOut => { let _ = note_timeout(); false }
        SendOutcome::Failed => false,
    }
}

/// Unregisters `hwnd` directly from Explorer if tracked. Returns `true` if `hwnd` was managed by Explorer.
pub(crate) unsafe fn remove(hwnd: HWND) -> bool {
    if hwnd.is_null() { return false; }
    let (tray, was) = SLOTS.with_borrow_mut(|s| (s.tray as HWND, s.remove(hwnd as isize)));
    if was && !tray.is_null() && IsWindow(tray) != 0 {
        let _guard = PlacementGuard::enter();
        let _ = send_simple(tray, hwnd, 0, ABM_REMOVE);
        return true;
    }
    false
}

/// Unregisters every tracked bar (primary and secondary) from Explorer.
pub(crate) unsafe fn remove_all() {
    let (tray, bars) = SLOTS.with_borrow_mut(|s| {
        let t = s.tray as HWND;
        s.tray = 0; s.busy_until = 0; s.consecutive_timeouts = 0;
        (t, std::mem::take(&mut s.bars))
    });
    if !tray.is_null() && IsWindow(tray) != 0 {
        let _guard = PlacementGuard::enter();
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

pub(crate) unsafe fn tracks_hwnd(hwnd: HWND) -> bool {
    enabled() && !hwnd.is_null() && tracked_tray_alive() && SLOTS.with_borrow(|s| s.tracks_hwnd(hwnd as isize))
}

pub(crate) unsafe fn tracks_monitor(mon: [i32; 4]) -> bool {
    enabled() && tracked_tray_alive() && SLOTS.with_borrow(|s| s.tracks_monitor(mon))
}

#[cfg(test)]
#[path = "explorer_appbar_tests.rs"]
mod tests;
