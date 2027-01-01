use super::*;
use super::switch;
use super::unpark::{card_fallback_cmd, clamp_placement, parked, parked_was_max, place_parked, placement_action, restore_plan, unpark_later, RestorePlan};

static WAS_MAX: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static MINIMIZE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); // cancels pending unpark fallbacks on a new minimize

/// SetForegroundWindow that also works when the request comes from a keyboard hook (we have not "received input" then).
pub(crate) unsafe fn force_fg(hw: HWND) {
    winrust_common::fg::force(hw);
}

// Covers ShowWindowAsync / switch-thread lag so rapid clicks alternate cleanly without the GetDoubleClickTime() lockout (#1507).
pub(super) const PENDING_MS: u32 = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToggleAction { Minimize, Restore }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LastToggle { pub(super) window: usize, pub(super) action: ToggleAction, pub(super) prev_fg: usize, pub(super) at: u32 }

thread_local! { static LAST_TOGGLE: Cell<Option<LastToggle>> = const { Cell::new(None) }; }

pub(super) fn choose_toggle(last: Option<LastToggle>, window: usize, active_now: bool, iconic_now: bool, fg: usize, now: u32) -> ToggleAction {
    let pending = last.filter(|l| l.window == window && now.wrapping_sub(l.at) <= PENDING_MS);
    match pending {
        Some(l) if l.action == ToggleAction::Minimize => ToggleAction::Restore,
        Some(l) if iconic_now || active_now || fg == 0 || fg == l.prev_fg => ToggleAction::Minimize,
        _ if active_now => ToggleAction::Minimize,
        _ => ToggleAction::Restore,
    }
}

/// Toggles a single-window button: rapid clicks alternate Minimize/Restore immediately instead of being swallowed.
pub(crate) unsafe fn toggle_window(w: HWND, fg: HWND, active_now: bool) {
    let iconic_now = super::needs_restore(w);
    let now = GetMessageTime() as u32;
    let action = match choose_toggle(LAST_TOGGLE.take(), w as usize, active_now, iconic_now, fg as usize, now) {
        ToggleAction::Minimize if here::away(w) => ToggleAction::Restore, // it comes to this bar's monitor first
        a => a,
    };
    LAST_TOGGLE.set(Some(LastToggle { window: w as usize, action, prev_fg: fg as usize, at: now }));
    match action {
        ToggleAction::Minimize => {
            let target = if active_now {
                let owned = !fg.is_null() && !GetWindow(fg, GW_OWNER).is_null();
                let appwindow = fg.is_null() || GetWindowLongW(fg, GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW != 0;
                grouping::minimize_target(w as usize, fg as usize, owned, appwindow) as HWND
            } else {
                w
            };
            minimize(target);
        }
        ToggleAction::Restore => here::bring_here(w),
    }
}

pub(super) fn minimize_epoch() -> u64 { MINIMIZE_GEN.load(Relaxed) }

pub(crate) fn clear_toggle() { LAST_TOGGLE.take(); }

/// Records whether `w` was maximized when minimized, so `bring` returns it maximized.
unsafe fn set_maximized(w: HWND, maximized: bool) {
    let mut v = WAS_MAX.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|&x| x != w as usize && IsWindow(x as HWND) != 0);
    if maximized { v.push(w as usize); }
}

fn has_maximized(w: HWND) -> bool {
    WAS_MAX.lock().unwrap_or_else(|e| e.into_inner()).contains(&(w as usize))
}

/// Records that `w` is being minimized from a maximized state, so `bring` returns it maximized.
/// Ignored when `w` is already iconic or parked so a rapid re-minimize never clears its remembered maximized state.
pub(crate) unsafe fn note_minimize(w: HWND) {
    if !super::needs_restore(w) {
        set_maximized(w, IsZoomed(w) != 0);
    }
}

unsafe fn send_minimize(w: HWND) {
    if PostMessageW(w, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0) == 0 {
        ShowWindowAsync(w, SW_MINIMIZE);
    }
}

unsafe fn undo_cancelled_restore(w: HWND, was_max: bool) {
    if IsWindow(w) == 0 || IsWindowVisible(w) == 0 { return; }
    if was_max { set_maximized(w, true); }
    send_minimize(w);
}

/// Cancels any in-flight restore for `w`; for a hung window whose async `ShowWindowAsync` already returned, queues `SW_MINIMIZE` behind it without touching `WAS_MAX`.
pub(super) unsafe fn cancel_restore(w: HWND) {
    if !switch::cancel(w as usize) && IsHungAppWindow(w) != 0 {
        ShowWindowAsync(w, SW_MINIMIZE);
    }
}

/// Minimizes a window as the Windows taskbar does: the app gets the command and can act on it, for example go to the tray
/// (#2319). A window that may not be sent it (an administrator's program) is minimized directly.
pub(crate) unsafe fn minimize(w: HWND) {
    MINIMIZE_GEN.fetch_add(1, Relaxed);
    switch::on_minimize(w as usize);
    note_minimize(w);
    send_minimize(w);
}

/// Switches to a window (Alt+Tab, its button, a preview, a menu). A maximized one comes back maximized in a single step; any
/// other minimized one goes through SwitchToThisWindow, the call Windows' own Alt+Tab makes: it activates and restores in one
/// step. Restoring first and activating after made a fullscreen game get the foreground, lose it to the previous window and
/// get it again; it then gave up on fullscreen (stayed black).
/// Restoring, placing and activating another program's window wait until that program answers, and one that was busy
/// (RustCord drawing, an app stuck for seconds) held the whole bar until then: those windows are switched to on a
/// thread of their own. Only the newest request waits there, so clicks made meanwhile do not replay one after another.
pub(crate) unsafe fn bring(w: HWND) {
    switch_to(w, false);
}

/// The drag resting on an app button (#265): its app comes up the moment the drag settles there, and moving the file
/// on to the next button switches just as fast. The same paths as `bring`, but `fast`: the restore of a minimized
/// window is not confirmed on the bar's thread, because the confirmation spends up to ~120 ms asleep and the tick
/// that runs the bring would stall the bar's own messages — the drag's too — for that long on every app.
pub(crate) unsafe fn bring_fast(w: HWND) {
    switch_to(w, true);
}

unsafe fn switch_to(w: HWND, fast: bool) {
    let mut pid = 0u32;
    GetWindowThreadProcessId(w, &mut pid);
    if pid == windows_sys::Win32::System::Threading::GetCurrentProcessId() {
        switch::invalidate();
        return bring_ex(w, fast, None); // our own windows take the foreground on the bar's thread (fg::force)
    }
    // One worker thread per click instead of one shared serial queue: previously a single slow window
    // (IsHungAppWindow taking seconds, or a synchronous ShowWindow waiting on D3D restore) blocked every
    // click behind it, so clicking Helium after another busy window appeared to ignore the click.
    let guard = switch::begin(w as usize);
    let raw = w as usize;
    if std::thread::Builder::new().name("switch".into()).spawn(move || unsafe {
        let _guard = guard;
        bring_ex(raw as HWND, fast, _guard.epoch());
    }).is_err() {
        bring_ex(w, fast, None);
    }
}

pub(super) fn take_maximized(w: HWND) -> bool {
    let mut v = WAS_MAX.lock().unwrap_or_else(|e| e.into_inner());
    let Some(i) = v.iter().position(|&x| x == w as usize) else { return false };
    v.swap_remove(i);
    true
}

pub(crate) unsafe fn restore_card(w: HWND) {
    const RESTORE_TO_MAX: u32 = 0x0002;
    let mut wp: WINDOWPLACEMENT = zeroed(); wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    let placed = GetWindowPlacement(w, &mut wp) != 0;
    let remembered = take_maximized(w);
    // A WPF window parked off-screen without WS_MINIMIZE needs placement back on a monitor (#4134); ordinary
    // minimized windows keep the old async ShowWindowAsync path so "Restore all" does not stall on them.
    let parked_card = placed && IsIconic(w) == 0 && parked(w);
    let was_max = if parked_card { parked_was_max(remembered, wp.flags, wp.showCmd, placed) } else { remembered || (placed && wp.flags & RESTORE_TO_MAX != 0) };
    if parked_card {
        if MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONULL).is_null() { clamp_placement(&mut wp.rcNormalPosition); }
        wp.showCmd = if was_max { 3 } else { 1 }; // SW_SHOWMAXIMIZED / SW_SHOWNORMAL
        wp.flags |= 4; // WPF_ASYNCWINDOWPLACEMENT: a busy app must not stall the bar
        // SetWindowPlacement can succeed while WPF stays parked (#4134).
        if SetWindowPlacement(w, &wp) == 0 { ShowWindowAsync(w, card_fallback_cmd(was_max)); } else { unpark_later(w, was_max); }
    } else {
        ShowWindowAsync(w, card_fallback_cmd(was_max));
    }
}

unsafe fn bring_ex(w: HWND, fast: bool, epoch: Option<u64>) {
    // queued on the switch thread, the window may have closed or been minimized/cancelled before its turn came
    if IsWindow(w) == 0 || !switch::is_active(epoch) {
        return;
    }
    let off_screen = parked(w);
    if IsHungAppWindow(w) != 0 {
        let needs = IsIconic(w) != 0 || off_screen;
        let _no_transitions = needs.then(|| winrust_common::fg::NoTransitions::new(w));
        if needs {
            let was_max = has_maximized(w);
            let cmd = card_fallback_cmd(was_max);
            switch::run_restore(epoch, || { ShowWindowAsync(w, cmd); }, || undo_cancelled_restore(w, was_max), || {}, || { SetForegroundWindow(w); });
        } else if switch::is_active(epoch) {
            SetForegroundWindow(w);
        }
        return;
    }
    let mut wp: WINDOWPLACEMENT = zeroed(); wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    let placed = GetWindowPlacement(w, &mut wp) != 0;
    let iconic = IsIconic(w) != 0;
    if !switch::is_active(epoch) {
        return;
    }
    // Peek `WAS_MAX` instead of consuming up front so a second concurrent restore while `w` is still iconic/parked still sees it.
    let remembered = (iconic || off_screen) && has_maximized(w);
    let plan = restore_plan(iconic, off_screen, remembered, wp.flags, wp.showCmd, placed);
    let repaint = || {
        if remembered && !switch::is_cancelled(epoch) { set_maximized(w, false); }
        nudge_repaint(w);
    };
    match plan {
        RestorePlan::Maximize => {
            switch::run_restore(
                epoch,
                || restore_maximized(w, &mut wp, epoch),
                || undo_cancelled_restore(w, true),
                repaint,
                || if GetForegroundWindow() != w { ensure_foreground(w, epoch); },
            );
        }
        RestorePlan::Restore => {
            switch::run_restore(
                epoch,
                || restore_normal(w, &mut wp, iconic, off_screen, placed, fast, epoch),
                || undo_cancelled_restore(w, remembered),
                repaint,
                || {},
            );
        }
        RestorePlan::Foreground => {
            if GetForegroundWindow() != w && switch::is_active(epoch) {
                ensure_foreground(w, epoch);
            }
        }
    }
}

/// Restores a non-maximized iconic/parked window and confirms activation, exiting early if another switch or cancel supersedes `epoch`.
unsafe fn restore_normal(w: HWND, wp: &mut WINDOWPLACEMENT, iconic: bool, off_screen: bool, placed: bool, fast: bool, epoch: Option<u64>) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    let normal_off = MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONULL).is_null();
    let (place, clamp) = placement_action(iconic, off_screen, placed, normal_off);
    if place {
        if clamp { clamp_placement(&mut wp.rcNormalPosition); }
        wp.showCmd = 1; // SW_SHOWNORMAL: a parked off-monitor window keeps that rect otherwise (#4134)
        if SetWindowPlacement(w, wp) == 0 { SwitchToThisWindow(w, 1); }
        if !switch::is_active(epoch) { return; }
    }
    let _no_transitions = winrust_common::fg::NoTransitions::new(w);
    ShowWindow(w, SW_RESTORE);
    SwitchToThisWindow(w, 1);
    if !fast {
        for _ in 0..12 {
            if !switch::is_active(epoch) { return; }
            if GetForegroundWindow() == w { SetFocus(w); break; }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    if switch::is_active(epoch) && GetForegroundWindow() != w {
        force_fg(w);
    }
    if switch::is_active(epoch) && parked(w) {
        ShowWindow(w, SW_RESTORE);
        // A non-iconic parked window ignores SW_RESTORE: place it on the nearest monitor (#4134).
        if parked(w) { place_parked(w, 1); } // SW_SHOWNORMAL
        ShowWindow(w, SW_SHOW);
    }
}

/// Try `force_fg` first, then best-effort `SwitchToThisWindow` if foreground lock kept another window on top.
unsafe fn ensure_foreground(w: HWND, epoch: Option<u64>) {
    force_fg(w);
    if GetForegroundWindow() != w && switch::is_active(epoch) && IsWindow(w) != 0 && IsIconic(w) == 0 {
        SwitchToThisWindow(w, 1);
    }
}

unsafe fn restore_maximized(w: HWND, wp: &mut WINDOWPLACEMENT, epoch: Option<u64>) {
    let _no_transitions = winrust_common::fg::NoTransitions::new(w);
    clamp_placement(&mut wp.rcNormalPosition);
    wp.showCmd = 3; // SW_SHOWMAXIMIZED
    if SetWindowPlacement(w, wp) == 0 {
        SwitchToThisWindow(w, 1);
    }
    if switch::is_active(epoch) && parked(w) {
        ShowWindow(w, SW_RESTORE);
        ShowWindow(w, SW_SHOWMAXIMIZED); // SetWindowPlacement can succeed while WPF stays parked (#4134)
    }
}

/// Chromium/CEF windows restored from minimized sometimes come back unpainted (blank gray, #1787): ask for a repaint.
unsafe fn nudge_repaint(w: HWND) {
    use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
    InvalidateRect(w, std::ptr::null(), 0);
}

/// Restores and raises every window in a snap group together, bringing `focus` (if live) to the front last.
pub(crate) unsafe fn bring_group(members: &[HWND], focus: Option<HWND>) {
    let live: Vec<HWND> = members.iter().copied().filter(|&w| IsWindow(w) != 0).collect();
    if live.is_empty() {
        return;
    }
    let last = focus.filter(|w| live.contains(w)).or_else(|| live.last().copied());
    for &w in &live {
        if Some(w) != last {
            bring(w);
        }
    }
    if let Some(w) = last {
        bring(w);
    }
}

/// Most recently active window in `wins`, using a Z-order snapshot with normal windows tiered before topmost overlays.
pub(super) unsafe fn last_active_in(wins: &[HWND], fg: Option<HWND>) -> Option<HWND> {
    let mut v: Vec<HWND> = Vec::new();
    EnumWindows(Some(collect), &mut v as *mut _ as LPARAM);
    let with_topmost: Vec<(HWND, bool)> = v
        .into_iter()
        .filter(|w| wins.contains(w))
        .map(|w| (w, GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0))
        .collect();
    alt_order::switcher_order(&with_topmost, fg).into_iter().next()
}

/// Handles left-click on a grouped taskbar button when `Opt::GroupClick` is enabled.
/// Returns `true` if handled, or `false` to fall back to the default preview/menu behavior.
pub(crate) unsafe fn click_group(wins: &[HWND]) -> bool {
    let Some(mode) = grouping::GroupClickMode::from_opt(opt(Opt::GroupClick)) else {
        return false;
    };
    let fg = GetForegroundWindow();
    let fg_opt = (!fg.is_null()).then_some(fg);
    let active_fg = fg_opt.filter(|&w| !needs_restore(w));
    let last = last_active_in(wins, fg_opt);
    // Pinned app buttons populate `wins` in EnumWindows Z-order, which shifts after every foreground change;
    // sort a local copy by HWND so Cycle visits every window instead of alternating between the top two.
    let mut ordered: Vec<HWND> = wins.to_vec();
    ordered.sort_unstable_by_key(|&w| w as usize);
    match grouping::group_click_action(mode, &ordered, active_fg, last) {
        None => false,
        Some(grouping::GroupClickAction::Minimize(w)) if !here::away(w) => {
            minimize(w);
            true
        }
        Some(grouping::GroupClickAction::Minimize(w) | grouping::GroupClickAction::Focus(w)) => {
            here::bring_here(w);
            true
        }
    }
}

/// `dwExtraInfo` tag for `topbar`'s own `SendInput` capability probe (must not clear `WIN_ALONE`).
pub(crate) const PROBE_TAG: usize = 0x5752_5442;
/// `dwExtraInfo` tag for `topbar`'s own synthetic `SendInput` / `keybd_event` keys so `kb_hook` skips them (#3816).
pub(crate) const SYNTH_TAG: usize = 0x5752_5453;

/// Maps an unspecified `0` tag to `SYNTH_TAG` so every `topbar`-emitted synthetic key carries an explicit
/// `dwExtraInfo` marker (leaving `0` / untagged exclusively for external injected input in `kb_hook`).
pub(crate) fn synth_tag(tag: usize) -> usize {
    if tag == 0 { SYNTH_TAG } else { tag }
}

pub(crate) fn key_input(vk: u16, flags: u32, tag: usize) -> INPUT {
    let mut i: INPUT = unsafe { zeroed() };
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki.wVk = vk;
    i.Anonymous.ki.dwFlags = flags;
    i.Anonymous.ki.dwExtraInfo = synth_tag(tag);
    i
}

/// Sends an unassigned key tap (`0xE8`) so Windows does not open its own Start menu on `Win` release.
/// Returns `false` when `SendInput` is blocked (e.g. UIPI or kernel anti-cheat while a game is foreground).
pub(crate) unsafe fn tap_e8(tag: usize) -> bool {
    let v = [key_input(0xE8, 0, tag), key_input(0xE8, KEYEVENTF_KEYUP, tag)];
    SendInput(v.len() as u32, v.as_ptr(), size_of::<INPUT>() as i32) == v.len() as u32
}

/// Releases a Win or Alt key with an unassigned 0xE8 tap before it (so no Start menu or window menu bar opens): one
/// SendInput call, so no real key lands in between. false = Windows took nothing or only a part.
pub(crate) unsafe fn masked_release(vk: u16, extended: bool) -> bool {
    let up = KEYEVENTF_KEYUP | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
    let v = [key_input(0xE8, 0, SYNTH_TAG), key_input(0xE8, KEYEVENTF_KEYUP, SYNTH_TAG), key_input(vk, up, SYNTH_TAG)];
    SendInput(v.len() as u32, v.as_ptr(), size_of::<INPUT>() as i32) == v.len() as u32
}
