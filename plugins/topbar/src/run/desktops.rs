//! Virtual desktop switching, Run dialog launch, and lock-key edge detection.

use super::*;

fn desktops() -> Option<(usize, usize)> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    let key = wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops");
    let get = |name: &str| -> Option<Vec<u8>> {
        let n = wide(name);
        let mut buf = vec![0u8; 1024];
        let mut len = buf.len() as u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), n.as_ptr(), RRF_RT_REG_BINARY, null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        (r == 0).then(|| { buf.truncate(len as usize); buf })
    };
    index_in(&get("VirtualDesktopIDs")?, &get("CurrentVirtualDesktop")?)
}

pub(crate) fn index_in(ids: &[u8], cur: &[u8]) -> Option<(usize, usize)> {
    let i = ids.as_chunks::<16>().0.iter().position(|c| c == cur)?;
    Some((i, ids.len() / 16))
}

pub(crate) fn default_desktop_name(index: usize) -> String {
    trf!("topbar.desktop_2", index + 1)
}

/// Switches to virtual desktop `target` using Win+Ctrl+Left/Right (if `with_win` is false, Win is already held by the user).
/// shortcut: relies on Windows' own virtual desktop shortcuts being enabled.
pub(super) fn switch_desktop(target: usize, with_win: bool) {
    let Some((cur, count)) = desktops() else { return };
    if target == cur || target >= count { return }
    PREV_DESKTOP.store(cur, Relaxed);
    let key = if target > cur { VK_RIGHT } else { VK_LEFT };
    let tap = |vk: u16, up: bool| key_input(vk, if up { KEYEVENTF_KEYUP } else { 0 }, SYNTH_TAG);
    for _ in 0..cur.abs_diff(target) {
        if with_win {
            let seq = [tap(VK_LWIN, false), tap(VK_CONTROL, false), tap(key, false), tap(key, true), tap(VK_CONTROL, true), tap(0xE8, false), tap(0xE8, true), tap(VK_LWIN, true)];
            unsafe { SendInput(seq.len() as u32, seq.as_ptr(), size_of::<INPUT>() as i32) };
        } else {
            let seq = [tap(VK_CONTROL, false), tap(key, false), tap(key, true), tap(VK_CONTROL, true)];
            unsafe { SendInput(seq.len() as u32, seq.as_ptr(), size_of::<INPUT>() as i32) };
        }
    }
}

/// The Task View button's right-click menu while Explorer is the shell (#367, #294): one row per virtual desktop (the
/// current one marked, a click goes there), then a new desktop, closing this one and Task View, through Windows' own
/// shortcuts. Moving a window to another desktop is in Task View itself.
pub(crate) unsafe fn desktops_menu(x: i32) {
    let own = crate::desks::ours();
    let (cur, count) = if own { crate::desks::state() } else { desktops().map_or((0, 1), |(c, n)| (c, n.clamp(1, 9))) };
    let mut items: Vec<fly::MItem> = (0..count)
        .map(|i| fly::MItem::new(default_desktop_name(i)).on(i == cur))
        .collect();
    items.push(fly::MItem::new(tr!("topbar.new_desktop")).hint("Ctrl+Win+D").sep());
    if count > 1 {
        items.push(fly::MItem::new(tr!("topbar.close_this_desktop")).hint("Ctrl+Win+F4"));
    }
    items.push(fly::MItem::new(tr!("topbar.task_view_2")).hint("Win+Tab").sep());
    let title = tr!("topbar.desktops");
    let sub = tr!("topbar.the_mouse_wheel_on_the_button_switches_t");
    if own {
        use crate::desks::{Cmd, DESK_CMD};
        return fly::menu(x, Some((null_mut(), "\u{E7C4}", title.to_string(), sub.to_string())), items, move |i| {
            let bar = BAR.load(Relaxed) as HWND;
            let cmd = match i {
                i if i < count => Cmd::Go(i),
                i if i == count => Cmd::New,
                i if i == count + 1 && count > 1 => Cmd::Close,
                _ => { PostMessageW(bar, WIN_TAB, 0, 0); return; }
            };
            PostMessageW(bar, DESK_CMD, cmd.code(), 0);
        });
    }
    fly::menu(x, Some((null_mut(), "\u{E7C4}", title.to_string(), sub.to_string())), items, move |i| match i {
        i if i < count => step_desktops(i as isize - cur as isize),
        i if i == count => keys(&[VK_CONTROL, VK_LWIN, b'D' as u16]),
        i if i == count + 1 && count > 1 => keys(&[VK_CONTROL, VK_LWIN, VK_F4]),
        _ => keys(&[VK_LWIN, VK_TAB]),
    });
}

/// Moves `by` virtual desktops to the right (left when negative) with Ctrl+Win+arrow, which needs Explorer.
pub(crate) unsafe fn step_desktops(by: isize) {
    if crate::desks::ours() { return crate::desks::step(by); }
    for _ in 0..by.unsigned_abs() {
        keys(&[VK_CONTROL, VK_LWIN, if by > 0 { VK_RIGHT } else { VK_LEFT }]);
    }
}

thread_local! {
    static RUN_CBT: Cell<HHOOK> = const { Cell::new(null_mut()) };
}

fn run_position(work: RECT, w: i32, h: i32, dpi: u32, rtl: bool) -> (i32, i32) {
    let gap = winrust_common::dialog::scale_px(8, dpi as i32);
    let right = (work.right - w).max(work.left);
    let x = if rtl { (right - gap).max(work.left) } else { (work.left + gap).min(right) };
    (x, (work.bottom - h - gap).max(work.top))
}

/// With no owner, RunFileDlg can open at (0, 0). Use the cursor's monitor like rs-launcher,
/// but keep the native Run box near the bottom of its work area, clear of the bar.
unsafe fn place_run_dialog(hw: HWND) {
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

    let mut pt: POINT = zeroed();
    let mon = if GetCursorPos(&mut pt) != 0 {
        MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
    } else {
        MonitorFromWindow(hw, MONITOR_DEFAULTTONEAREST)
    };
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
    if GetMonitorInfoW(mon, &mut mi) == 0 { return }
    let rtl = GetWindowLongW(hw, GWL_EXSTYLE) as u32 & WS_EX_LAYOUTRTL != 0;
    // Crossing monitors can resize the dialog during SetWindowPos. Recheck its final size once.
    for _ in 0..2 {
        let mut r: RECT = zeroed();
        if GetWindowRect(hw, &mut r) == 0 || r.right <= r.left || r.bottom <= r.top { return }
        let (x, y) = run_position(mi.rcWork, r.right - r.left, r.bottom - r.top, GetDpiForWindow(hw), rtl);
        if (r.left, r.top) == (x, y) { return }
        if SetWindowPos(hw, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) == 0 { return }
    }
}

unsafe fn bring_run_dialog_front(hw: HWND) {
    use windows_sys::Win32::{
        System::Threading::{AttachThreadInput, GetCurrentThreadId},
        UI::{Input::KeyboardAndMouse::{GetFocus, SetFocus}, WindowsAndMessaging::IsChild},
    };
    if SetForegroundWindow(hw) != 0 && GetForegroundWindow() == hw {
        return;
    }
    let me = GetCurrentThreadId();
    let ft = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
    let attach = ft != 0 && ft != me && AttachThreadInput(me, ft, 1) != 0;
    BringWindowToTop(hw);
    SetForegroundWindow(hw);
    let focused = GetFocus();
    if attach {
        AttachThreadInput(me, ft, 0);
    }
    if !focused.is_null() && (focused == hw || IsChild(hw, focused) != 0) {
        SetFocus(focused);
    }
}

unsafe extern "system" fn run_cbt_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetParent, HCBT_ACTIVATE};
    let hook = RUN_CBT.get();
    if code == HCBT_ACTIVATE as i32 && wp != 0 {
        let hw = wp as HWND;
        if GetParent(hw).is_null() {
            RUN_CBT.set(null_mut());
            if !hook.is_null() {
                UnhookWindowsHookEx(hook);
            }
            place_run_dialog(hw);
            bring_run_dialog_front(hw);
            return CallNextHookEx(null_mut(), code, wp, lp);
        }
    }
    CallNextHookEx(hook, code, wp, lp)
}

/// The Windows "Run" box. `rundll32 shell32.dll,#61` cannot do it: ordinal 61 is RunFileDlg(hwnd, icon, dir, title,
/// prompt, flags) and rundll32 passes other arguments. Its own thread: the box runs a modal loop until closed.
fn run_dialog() {
    use windows_sys::Win32::{
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::WH_CBT,
    };
    crate::shared::spawn(|| unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        AllowSetForegroundWindow(u32::MAX);
        let hook = SetWindowsHookExW(WH_CBT, Some(run_cbt_hook), null_mut(), GetCurrentThreadId());
        RUN_CBT.set(hook);
        let sh = winrust_common::load_system_dll("shell32.dll");
        if !sh.is_null() {
            if let Some(f) = GetProcAddress(sh, 61 as *const u8) {
                type RunFileDlg = unsafe extern "system" fn(HWND, HICON, *const u16, *const u16, *const u16, u32);
                std::mem::transmute::<_, RunFileDlg>(f)(null_mut(), null_mut(), null(), null(), null(), 0);
            }
            FreeLibrary(sh);
        }
        let hook = RUN_CBT.replace(null_mut());
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        if com {
            windows::Win32::System::Com::CoUninitialize();
        }
    });
}

/// Win+R and the Start menu's "Run": rs-launcher's own Run mode when it runs (history, folder completion, the WinRust
/// look), else the Windows box.
pub(crate) unsafe fn run_box() {
    let h = launcher_hwnd();
    if h.is_null() {
        return run_dialog();
    }
    show_launcher(h, LAUNCHER_RUN);
}

pub(super) fn lock_pressed(held: &AtomicBool, down: bool) -> bool {
    !held.swap(down, Relaxed) && down
}

#[cfg(test)]
mod tests {
    use super::{RECT, run_position};

    #[test]
    fn run_box_clears_the_bottom_bar_at_display_scale() {
        let work = RECT { left: 0, top: 0, right: 2560, bottom: 1516 };
        assert_eq!(run_position(work, 762, 390, 168, false), (14, 1112));
    }

    #[test]
    fn run_box_respects_offset_work_areas_and_mirrored_layouts() {
        let work = RECT { left: -1880, top: -120, right: 0, bottom: 920 };
        assert_eq!(run_position(work, 420, 200, 96, false), (-1872, 712));
        assert_eq!(run_position(work, 420, 200, 96, true), (-428, 712));
    }

    #[test]
    fn run_box_gives_up_the_gap_before_clipping_the_dialog() {
        let work = RECT { left: 30, top: 50, right: 434, bottom: 252 };
        assert_eq!(run_position(work, 400, 200, 96, false), (34, 50));
        assert_eq!(run_position(work, 450, 250, 96, true), (30, 50));
    }
}

