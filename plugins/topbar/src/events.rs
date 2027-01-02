//! topbar: window events and the keyboard hook helpers.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

thread_local! {
    pub(super) static APP_FG: Cell<HWND> = const { Cell::new(null_mut()) }; // last foreground window that is not ours: the language button acts on it
}

/// The app window the user is typing in: the foreground window, or, while our own bar / panel / menu holds the
/// foreground (after a right click, a closed Start...), the last app window that had it.
pub(super) unsafe fn app_window() -> HWND {
    let fg = GetForegroundWindow();
    let mut pid = 0u32;
    GetWindowThreadProcessId(fg, &mut pid);
    if !fg.is_null() && pid != std::process::id() {
        APP_FG.set(fg);
        return fg;
    }
    let last = APP_FG.get();
    if IsWindow(last) != 0 { last } else { fg }
}

/// Whether a view signature change warrants repainting the bar.
pub(crate) fn should_repaint(sig: u64, last: u64) -> bool {
    sig != last
}

/// Repaints (GDI+, the costly part) only when something shown changed.
pub(super) unsafe fn repaint_if_changed(hwnd: HWND, tick: bool) {
    if tick && mac_dock() {
        mac::tick(hwnd);
        second::tick();
    } else if tick {
        mac::corner_hide();
    }
    let (last, _) = SIG.get();
    let s = view_sig();
    if should_repaint(s, last) {
        SIG.set((s, 0));
        InvalidateRect(hwnd, null(), 0);
        second::invalidate();
    }
}

/// Pure filter deciding whether a WinEvent for a window can change taskbar buttons.
pub(crate) fn win_event_relevant(ev: u32, known: bool, top: bool, visible: bool, tool_only: bool, uncombine: bool) -> bool {
    match ev {
        0x8001 | 0x8003 | 0x8017 => known, // destroyed, hidden, cloaked: only relevant if already on the bar
        0x800C => if known { uncombine } else { top && visible && !tool_only }, // title set
        0x8000 | 0x8002 | 0x8018 => known || (top && visible && !tool_only), // created, shown, uncloaked
        _ => known || top, // minimize start/end
    }
}

/// Centers Windows' `OpenWith.exe` dialog once when it opens (it can spawn off-screen without Explorer as the shell).
/// If the user later drags the dialog, it stays where they put it until closed and reopened.
unsafe fn center_open_with_once(ev: u32, w: HWND) {
    use std::sync::atomic::AtomicUsize;
    static LAST_HWND: AtomicUsize = AtomicUsize::new(0);
    let key = w as usize;
    if ev == 0x8001 {
        if LAST_HWND.load(Relaxed) == key {
            LAST_HWND.store(0, Relaxed);
        }
        return;
    }
    if !matches!(ev, 0x0003 | 0x8002 | 0x8018) || LAST_HWND.load(Relaxed) == key || GetAncestor(w, GA_PARENT) != GetDesktopWindow() {
        return;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    if pid != 0 && i18n::proc::exe_name(pid).is_some_and(|n| n.eq_ignore_ascii_case("openwith.exe")) && i18n::place::reposition_dialog(w as _, true) {
        LAST_HWND.store(key, Relaxed);
    }
}

/// Whether a foreground stock Start/Search host window should be pushed away instead of taking focus or
/// dismissing WinRust's Start flyout (#3770, #5205). Lazy closures avoid window lookups or IFEO reads for ordinary apps.
pub(crate) fn should_dismiss_stock_start(
    stock_start: bool,
    start_menu_host: bool,
    suppressing: bool,
    own_start_open: bool,
    explorer_up: bool,
    launcher_visible: impl FnOnce() -> bool,
    blocked: impl FnOnce() -> bool,
) -> bool {
    if !stock_start {
        return false;
    }
    suppressing
        || own_start_open
        || (start_menu_host && !explorer_up)
        || launcher_visible()
        || blocked()
}

/// Whether a WinEvent should take the taskbar re-hide fast path before regular button filtering or `WIN_DIRTY`.
pub(crate) fn should_try_taskbar_rehide(has_bar: bool, ev: u32) -> bool {
    has_bar && taskbar::is_taskbar_show_event(ev)
}

/// Window events (WINEVENT_OUTOFCONTEXT: delivered on the bar's thread inside GetMessageW). Instead of enumerating every
/// window twice a second, the bar looks again ~30 ms after something that can change a button happened.
pub(super) unsafe extern "system" fn win_event(_: windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK, ev: u32, w: HWND, id: i32, child: i32, _: u32, _: u32) {
    if id != 0 || child != 0 || w.is_null() {
        return; // only whole windows (not carets, cursors, parts of controls)
    }
    let _win_event_guard = taskbar::WinEventGuard::enter();
    let bar = BAR.load(Relaxed) as HWND;
    if should_try_taskbar_rehide(!bar.is_null(), ev) && taskbar::on_taskbar_shown(w, bar) {
        return;
    }
    if matches!(ev, 0x8002 | 0x8018) { notify_ui::native::on_show(w); }
    center_open_with_once(ev, w);
    if ev == 0x0017 { switcher::recent::restored(w); } // EVENT_SYSTEM_MINIMIZEEND
    if ev == 0x8001 {
        apps::forget_tracked_window(w);
    } else if matches!(ev, 0x0003 | 0x0016 | 0x0017 | 0x8000 | 0x8002 | 0x800C | 0x8018) {
        apps::note_tracked_window(w);
    }
    if ev == 0x8001 || (ev == 0x8003 && IsWindowVisible(w) == 0) {
        snap_group::remove_window(w);
        switcher::recent::forget(w);
        crate::menu_dismiss::forget_foreground(w);
        sw_remove_window(w); // EVENT_OBJECT_DESTROY / HIDE (including apps that close to the tray)
        drop_target::note_window(w, false); // gone or hidden: a drag can bring it no more
    }
    if bar.is_null() {
        return;
    }
    let known = || BTNS.with_borrow(|b| b.iter().any(|b| b.wins.contains(&w)));
    let top = || GetAncestor(w, GA_PARENT) == GetDesktopWindow();
    let relevant = match ev {
        0x0003 => {
            let mut pid = 0;
            GetWindowThreadProcessId(w, &mut pid);
            let fg = GetForegroundWindow();
            if w == fg {
                switcher::recent::foreground(w);
                tray_foreground_changed(w, pid);
                update_remote_fg(w);
                drop_target::note_window(w, true); // the activation history a drag's bring picks from
            } else if !fg.is_null() {
                // Focus moved past `w` during a rapid launch chain (launcher -> splash -> game): keep REMOTE_FG / SENDINPUT_BLOCKED current.
                update_remote_fg(fg);
            }
            if pid == windows_sys::Win32::System::Threading::GetCurrentProcessId() { return; }
            crate::menu_dismiss::note_foreground(w);
            // Windows' own Start can still come up over ours when the injected Win mask is lost (an app that just
            // crashed, a busy input queue) or via ShellAppRuntime without Explorer (#3770, #5205). Send it away
            // whenever our Start/launcher is open, StartMenuExperienceHost is active without Explorer, or IFEO blocks it.
            let fg_exe = exe_of(w);
            let mut launcher = None;
            let mut get_launcher = || *launcher.get_or_insert_with(|| crate::run::launcher_hwnd());
            if should_dismiss_stock_start(
                crate::run::is_stock_start_exe(&fg_exe),
                crate::run::is_start_menu_exe(&fg_exe),
                crate::run::suppressing_stock_start(),
                fly::is_open(fly::Kind::Start),
                EXPLORER_UP.load(Relaxed),
                || {
                    let l = get_launcher();
                    !l.is_null() && IsWindowVisible(l) != 0
                },
                || winrust_common::shell_block::is_exe_blocked(&fg_exe),
            ) {
                // Only yank focus when this event still reflects the live foreground window (avoid stale WinEvents).
                if w == fg {
                    let l = get_launcher();
                    let launcher_vis = !l.is_null() && IsWindowVisible(l) != 0;
                    let prev = APP_FG.get();
                    let valid_prev = !prev.is_null() && IsWindow(prev) != 0 && IsWindowVisible(prev) != 0 && !crate::run::is_stock_start(prev);
                    let target = fly::current_hwnd()
                        .or_else(|| launcher_vis.then_some(l))
                        .or_else(|| valid_prev.then_some(prev));
                    if let Some(target) = target.filter(|&t| t != w) {
                        crate::run::allow_fg(target);
                        force_fg(target);
                    }
                }
            } else {
                APP_FG.set(w);
                fly::on_external_foreground();
            }
            island::wake(); // back on top of the newly active app at once
            shelf::update(); // the dot under the app in front
            second::notches();
            clear_bar_reveal();
            fs_update(bar); // EVENT_SYSTEM_FOREGROUND: the active button and fullscreen may change
            paint::sync_opaque_maximized(bar);
            if opt(Opt::NoLang) == 0 {
                refresh_lang();
            }
            lang::sync_poll_rate(bar);
            true
        }
        _ => {
            if fullscreen::win_event_checks_fullscreen(ev, w as isize, FS_WND.get()) {
                fs_update(bar);
            }
            let known = known();
            let top = if known { false } else { top() };
            let visible = if top { IsWindowVisible(w) != 0 } else { false };
            let tool_only = if visible {
                let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
                ex & WS_EX_TOOLWINDOW != 0 && ex & WS_EX_APPWINDOW == 0
            } else {
                false
            };
            win_event_relevant(ev, known, top, visible, tool_only, uncombine())
        }
    };
    if relevant && !WIN_DIRTY.replace(true) {
        SetTimer(bar, 8, 30, None);
    }
}

/// Stream the same length and ordered pairs as a Vec, without allocating per button.
fn hash_windows(wins: &[HWND], mut iconic: impl FnMut(HWND) -> i32, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    wins.len().hash(h);
    for &w in wins {
        (w as usize, iconic(w)).hash(h);
    }
}

/// Hash of the window buttons, tray icons and system status.
pub(super) unsafe fn view_sig() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    crate::devbat::list().hash(&mut h);
    BTNS.with_borrow(|buttons| {
        for b in buttons {
            (b.pin, b.icon as usize, &b.title).hash(&mut h);
            hash_windows(&b.wins, |w| IsIconic(w), &mut h);
        }
    });
    let p = pal();
    (uncombine(), GetForegroundWindow() as usize, BAT.get(), (CHARGING.load(Relaxed), SAVER.load(Relaxed)), VOL.get(), WIFI.get(), INET.get(), EXPLORER_UP.load(Relaxed), clock_texts()).hash(&mut h);
    (style().name(), p.bg, p.text, p.accent, i18n::style::bar_opacity(), opt(Opt::OpaqueMaximized), opt(Opt::FlatBar), opt(Opt::NoTrayLine), i18n::style::glass_cfg(), i18n::style::icon_size(), i18n::style::custom_colors()).hash(&mut h);
    PINS.with_borrow(|pins| pins.iter().for_each(|p| (p.icon as usize, p.file_manager).hash(&mut h)));
    tray::drawn_sig(&mut h);
    h.finish()
}

/// Builds one atomic press-then-reverse-release batch so a mid-chord focus change never leaves a modifier stuck down.
pub(super) fn build_chord_inputs(vks: &[u16]) -> Vec<INPUT> {
    let ext = |vk: u16| if matches!(vk, VK_LWIN | VK_RWIN | VK_RMENU | VK_RCONTROL | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) { KEYEVENTF_EXTENDEDKEY } else { 0 };
    let mut seq = Vec::with_capacity(vks.len() * 2);
    for &v in vks { seq.push(key_input(v, ext(v), SYNTH_TAG)); }
    for &v in vks.iter().rev() { seq.push(key_input(v, KEYEVENTF_KEYUP | ext(v), SYNTH_TAG)); }
    seq
}

/// Presses the keys in order, releases them in reverse (e.g. Win+A) in one atomic `SendInput` batch.
pub(super) unsafe fn keys(vks: &[u16]) {
    try_keys(vks);
}

/// Callers with a local fallback can tell if Windows refused the batch.
pub(super) unsafe fn try_keys(vks: &[u16]) -> bool {
    let seq = build_chord_inputs(vks);
    !seq.is_empty() && SendInput(seq.len() as u32, seq.as_ptr(), size_of::<INPUT>() as i32) == seq.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{DefaultHasher, Hash, Hasher};

    #[test]
    fn streamed_windows_match_collected_signature() {
        let wins = [10usize as HWND, 20usize as HWND, 30usize as HWND];
        for n in 0..=wins.len() {
            let mut actual = DefaultHasher::new();
            let mut expected = DefaultHasher::new();
            let mut calls = 0;
            hash_windows(&wins[..n], |w| {
                calls += 1;
                i32::from(w == wins[1])
            }, &mut actual);
            [(10usize, 0i32), (20, 1), (30, 0)][..n].hash(&mut expected);
            assert_eq!(calls, n);
            assert_eq!(actual.finish(), expected.finish());
        }
    }

    #[test]
    fn should_repaint_only_when_signature_changes() {
        assert!(!should_repaint(42, 42));
        assert!(should_repaint(43, 42));
        assert!(should_repaint(0, u64::MAX));
    }

    #[test]
    fn taskbar_show_and_uncloak_short_circuit_independently_of_win_dirty() {
        let prev_dirty = WIN_DIRTY.replace(true);
        for ev in [0x8002, 0x8018] {
            assert!(should_try_taskbar_rehide(true, ev));
            assert!(WIN_DIRTY.get());
            assert!(!should_try_taskbar_rehide(false, ev));
            // an unlisted tool-window taskbar would be ignored by the ordinary button filter
            assert!(!win_event_relevant(ev, false, true, true, true, false));
        }
        assert!(!should_try_taskbar_rehide(true, 0x8003));
        assert!(!should_try_taskbar_rehide(true, 0x8000));
        WIN_DIRTY.set(prev_dirty);
    }

    #[test]
    fn win_event_filter_drops_irrelevant_hidden_and_tool_events() {
        // Destroy (0x8001), Hide (0x8003), Cloaked (0x8017): only relevant for windows already on the bar
        for ev in [0x8001, 0x8003, 0x8017] {
            assert!(win_event_relevant(ev, true, false, false, false, false));
            assert!(!win_event_relevant(ev, false, true, true, false, false));
        }
        // Create (0x8000), Show (0x8002), Uncloaked (0x8018): ignore hidden, child, or tool-only unknown windows
        for ev in [0x8000, 0x8002, 0x8018] {
            assert!(win_event_relevant(ev, true, false, false, false, false));
            assert!(win_event_relevant(ev, false, true, true, false, false));
            assert!(!win_event_relevant(ev, false, false, true, false, false));
            assert!(!win_event_relevant(ev, false, true, false, false, false));
            assert!(!win_event_relevant(ev, false, true, true, true, false));
        }
        // Name change (0x800C): known windows only matter when uncombined; unknown only if visible top-level non-tool
        assert!(!win_event_relevant(0x800C, true, true, true, false, false));
        assert!(win_event_relevant(0x800C, true, true, true, false, true));
        assert!(win_event_relevant(0x800C, false, true, true, false, false));
        assert!(!win_event_relevant(0x800C, false, true, false, false, false));
        assert!(!win_event_relevant(0x800C, false, true, true, true, false));
    }

    #[test]
    fn chord_inputs_batch_downs_and_reverse_ups_with_extended_flags() {
        let seq = build_chord_inputs(&[VK_LWIN, VK_TAB]);
        let items: Vec<(u16, u32, usize)> = seq.iter().map(|i| unsafe { (i.Anonymous.ki.wVk, i.Anonymous.ki.dwFlags, i.Anonymous.ki.dwExtraInfo) }).collect();
        assert_eq!(items, [
            (VK_LWIN, KEYEVENTF_EXTENDEDKEY, SYNTH_TAG),
            (VK_TAB, 0, SYNTH_TAG),
            (VK_TAB, KEYEVENTF_KEYUP, SYNTH_TAG),
            (VK_LWIN, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY, SYNTH_TAG),
        ]);
        assert!(build_chord_inputs(&[]).is_empty());
    }

    #[test]
    fn stock_start_dismissal_covers_replace_explorer_and_blocked_hosts() {
        // Non-stock-start windows never trigger dismissal, launcher lookups, or IFEO reads.
        assert!(!should_dismiss_stock_start(
            false,
            false,
            true,
            true,
            false,
            || panic!("must not query launcher"),
            || panic!("must not query IFEO"),
        ));
        // StartMenuExperienceHost without Explorer (ReplaceExplorer=1) is dismissed before touching launcher or IFEO (#5205).
        assert!(should_dismiss_stock_start(
            true,
            true,
            false,
            false,
            false,
            || panic!("short-circuited"),
            || panic!("short-circuited"),
        ));
        // Explicitly blocked stock Start/Search host is dismissed even with Explorer running.
        assert!(should_dismiss_stock_start(true, true, false, false, true, || false, || true));
        assert!(should_dismiss_stock_start(true, false, false, false, true, || false, || true));
        // Unblocked SearchHost with Explorer up and no active suppression/Start/launcher stays untouched.
        assert!(!should_dismiss_stock_start(true, false, false, false, true, || false, || false));
        // Active suppression, open Start, or visible launcher still dismisses stock Start/Search.
        assert!(should_dismiss_stock_start(true, false, true, false, true, || false, || false));
        assert!(should_dismiss_stock_start(true, false, false, true, true, || false, || false));
        assert!(should_dismiss_stock_start(true, false, false, false, true, || true, || false));
    }
}
