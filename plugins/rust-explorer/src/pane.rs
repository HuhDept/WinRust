//! Split view: a folder window (the *host*) embeds a second rust-explorer window as a
//! child window created by another process. The two sides keep their own tabs, history,
//! view mode and file operations, while Windows shows one top-level window on the bar and
//! in Alt+Tab. A child process gives the second pane an independent thread-local `ST`
//! (and independent listing epochs) without changing the single-pane file manager.
//!
//! Command line:
//!   --no-split          start this window with one pane (the fork defaults to two)
//!   --split-pane=0x...  internal: create this window as the embedded child of that host
//!
//! F6 moves keyboard focus between the two panes.
#![allow(unsafe_op_in_unsafe_fn)] // the Win32 calls are all in one small module

use super::*;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, PostMessageW};

const SPLIT_FLAG: &str = "--split-pane=";
const NO_SPLIT: &str = "--no-split";
const GAP_DIP: i32 = 4;
// Action codes of `wm::WM_UI` that the embedded pane sends to its host.
pub(crate) const UI_SWITCH_PANE: usize = 30;
pub(crate) const UI_PANE_CLOSED: usize = 31;

static CHILD_PARENT: AtomicUsize = AtomicUsize::new(0);
static SELF: AtomicUsize = AtomicUsize::new(0);
thread_local! { static SPLIT: RefCell<Option<Split>> = const { RefCell::new(None) }; }

struct Split { hwnd: HWND, child: Child }

fn split_parent_from_args() -> Option<HWND> {
    for arg in winrust_common::launch::args() {
        let Some(raw) = arg.strip_prefix(SPLIT_FLAG) else { continue };
        let raw = raw.trim();
        let n = if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
            usize::from_str_radix(hex, 16).ok()
        } else {
            raw.parse().ok()
        };
        if n.is_some_and(|n| n != 0) { return n.map(|n| n as HWND); }
    }
    None
}

/// Remember the host handle when this process was started as an embedded pane.
pub(crate) fn claim() -> bool {
    if let Some(parent) = split_parent_from_args() {
        CHILD_PARENT.store(parent as usize, Relaxed);
    }
    is_child()
}

/// This process is the embedded right-hand pane.
pub(crate) fn is_child() -> bool { CHILD_PARENT.load(Relaxed) != 0 }

fn parent() -> Option<HWND> {
    let h = CHILD_PARENT.load(Relaxed);
    (h != 0).then_some(h as HWND)
}

/// The host creates its embedded pane as a child of its own top-level window.
pub(crate) unsafe fn create_child_window(inst: HINSTANCE, class: &[u16]) -> HWND {
    let parent = parent().unwrap_or(ptr::null_mut());
    let win = CreateWindowExW(0, class.as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN, 0, 0, 0, 0, parent, 0 as _, inst, ptr::null());
    winrust_common::icons::apply(win, 1);
    win
}

/// Called at the end of WM_CREATE, once the folder is loaded: put the window into split
/// mode (or, for a pane process, remember whose child it is and watch its host).
pub(crate) unsafe fn after_create(host: HWND, allow_split: bool) {
    set_self(host);
    if is_child() { watch_parent(); return; }
    if !allow_split || disabled() || !start(host, &cur_dir()) { return; }
    relayout(host);
}

unsafe fn relayout(h: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    ui::layout_children(cr.right, cr.bottom);
    InvalidateRect(h, ptr::null(), 0);
}

/// Store this process's own file-manager window, so messages aimed at the "root" go to the
/// pane instead of the host window that owns it.
pub(crate) fn set_self(h: HWND) { SELF.store(h as usize, Relaxed); }

/// `--no-split` on the command line, or %APPDATA%\rust-explorer\no-split for every window.
pub(crate) fn disabled() -> bool {
    if winrust_common::launch::args().skip(1).any(|a| a == NO_SPLIT) { return true; }
    env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join(r"rust-explorer\no-split").exists())
        .unwrap_or(false)
}

/// The root that should receive the window messages of this process. A pane is a child of
/// another process's top-level window, so GetAncestor(GA_ROOT) would hand them to the host.
pub(crate) unsafe fn root_of(h: HWND) -> HWND {
    if is_child() {
        let own = SELF.load(Relaxed) as HWND;
        // Only our own pane tree (its chrome, list, edits) counts as this window. Dialogs and
        // popups owned by the child process are still separate top-level windows, just as they
        // are in a normal explorer window, so their keys must not be taken over here.
        let mut p = h;
        while !p.is_null() {
            if p == own { return own; }
            p = GetParent(p);
        }
    }
    GetAncestor(h, GA_ROOT)
}

/// Split point with a gap between the panes, in physical pixels.
pub(crate) fn split_left(full: i32, gap: i32) -> i32 { ((full - gap) / 2).max(0) }

fn gap() -> i32 { ui::sc(GAP_DIP) }

/// Width available to the host's own (left) pane.
pub(crate) fn left_width(full: i32) -> i32 {
    if child_hwnd().is_some() { split_left(full, gap()) } else { full }
}

pub(crate) fn child_hwnd() -> Option<HWND> { SPLIT.with_borrow(|s| s.as_ref().map(|s| s.hwnd)) }
pub(crate) fn has_child() -> bool { SPLIT.with_borrow(|s| s.is_some()) }

/// Lay out the embedded pane to the right of the host's own pane.
pub(crate) unsafe fn place(full: i32, height: i32) {
    let Some(child) = child_hwnd() else { return };
    let left = split_left(full, gap());
    MoveWindow(child, left + gap(), 0, (full - left - gap()).max(0), height, 1);
}

fn find_child(host: HWND, pid: u32) -> Option<HWND> {
    unsafe {
        let class = w("RustExplorer");
        let mut h = FindWindowExW(host, ptr::null_mut(), class.as_ptr(), ptr::null());
        while !h.is_null() {
            let mut p = 0;
            GetWindowThreadProcessId(h, &mut p);
            if p == pid { return Some(h); }
            h = FindWindowExW(host, h, class.as_ptr(), ptr::null());
        }
    }
    None
}

/// Start the second pane for `host`, initially on `dir`, and wait until Windows has created
/// its window. Returns true when the pane is in place (the caller then lays it out).
pub(crate) fn start(host: HWND, dir: &Path) -> bool {
    if is_child() || has_child() || disabled() { return false; }
    let Ok(exe) = env::current_exe() else { return false };
    // Some shell namespaces (Control Panel, portable devices) cannot be passed as a normal
    // folder argument; start those on the system drive rather than opening a random window.
    let target = if dir.as_os_str() == THIS_PC || dir.is_absolute() { dir.to_path_buf() } else { PathBuf::from(r"C:\") };
    let mut cmd = Command::new(exe);
    cmd.arg(format!("{SPLIT_FLAG}{:#x}", host as usize));
    if !target.as_os_str().is_empty() { cmd.arg(target); }
    let Ok(mut child) = cmd.spawn() else { return false };
    let pid = child.id();
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut hwnd = ptr::null_mut();
    while Instant::now() < deadline {
        if let Some(h) = find_child(host, pid) { hwnd = h; break; }
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => break,
            Ok(None) => {}
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if hwnd.is_null() {
        let _ = child.kill();
        let _ = child.wait();
        return false;
    }
    SPLIT.with_borrow_mut(|slot| *slot = Some(Split { hwnd, child }));
    true
}

/// End the embedded pane (not called by the pane process itself).
pub(crate) fn stop() {
    if is_child() { return; }
    SPLIT.with_borrow_mut(|slot| {
        if let Some(mut entry) = slot.take() {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        }
    });
}

/// The pane process went away: forget it so layout returns to a single pane.
pub(crate) fn forget(hwnd: HWND) -> bool {
    SPLIT.with_borrow_mut(|slot| {
        let matches = slot.as_ref().is_some_and(|s| s.hwnd == hwnd);
        if matches { *slot = None; }
        matches
    })
}

/// Fallback for a pane that vanished without telling us.
pub(crate) fn poll_closed() -> bool {
    let done = SPLIT.with_borrow_mut(|slot| {
        slot.as_mut().is_some_and(|entry| matches!(entry.child.try_wait(), Ok(Some(_)) | Err(_)))
    });
    if done { SPLIT.with_borrow_mut(|slot| *slot = None); }
    done
}

/// The pane's window is being destroyed: let the host collapse it at once.
pub(crate) unsafe fn tell_host_closed(h: HWND) {
    if let Some(parent) = parent() {
        PostMessageW(parent, wm::WM_UI, UI_PANE_CLOSED, h as isize);
    }
}

/// The host's WM_UI action: its pane closed (or a stale report from an earlier one).
pub(crate) unsafe fn host_closed(h: HWND, child: HWND) {
    if forget(child) { relayout(h); focus_left(); }
}

/// Fallback when the pane process dies without a WM_DESTROY notification.
pub(crate) unsafe fn poll_closed_layout(h: HWND) {
    if poll_closed() { relayout(h); focus_left(); }
}

/// End a pane process before its host window goes away, and tell the host when we are the pane.
pub(crate) unsafe fn before_destroy(h: HWND) {
    if is_child() { tell_host_closed(h); }
    stop();
}

/// Move keyboard focus into another thread's window. A host and its pane live in
/// different GUI threads, and Windows requires their input queues to be attached first.
unsafe fn focus_across(target: HWND, other: HWND) {
    let me = GetCurrentThreadId();
    let other_thread = GetWindowThreadProcessId(other, ptr::null_mut());
    let attached = other_thread != 0 && other_thread != me && AttachThreadInput(me, other_thread, 1) != 0;
    SetFocus(target);
    if attached { AttachThreadInput(me, other_thread, 0); }
}

/// Host: F6 moves focus to the embedded pane.
pub(crate) unsafe fn focus_child() {
    let Some(child) = child_hwnd() else { return };
    focus_across(child, child);
}

/// Host: the embedded pane asked for focus back (F6 there).
pub(crate) unsafe fn focus_left() {
    let list = ST.with_borrow(|st| st.list);
    if list.is_null() { return; }
    if let Some(child) = child_hwnd() { focus_across(list, child); } else { SetFocus(list); }
}

/// Pane: F6 asks the host to move focus to its own left pane.
pub(crate) unsafe fn ask_host_focus() {
    if let Some(parent) = parent() {
        PostMessageW(parent, wm::WM_UI, UI_SWITCH_PANE, 0);
    }
}

/// If the host process is killed instead of closing normally, Windows leaves this pane's
/// hidden window alive. Exit the process once the host window is gone.
pub(crate) fn watch_parent() {
    let Some(parent) = parent() else { return };
    let parent = parent as usize; // raw HWNDs are not Send
    std::thread::Builder::new().name("pane-watchdog".into()).spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(500));
            if unsafe { IsWindow(parent as HWND) == 0 } {
                std::process::exit(0);
            }
        }
    }).ok();
}

/// F6 handling shared by both processes: the host enters its pane, the pane returns to the
/// host. In a host whose pane was closed, F6 starts a fresh pane on the folder shown.
pub(crate) unsafe fn switch_focus(host: HWND, dir: &Path) -> bool {
    if is_child() {
        ask_host_focus();
        return true;
    }
    if has_child() {
        focus_child();
        return true;
    }
    if desk() || host.is_null() || disabled() { return false; }
    if !start(host, dir) { return true; } // the key belongs to the split view either way
    relayout(host);
    focus_child();
    true
}

#[cfg(test)]
mod tests {
    use super::split_left;

    #[test]
    fn split_leaves_the_gap_and_gives_both_panes_equal_width() {
        assert_eq!(split_left(1000, 4), 498);
        assert_eq!(1000 - split_left(1000, 4) - 4, 498);
        assert_eq!(split_left(5, 4), 0);
        assert_eq!(split_left(4, 4), 0);
    }
}
