//! Built-in Alt+Shift / Ctrl+Shift layout-switch chord detector while a topbar flyout is open.
//!
//! On Windows 11 (especially elevated `WS_EX_TOOLWINDOW` popups or Explorer-replaced shells),
//! the system input switcher can ignore `Alt+Shift` while a flyout owns foreground. This module
//! observes clean modifier-only chords on the keyboard hook thread without swallowing modifier
//! key-ups (avoiding stuck modifiers) and posts a fallback message to the bar thread.

use super::*;

/// Windows `HKCU\Keyboard Layout\Toggle` `"Language Hotkey"` mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum ToggleHotkey {
    LeftAltShift = 1,
    CtrlShift = 2,
    None = 3,
}

impl ToggleHotkey {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::LeftAltShift,
            2 => Self::CtrlShift,
            _ => Self::None,
        }
    }
}

/// Parses Windows' `"Language Hotkey"` registry string (`"1"` = Left Alt+Shift, `"2"` = Ctrl+Shift,
/// `"3"` = disabled, `"4"` = grave accent). Missing or empty defaults to Left Alt+Shift.
pub(crate) fn parse_toggle_hotkey(raw: Option<&str>) -> ToggleHotkey {
    match raw.map(str::trim) {
        None | Some("") | Some("1") => ToggleHotkey::LeftAltShift,
        Some("2") => ToggleHotkey::CtrlShift,
        _ => ToggleHotkey::None,
    }
}

static LANG_TOGGLE: AtomicU8 = AtomicU8::new(ToggleHotkey::LeftAltShift as u8);

/// Refreshes the cached layout-toggle hotkey from the registry. Called off the keyboard hook thread.
pub(crate) fn sync_lang_toggle() {
    let raw = winrust_common::reg::get_text(r"HKCU\Keyboard Layout\Toggle", "Language Hotkey");
    LANG_TOGGLE.store(parse_toggle_hotkey(raw.as_deref()) as u8, Relaxed);
}

/// Modifier key state after applying the current hook event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChordMods {
    pub lalt: bool,
    pub ralt: bool,
    pub lctrl: bool,
    pub rctrl: bool,
    pub lshift: bool,
    pub rshift: bool,
    pub win: bool,
}

impl ChordMods {
    /// Applies the current `(vk, down)` event so we do not depend on whether `GetAsyncKeyState`
    /// already reflects the in-flight `WH_KEYBOARD_LL` event.
    pub(crate) fn with_key(mut self, vk: u32, down: bool) -> Self {
        match vk as u16 {
            VK_LMENU => self.lalt = down,
            VK_RMENU => self.ralt = down,
            VK_MENU => {
                if down {
                    self.lalt = true;
                } else {
                    self.lalt = false;
                    self.ralt = false;
                }
            }
            VK_LCONTROL => self.lctrl = down,
            VK_RCONTROL => self.rctrl = down,
            VK_CONTROL => {
                if down {
                    self.lctrl = true;
                } else {
                    self.lctrl = false;
                    self.rctrl = false;
                }
            }
            VK_LSHIFT => self.lshift = down,
            VK_RSHIFT => self.rshift = down,
            VK_SHIFT => {
                if down {
                    self.lshift = true;
                } else {
                    self.lshift = false;
                    self.rshift = false;
                }
            }
            VK_LWIN | VK_RWIN if down => self.win = true,
            _ => {}
        }
        self
    }

    fn ctrl(self) -> bool { self.lctrl || self.rctrl }
    fn shift(self) -> bool { self.lshift || self.rshift }
}

fn is_chord_key(mode: ToggleHotkey, vk: u32) -> bool {
    match mode {
        ToggleHotkey::LeftAltShift => matches!(vk as u16, VK_LMENU | VK_MENU | VK_LSHIFT | VK_RSHIFT | VK_SHIFT),
        ToggleHotkey::CtrlShift => matches!(vk as u16, VK_LCONTROL | VK_RCONTROL | VK_CONTROL | VK_LSHIFT | VK_RSHIFT | VK_SHIFT),
        ToggleHotkey::None => false,
    }
}

/// Pure state machine for clean modifier-only layout-switch chords (`Left Alt+Shift` or `Ctrl+Shift`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LangChord {
    armed: bool,
    before_hkl: usize,
    tainted: bool,
}

impl LangChord {
    pub(crate) fn reset(&mut self) {
        self.armed = false;
        self.before_hkl = 0;
        self.tainted = false;
    }

    /// Processes one key event. Returns `Some(before_hkl)` on the clean release of a valid chord
    /// while a flyout is open and multiple layouts are installed; returns `None` otherwise.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        mode: ToggleHotkey,
        vk: u32,
        down: bool,
        mods: ChordMods,
        flyout_open: bool,
        can_switch: bool,
        current_hkl: impl FnOnce() -> usize,
    ) -> Option<usize> {
        if mode == ToggleHotkey::None || !flyout_open || !can_switch {
            self.reset();
            return None;
        }
        let (both_held, any_held, disallowed) = match mode {
            ToggleHotkey::LeftAltShift => (
                mods.lalt && mods.shift(),
                mods.lalt || mods.shift(),
                mods.ralt || mods.ctrl() || mods.win,
            ),
            ToggleHotkey::CtrlShift => (
                mods.ctrl() && mods.shift(),
                mods.ctrl() || mods.shift(),
                mods.lalt || mods.ralt || mods.win,
            ),
            ToggleHotkey::None => unreachable!(),
        };
        if !is_chord_key(mode, vk) {
            if down && (any_held || self.armed) {
                self.tainted = true;
                self.armed = false;
                self.before_hkl = 0;
            }
            return None;
        }
        if disallowed {
            self.tainted = true;
            self.armed = false;
            self.before_hkl = 0;
            return None;
        }
        if down {
            if both_held && !self.tainted && !self.armed {
                self.armed = true;
                self.before_hkl = current_hkl();
            }
            return None;
        }
        if self.armed && !both_held {
            let before = self.before_hkl;
            self.armed = false;
            self.before_hkl = 0;
            if !any_held {
                self.tainted = false;
            }
            return (before != 0).then_some(before);
        }
        if !any_held {
            self.reset();
        }
        None
    }
}

thread_local! {
    static FLYOUT_CHORD: RefCell<LangChord> = const { RefCell::new(LangChord { armed: false, before_hkl: 0, tainted: false }) };
}

pub(super) fn reset_flyout_lang_chord() {
    FLYOUT_CHORD.with_borrow_mut(LangChord::reset);
}

/// Observes a keyboard hook event for clean flyout layout-switch chords without swallowing any keys.
pub(super) unsafe fn observe_flyout_lang_chord(k: &KBDLLHOOKSTRUCT, down: bool) {
    let flyout_open = !crate::fly::active_hwnd().is_null() && !SWITCHING.load(Relaxed);
    let can_switch = crate::lang::CAN_SWITCH.load(Relaxed);
    let mode = ToggleHotkey::from_u8(LANG_TOGGLE.load(Relaxed));
    if mode == ToggleHotkey::None || !flyout_open || !can_switch {
        reset_flyout_lang_chord();
        return;
    }
    let held = |vk: u16| GetAsyncKeyState(vk as i32) < 0;
    let mods = ChordMods {
        lalt: held(VK_LMENU),
        ralt: held(VK_RMENU),
        lctrl: held(VK_LCONTROL),
        rctrl: held(VK_RCONTROL),
        lshift: held(VK_LSHIFT),
        rshift: held(VK_RSHIFT),
        win: held(VK_LWIN) || held(VK_RWIN) || WIN_DOWN.load(Relaxed) != 0,
    }
    .with_key(k.vkCode, down);
    let bar_tid = crate::BAR_TID.load(Relaxed);
    let before = FLYOUT_CHORD.with_borrow_mut(|chord| {
        chord.step(mode, k.vkCode, down, mods, flyout_open, can_switch, || {
            if bar_tid != 0 { GetKeyboardLayout(bar_tid) as usize } else { 0 }
        })
    });
    if let Some(before_hkl) = before {
        let bar = BAR.load(Relaxed) as HWND;
        if !bar.is_null() {
            PostMessageW(bar, NEXT_LANG, 2, before_hkl as LPARAM);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: usize = 0x0409_0409;
    const RU: usize = 0x0419_0419;

    fn run_seq(mode: ToggleHotkey, seq: &[(u16, bool)], hkl: usize) -> Vec<usize> {
        let mut chord = LangChord::default();
        let mut mods = ChordMods::default();
        let mut fired = Vec::new();
        for &(vk, down) in seq {
            mods = mods.with_key(vk as u32, down);
            if let Some(before) = chord.step(mode, vk as u32, down, mods, true, true, || hkl) {
                fired.push(before);
            }
        }
        fired
    }

    #[test]
    fn parse_toggle_hotkey_handles_windows_values() {
        assert_eq!(parse_toggle_hotkey(None), ToggleHotkey::LeftAltShift);
        assert_eq!(parse_toggle_hotkey(Some("")), ToggleHotkey::LeftAltShift);
        assert_eq!(parse_toggle_hotkey(Some("1")), ToggleHotkey::LeftAltShift);
        assert_eq!(parse_toggle_hotkey(Some(" 2 ")), ToggleHotkey::CtrlShift);
        assert_eq!(parse_toggle_hotkey(Some("3")), ToggleHotkey::None);
        assert_eq!(parse_toggle_hotkey(Some("4")), ToggleHotkey::None);
    }

    #[test]
    fn clean_left_alt_shift_fires_once_in_either_order() {
        assert_eq!(
            run_seq(ToggleHotkey::LeftAltShift, &[(VK_LMENU, true), (VK_LSHIFT, true), (VK_LSHIFT, false), (VK_LMENU, false)], EN),
            vec![EN]
        );
        assert_eq!(
            run_seq(ToggleHotkey::LeftAltShift, &[(VK_RSHIFT, true), (VK_LMENU, true), (VK_LMENU, false), (VK_RSHIFT, false)], EN),
            vec![EN]
        );
    }

    #[test]
    fn holding_alt_and_tapping_shift_twice_cycles_twice() {
        let mut chord = LangChord::default();
        let mut mods = ChordMods::default();
        let mut current = EN;
        let mut fired = Vec::new();
        for &(vk, down) in &[
            (VK_LMENU, true),
            (VK_LSHIFT, true),
            (VK_LSHIFT, false),
            (VK_LSHIFT, true),
            (VK_LSHIFT, false),
            (VK_LMENU, false),
        ] {
            mods = mods.with_key(vk as u32, down);
            if let Some(before) = chord.step(ToggleHotkey::LeftAltShift, vk as u32, down, mods, true, true, || current) {
                fired.push(before);
                current = if current == EN { RU } else { EN };
            }
        }
        assert_eq!(fired, vec![EN, RU]);
    }

    #[test]
    fn key_repeat_while_holding_chord_fires_only_once_on_release() {
        assert_eq!(
            run_seq(
                ToggleHotkey::LeftAltShift,
                &[(VK_LMENU, true), (VK_LSHIFT, true), (VK_LSHIFT, true), (VK_LSHIFT, true), (VK_LSHIFT, false), (VK_LMENU, false)],
                EN,
            ),
            vec![EN]
        );
    }

    #[test]
    fn alt_shift_tab_and_other_chords_do_not_trigger() {
        assert!(run_seq(
            ToggleHotkey::LeftAltShift,
            &[(VK_LMENU, true), (VK_LSHIFT, true), (VK_TAB, true), (VK_TAB, false), (VK_LSHIFT, false), (VK_LMENU, false)],
            EN,
        ).is_empty());
        // Right Alt (AltGr) + Shift must never trigger Left Alt + Shift.
        assert!(run_seq(
            ToggleHotkey::LeftAltShift,
            &[(VK_RMENU, true), (VK_LSHIFT, true), (VK_LSHIFT, false), (VK_RMENU, false)],
            EN,
        ).is_empty());
        // Ctrl+Alt+Shift must not trigger either mode.
        assert!(run_seq(
            ToggleHotkey::LeftAltShift,
            &[(VK_LCONTROL, true), (VK_LMENU, true), (VK_LSHIFT, true), (VK_LSHIFT, false), (VK_LMENU, false), (VK_LCONTROL, false)],
            EN,
        ).is_empty());
    }

    #[test]
    fn ctrl_shift_mode_and_disabled_mode_are_respected() {
        assert_eq!(
            run_seq(ToggleHotkey::CtrlShift, &[(VK_LCONTROL, true), (VK_LSHIFT, true), (VK_LSHIFT, false), (VK_LCONTROL, false)], EN),
            vec![EN]
        );
        assert!(run_seq(ToggleHotkey::CtrlShift, &[(VK_LMENU, true), (VK_LSHIFT, true), (VK_LSHIFT, false), (VK_LMENU, false)], EN).is_empty());
        assert!(run_seq(ToggleHotkey::None, &[(VK_LMENU, true), (VK_LSHIFT, true), (VK_LSHIFT, false), (VK_LMENU, false)], EN).is_empty());
    }

    #[test]
    fn closing_flyout_or_single_layout_resets_armed_chord() {
        let mut chord = LangChord::default();
        let mut mods = ChordMods::default();
        mods = mods.with_key(VK_LMENU as u32, true);
        assert_eq!(chord.step(ToggleHotkey::LeftAltShift, VK_LMENU as u32, true, mods, true, true, || EN), None);
        mods = mods.with_key(VK_LSHIFT as u32, true);
        assert_eq!(chord.step(ToggleHotkey::LeftAltShift, VK_LSHIFT as u32, true, mods, true, true, || EN), None);
        // Flyout closes before release -> must not fire.
        mods = mods.with_key(VK_LSHIFT as u32, false);
        assert_eq!(chord.step(ToggleHotkey::LeftAltShift, VK_LSHIFT as u32, false, mods, false, true, || EN), None);
    }
}
