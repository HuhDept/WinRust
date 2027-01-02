//! Pure shortcut-table matchers for the low-level keyboard hook.

use super::*;

/// True when a `WH_KEYBOARD_LL` event was injected by `topbar` itself (`SendInput` / `keybd_event`).
/// External injected keys (e.g. Sunshine / Apollo at same or lower IL, macros, Precision Touchpad) return `false` (#3816).
pub(super) fn is_own_injected(flags: u32, extra_info: usize) -> bool {
    flags & LLKHF_INJECTED != 0 && matches!(extra_info, SYNTH_TAG | PROBE_TAG)
}

/// Win32 `LLKHF_LOWER_IL_INJECTED` flag (set alongside `LLKHF_INJECTED` when sent by a lower-IL process).
const LLKHF_LOWER_IL_INJECTED: u32 = 0x02;

/// True when a `WH_KEYBOARD_LL` event was injected by an external process (e.g. Sunshine / Apollo, same or lower IL).
pub(super) fn is_external_injected(flags: u32, extra_info: usize) -> bool {
    flags & LLKHF_INJECTED != 0 && !is_own_injected(flags, extra_info)
}

/// True when a `WH_KEYBOARD_LL` event was injected by a lower-integrity (non-admin) external process.
/// Same- or higher-IL external callers already hold the bar's privilege level.
pub(super) fn is_lower_il_injected(flags: u32, extra_info: usize) -> bool {
    is_external_injected(flags, extra_info) && flags & LLKHF_LOWER_IL_INJECTED != 0
}

/// True when `kb_hook` should run its Win-key, Alt+Tab, and capture/record tracking pipeline:
/// physical keys and external injected keys (Sunshine / Apollo), never `topbar`'s own synthetic input (#3816).
/// Elevated launchers stay gated away from lower-IL injected input in `hook.rs` / `hook_shortcuts.rs`.
pub(super) fn should_handle_hook_event(flags: u32, extra_info: usize) -> bool {
    !is_own_injected(flags, extra_info)
}

/// The modifiers Windows holds around the F22 it injects for a three-finger tap set to "Search": exactly Win+Ctrl+Shift.
pub(super) fn touchpad_search_tap(mods: u32) -> bool {
    mods == sc::MOD_WIN | sc::MOD_CONTROL | sc::MOD_SHIFT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TouchpadGesture { Search, ShowDesktop, TaskView }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InjectedAction { Pass, Swallow, Trigger(TouchpadGesture), MaskWinRelease }

/// Matches synthetic Win chords Windows' Precision Touchpad driver injects for multi-finger gestures:
/// 3/4-finger tap (`Win+Ctrl+Shift+F22`), swipe down (`Win+D`), and swipe up (`Win+Tab` when Explorer is absent).
pub(super) fn match_touchpad_gesture(
    vk: u32,
    mods: u32,
    remote_fg: bool,
    explorer_up: bool,
) -> Option<TouchpadGesture> {
    if remote_fg {
        return None;
    }
    if vk == VK_F22 as u32 && touchpad_search_tap(mods) {
        Some(TouchpadGesture::Search)
    } else if vk == b'D' as u32 && mods == sc::MOD_WIN {
        Some(TouchpadGesture::ShowDesktop)
    } else if vk == VK_TAB as u32 && mods == sc::MOD_WIN && !explorer_up {
        Some(TouchpadGesture::TaskView)
    } else {
        None
    }
}

/// Tracks the held key and Win-release masking for injected Precision Touchpad gestures so repeats do not re-fire,
/// matching key-ups are swallowed even if Win releases first, and the injected Win release does not open stock Start.
pub(super) fn step_injected_gesture(
    swallowed: &AtomicU32,
    mask_win: &AtomicBool,
    vk: u32,
    down: bool,
    gesture: Option<TouchpadGesture>,
) -> InjectedAction {
    let is_win = matches!(vk as u16, VK_LWIN | VK_RWIN);
    if !down {
        if is_win && mask_win.swap(false, Relaxed) {
            return InjectedAction::MaskWinRelease;
        }
        let matched = vk != 0 && swallowed.compare_exchange(vk, 0, Relaxed, Relaxed).is_ok();
        return if matched || gesture.is_some() { InjectedAction::Swallow } else { InjectedAction::Pass };
    }
    if is_win {
        swallowed.store(0, Relaxed);
        mask_win.store(false, Relaxed);
        return InjectedAction::Pass;
    }
    match gesture {
        Some(g) if swallowed.swap(vk, Relaxed) != vk => {
            mask_win.store(true, Relaxed);
            InjectedAction::Trigger(g)
        }
        Some(_) => InjectedAction::Swallow,
        None => {
            if vk != 0 {
                let _ = swallowed.compare_exchange(vk, 0, Relaxed, Relaxed);
            }
            InjectedAction::Pass
        }
    }
}

/// Ctrl+Esc and nothing else held (Ctrl+Shift+Esc is the Task Manager), unless the user gave it to an action of their own.
pub(super) fn ctrl_esc_start(table: &sc::Table, mods: u32, vk: u32) -> bool {
    mods == sc::MOD_CONTROL && vk == VK_ESCAPE as u32 && !sc::ALL.iter().any(|a| a.global() && table[*a as usize].matches(mods, vk))
}

#[test]
fn ctrl_esc_opens_start_and_its_neighbours_stay_windows_own() {
    const ESC: u32 = VK_ESCAPE as u32;
    let mut table = sc::ALL.map(|a| a.default());
    assert!(ctrl_esc_start(&table, sc::MOD_CONTROL, ESC));
    for mods in [0, sc::MOD_CONTROL | sc::MOD_SHIFT, sc::MOD_CONTROL | sc::MOD_ALT, sc::MOD_CONTROL | sc::MOD_WIN] {
        assert!(!ctrl_esc_start(&table, mods, ESC));
    }
    assert!(!ctrl_esc_start(&table, sc::MOD_CONTROL, VK_TAB as u32));
    table[Action::BarClip as usize] = sc::Shortcut::new(sc::MOD_CONTROL, ESC);
    assert!(!ctrl_esc_start(&table, sc::MOD_CONTROL, ESC));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShellHook { Files, Desktop, Settings, Terminal }

pub(super) fn match_shell_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32) -> Option<ShellHook> {
    [
        (Action::ShellOpenFiles, ShellHook::Files),
        (Action::ShellShowDesktop, ShellHook::Desktop),
        (Action::ShellOpenSettings, ShellHook::Settings),
        (Action::ShellOpenTerminal, ShellHook::Terminal),
    ]
    .into_iter()
    .find_map(|(act, hook)| table[act as usize].matches(cur, vk).then_some(hook))
}

/// Default Win+E belongs to WinRust only while its file manager replaces Explorer. Otherwise leave the key
/// to Windows or to another file manager's integration (e.g. Arke, #1070); a user's own remap is still ours.
pub(super) fn owns_shell_hook(act: ShellHook, files_default: bool, has_file_manager: bool) -> bool {
    act != ShellHook::Files || !files_default || has_file_manager
}

pub(super) fn match_window_mgmt_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32, explorer_up: bool) -> Option<(u32, usize, isize)> {
    use i18n::shortcuts::Action;
    for (act, msg, wp, lp) in [
        (Action::BarSnapLeft, WIN_ARROW, 0, 0),
        (Action::BarSnapRight, WIN_ARROW, 1, 0),
        (Action::BarSnapUp, WIN_ARROW, 2, 0),
        (Action::BarSnapDown, WIN_ARROW, 3, 0),
        (Action::BarMoveLeftMonitor, WIN_ARROW, 0, 1),
        (Action::BarMoveRightMonitor, WIN_ARROW, 1, 1),
        (Action::BarMinimizeAll, WIN_MIN, 0, 0),
        (Action::BarRestoreAll, WIN_MIN, 1, 0),
        (Action::BarMinimizeOthers, WIN_MIN, 2, 0),
    ] {
        let configured = table[act as usize];
        if (!explorer_up || configured != act.default()) && configured.matches(cur, vk) {
            return Some((msg, wp, lp));
        }
    }
    None
}

/// Default Win+Q closes the foreground window, but yields to any other global action the user explicitly bound
/// to that chord (e.g. `search.win_s = Win+Q`): the launcher skips Win global hotkeys while the bar runs, so
/// shadowing it here would silently retarget the user's configured search. An explicit close remap wins on its chord.
pub(super) fn matches_close_foreground(table: &sc::Table, cur: u32, vk: u32) -> bool {
    let configured = table[Action::BarCloseWindow as usize];
    configured.matches(cur, vk)
        && (configured != Action::BarCloseWindow.default()
            || !sc::ALL.iter().any(|&a| a != Action::BarCloseWindow && a.global()
                && table[a as usize] != a.default() && table[a as usize].matches(cur, vk)))
}

/// `TaskmgrToggle` (default Ctrl+Alt+T) or the system `Ctrl+Shift+Esc` chord while `rtaskmgr-win32` is installed.
/// Default `TaskmgrToggle` yields to any other global action explicitly bound to the same chord, and `Ctrl+Shift+Esc`
/// yields to any global action bound to it (mirroring `ctrl_esc_start`).
pub(super) fn matches_taskmgr_hook(table: &sc::Table, cur: u32, vk: u32, installed: bool) -> bool {
    if !installed {
        return false;
    }
    let configured = table[Action::TaskmgrToggle as usize];
    if configured.matches(cur, vk) {
        return configured != Action::TaskmgrToggle.default()
            || !sc::ALL.iter().any(|&a| {
                a != Action::TaskmgrToggle && a.global() && table[a as usize] != a.default() && table[a as usize].matches(cur, vk)
            });
    }
    cur == sc::MOD_CONTROL | sc::MOD_SHIFT
        && vk == VK_ESCAPE as u32
        && !sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(cur, vk))
}

pub(super) fn matches_win_q_fallback(table: &i18n::shortcuts::Table, cur: u32, vk: u32) -> bool {
    use i18n::shortcuts::{self as sc, Action};
    vk == 0x51
        && cur == sc::MOD_WIN
        && table[Action::SearchWinS as usize] == Action::SearchWinS.default()
        && !sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(sc::MOD_WIN, 0x51))
}

/// The app button and whether to launch a new instance. Zero is the tenth button, as in Windows.
pub(super) fn win_digit(mods: u32, vk: u32, disabled: bool, table: impl FnOnce() -> sc::Table) -> Option<(usize, bool)> {
    if disabled || (mods != sc::MOD_WIN && mods != (sc::MOD_WIN | sc::MOD_SHIFT)) { return None; }
    let n = match vk { 0x31..=0x39 => vk as usize - 0x31, 0x30 => 9, _ => return None };
    let new_instance = mods & sc::MOD_SHIFT != 0;
    // The new bindings must not steal a chord the user already configured for another global action.
    if new_instance || n == 9 {
        let table = table();
        if sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(mods, vk)) { return None; }
    }
    Some((n, new_instance))
}

/// The volume step (`VOLKEY`'s wParam) of a key the bar takes for itself without Explorer; None leaves the key to other programs.
pub(super) fn volume_key(vk: u32, disabled: bool) -> Option<usize> {
    if disabled { return None; }
    [VK_VOLUME_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE].iter().position(|&v| v as u32 == vk)
}

pub(super) fn matches_emoji_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32, explorer_up: bool, disabled: bool) -> bool {
    if disabled {
        return false;
    }
    use i18n::shortcuts::{self as sc, Action};
    let configured = table[Action::BarEmoji as usize];
    let is_default = configured == Action::BarEmoji.default();
    if (!explorer_up || !is_default) && configured.matches(cur, vk) {
        return true;
    }
    !explorer_up
        && is_default
        && cur == sc::MOD_WIN
        && vk == VK_OEM_1 as u32
        && !sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(sc::MOD_WIN, VK_OEM_1 as u32))
}

pub(super) fn matches_bar_toggle(table: &i18n::shortcuts::Table, cur: u32, vk: u32) -> bool {
    table[Action::BarToggle as usize].matches(cur, vk)
}

/// Win+A / Win+G / Win+N / Win+P when Explorer is absent (or Win was swallowed over a protected game).
/// Leaves Explorer's own bindings and any explicit global remap alone.
pub(super) fn panel_key(table: &sc::Table, mods: u32, vk: u32, shell_sees_win: bool) -> bool {
    !shell_sees_win && mods == sc::MOD_WIN && matches!(vk, 0x41 | 0x47 | 0x4E | 0x50)
        && !sc::ALL.iter().any(|a| a.global() && table[*a as usize].matches(mods, vk))
}

/// Whether this event is a new press of a Win+key shortcut, not the auto-repeat of the key in `held`.
pub(super) fn first_press(held: &AtomicU32, vk: u32, down: bool) -> bool {
    down && held.swap(vk, Relaxed) != vk
}

/// The key in `WIN_HELD` after this event. Pressing Win clears it too: a release on the UAC or lock screen never gets here.
pub(super) fn held_after(held: u32, vk: u32, down: bool) -> u32 {
    let win = matches!(vk as u16, VK_LWIN | VK_RWIN);
    let over = if down { win } else { held == vk };
    if over { 0 } else { held }
}

/// The Alt keys Windows still holds down although their release already went by.
pub(super) fn stuck_alt(seen: u8, system: u8) -> u8 {
    let mut stuck = system & !seen;
    if seen != 0 { stuck &= !4; }
    stuck
}

/// System Alt state as recovery bits: LAlt (1), RAlt (2), and generic `VK_MENU` (4) when neither L/R key reports
/// down. Windows keeps the generic `VK_MENU` state set by injected Alt-down apart from L/R; an L/R release or
/// L/R-only recovery never clears it, so a game that exits fullscreen mid-injection leaves every key Alt+key (#4387).
/// Windows can set generic `VK_MENU` just before L/R for a real press, so bit 4 is only reported when L/R are up.
pub(super) fn alt_system_bits(lmenu_down: bool, rmenu_down: bool, generic_down: bool) -> u8 {
    let lr = lmenu_down as u8 | (rmenu_down as u8) << 1;
    lr | ((generic_down && lr == 0) as u8) << 2
}

/// Tracks LAlt (1) and RAlt (2) from events the hook sees.
pub(super) fn alt_down_after(seen: u8, vk: u32, down: bool) -> u8 {
    let bit = match vk as u16 { VK_LMENU => 1, VK_RMENU => 2, VK_MENU if !down => 3, _ => return seen };
    if down { seen | bit } else { seen & !bit }
}

/// Stuck Win keys to release on a non-Win key-down or foreground switch, skipping remote desktop sessions.
pub(super) fn win_recovery_mask(seen: u8, system: u8, remote_fg: bool) -> u8 {
    if remote_fg { return 0; }
    super::synth::stuck_win(seen, system)
}

/// Stuck Alt keys to release on a non-Alt key-down, skipping AltGr (`Ctrl+RAlt`), remote desktop, and active Alt+Tab.
/// Generic `VK_MENU` (4) is also masked under Ctrl: Windows may set it just before RAlt for a real AltGr chord.
pub(super) fn alt_recovery_mask(seen: u8, system: u8, ctrl_down: bool, remote_fg: bool, switching: bool) -> u8 {
    if remote_fg || switching { return 0; }
    let stuck = stuck_alt(seen, system);
    if ctrl_down { stuck & !(2 | 4) } else { stuck }
}

/// `(vk, extended)` releases for the bits `alt_recovery_mask` returns: LAlt (1), RAlt (2), generic Alt (4).
pub(super) fn alt_release_targets(stuck: u8) -> impl Iterator<Item = (u16, bool)> {
    [(1, VK_LMENU, false), (2, VK_RMENU, true), (4, VK_MENU, false)]
        .into_iter()
        .filter_map(move |(bit, vk, ext)| (stuck & bit != 0).then_some((vk, ext)))
}

/// The lock keys: the system toggles them on the press itself, so a key the hook eats never reaches the
/// toggle (no Caps/Num/Scroll Lock state, LED included, #2936). The generic swallow paths must let them
/// through; an explicit configured shortcut on one still goes through `handle_shortcuts`.
pub(super) fn is_lock_key(vk: u32) -> bool {
    matches!(vk as u16, VK_CAPITAL | VK_NUMLOCK | VK_SCROLL)
}

/// Only swallow a key-down during stuck-modifier recovery when a synthetic release was actually queued and the key
/// itself is neither a modifier nor a lock key (eating a modifier desyncs its own tracked state, eating a lock
/// key loses the toggle; eating when blocked freezes input).
pub(super) fn should_swallow_on_recovery(queued: bool, vk: u32) -> bool {
    queued && !sc::is_modifier_vk(vk) && !is_lock_key(vk)
}

/// Swallow a fresh `Win` down when `SendInput` is blocked (so `0xE8` cannot mask lone `Win` on release) and
/// Windows does not already hold that `Win` key stuck down (`!sys_down`, #3152):
/// - on a normal desktop (`!fullscreen`), swallow regardless of `explorer_up` so `DOWN` + `UP` are cleanly paired
///   under both Explorer and `ReplaceExplorer=1` (`ShellAppRuntime`, #5205); normal unblocked windows still have
///   `blocked == false`, so third-party `Win+` chords (e.g. PowerToys `Win+Ctrl+T`, #3941) keep seeing the real key;
/// - in fullscreen, swallow only while Explorer is running so protected games without Explorer keep passing through.
pub(super) fn should_swallow_win_down(blocked: bool, sys_down: bool, explorer_up: bool, fullscreen: bool) -> bool {
    blocked && !sys_down && (explorer_up || !fullscreen)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WinUpAction {
    /// Leave the real release to the OS, fullscreen game, remote desktop, or `#3152` unstick tap without opening Start.
    Pass,
    /// Open WinRust Start and let the real release pass so `VK_LWIN`/`VK_RWIN` is never left stuck down in `win32k`
    /// when `WM_KEYDOWN` was not swallowed and no synthetic release was queued (#3152, #5205).
    OpenAndPass,
    /// Open WinRust Start and swallow the real release (valid ONLY when `WM_KEYDOWN` was swallowed or `kb-synth`
    /// queued `[0xE8, Win-up]`).
    OpenAndSwallow,
}

/// Decides how a lone `Win` release is handled while upholding the strict `WH_KEYBOARD_LL` down/up pairing invariant:
/// - over a remote desktop (`remote_fg`), pass through cleanly;
/// - ONLY when `WM_KEYDOWN` was swallowed (`swallowed_down`) or `kb-synth` queued `[0xE8, Win-up]` (`queued`),
///   swallow `WM_KEYUP` and open WinRust Start (`OpenAndSwallow`);
/// - otherwise (`!swallowed_down && !queued`), NEVER swallow hardware `WM_KEYUP` (which would strand `Win` stuck down):
///   pass silently on fullscreen games or `#3152` unstick taps (`fullscreen || unstick_tap` -> `Pass`), else open
///   WinRust Start while letting hardware `WM_KEYUP` pass (`OpenAndPass`), relying on `HSHELL_TASKMAN`/`SC_TASKLIST`,
///   stock-Start dismissal, and `shell_block` foreground kill as backstops (#5205).
pub(super) fn lone_win_up_action(
    swallowed_down: bool,
    queued: bool,
    fullscreen: bool,
    remote_fg: bool,
    unstick_tap: bool,
) -> WinUpAction {
    if remote_fg {
        return WinUpAction::Pass;
    }
    if swallowed_down || queued {
        return WinUpAction::OpenAndSwallow;
    }
    if fullscreen || unstick_tap {
        return WinUpAction::Pass;
    }
    WinUpAction::OpenAndPass
}

/// Synthetic mask events that mark `Win` as used by a chord (`0xE8` key-down used by Windows/WinRust, or `0xFF`
/// key-up/down injected by third-party hooks such as PowerToys and AutoHotkey, #3941).
pub(super) fn is_win_mask_vk(vk: u32, down: bool) -> bool {
    (vk == 0xE8 && down) || vk == 0xFF
}

/// True when a `Win+<key>` chord requested `0xE8` masking during this `Win` hold and `kb-synth` has not confirmed it yet.
pub(super) fn chord_needs_masked_release(chord_needs_e8: bool, session: u64, masked_session: u64) -> bool {
    chord_needs_e8 && session != 0 && masked_session != session
}

/// Tracks consecutive `RecoverRelease` attempts where `SendInput` returned success yet the key stayed logically down
/// (UIPI or kernel anti-cheat silent drop): two consecutive drops trip `SENDINPUT_BLOCKED` so recovery never loops.
pub(super) fn drop_streak_blocks(still_stuck: bool, streak: u8) -> (u8, bool) {
    if !still_stuck { return (0, false); }
    let next = streak.saturating_add(1);
    (next, next >= 2)
}

/// Windows UIPI blocks `SendInput` to higher-integrity targets and to UIAccess targets at the same integrity level.
pub(super) fn uipi_blocks_send_input(my_il: u32, my_uiaccess: bool, fg_il: u32, fg_uiaccess: bool) -> bool {
    fg_il > my_il || (fg_il == my_il && fg_uiaccess && !my_uiaccess)
}

#[test]
fn lock_keys_are_the_three_toggles_only() {
    for vk in [VK_CAPITAL, VK_NUMLOCK, VK_SCROLL] {
        assert!(is_lock_key(vk as u32), "vk {vk:#x}");
    }
    for vk in [b'A' as u16, VK_F1, VK_LWIN, VK_CAPITAL + 1, VK_SCROLL + 1] {
        assert!(!is_lock_key(vk as u32), "vk {vk:#x}");
    }
}

#[test]
fn a_held_win_shortcut_acts_once_per_press() {
    const WIN: u32 = VK_LWIN as u32;
    let presses = |keys: &[(u32, bool)]| {
        let held = AtomicU32::new(0);
        keys.iter().filter(|&&(vk, down)| {
            held.store(held_after(held.load(Relaxed), vk, down), Relaxed);
            vk != WIN && first_press(&held, vk, down)
        }).count()
    };
    let (win, one, one_up, two) = ((WIN, true), (0x31, true), (0x31, false), (0x32, true));
    assert_eq!(presses(&[win, one, one, one, one_up]), 1, "auto-repeat");
    assert_eq!(presses(&[win, one, one_up, one, one_up]), 2, "pressed twice while Win stays down");
    assert_eq!(presses(&[win, one, two, two]), 2, "another key");
    // UAC or the lock screen took the releases: the next Win press starts over
    assert_eq!(presses(&[win, one, win, one]), 2, "a lost release");
}

#[test]
fn lone_win_up_never_swallows_unpaired_release_and_keeps_fullscreen_remote_unstick_exceptions() {
    // Paired swallow (WM_KEYDOWN was swallowed) or queued synthetic [0xE8, Win-up]: swallow real release and open Start.
    assert_eq!(lone_win_up_action(true, false, false, false, false), WinUpAction::OpenAndSwallow);
    assert_eq!(lone_win_up_action(true, false, true, false, false), WinUpAction::OpenAndSwallow);
    assert_eq!(lone_win_up_action(false, true, false, false, false), WinUpAction::OpenAndSwallow);
    assert_eq!(lone_win_up_action(false, true, true, false, false), WinUpAction::OpenAndSwallow);

    // Unpaired release (!swallowed_down && !queued): NEVER swallow hardware WM_KEYUP (would strand Win down in win32k).
    assert_eq!(lone_win_up_action(false, false, false, false, false), WinUpAction::OpenAndPass);
    // #3152 unstick tap (sys_down was true at key-down): pass hardware WM_KEYUP cleanly without opening Start.
    assert_eq!(lone_win_up_action(false, false, false, false, true), WinUpAction::Pass);
    assert_eq!(lone_win_up_action(false, false, true, false, true), WinUpAction::Pass);

    // Fullscreen game with unswallowed down and no queued release, or any remote desktop: pass cleanly.
    assert_eq!(lone_win_up_action(false, false, true, false, false), WinUpAction::Pass);
    assert_eq!(lone_win_up_action(false, false, false, true, false), WinUpAction::Pass);
    assert_eq!(lone_win_up_action(false, true, false, true, false), WinUpAction::Pass);
    assert_eq!(lone_win_up_action(true, false, false, true, false), WinUpAction::Pass);
}
