//! topbar flyouts: keyboard and character input handling.

use super::*;

/// Handles a character typed into the Wi-Fi password prompt.
fn wifi_pass_char<FJoin>(
    pass: &RefCell<Option<(usize, String, windows_sys::core::GUID)>>,
    nets: &RefCell<Vec<Net>>,
    unit: u16,
    join: FJoin,
) -> bool
where
    FJoin: FnOnce(&Net, &str, &windows_sys::core::GUID),
{
    if unit == 13 {
        if let Some((i, p, g)) = pass.take() {
            ime::reset_pass_field();
            let nets = nets.borrow();
            if let Some(net) = nets.get(i) {
                join(net, &p, &g);
            }
        }
        true
    } else {
        ime::pass_char_with(pass, unit)
    }
}

/// Repaints Start right away when no further keystrokes are queued, keeping typing out from behind bar timers/WinEvents.
pub(super) unsafe fn flush_start_paint(hw: HWND) {
    let mut next: MSG = zeroed();
    if PeekMessageW(&mut next, hw, WM_CHAR, WM_CHAR, PM_NOREMOVE) == 0
        && PeekMessageW(&mut next, hw, WM_KEYDOWN, WM_KEYDOWN, PM_NOREMOVE) == 0
        && PeekMessageW(&mut next, hw, WM_IME_COMPOSITION, WM_IME_COMPOSITION, PM_NOREMOVE) == 0
    {
        UpdateWindow(hw);
    }
}

/// Invalidates Start, updates the wide taskbar search pill when shown, and flushes paint once no keys are queued.
pub(super) unsafe fn repaint_start(hw: HWND, sync_bar: bool) {
    InvalidateRect(hw, null(), 0);
    if sync_bar && crate::search_slots() > 1 {
        repaint_bar();
    }
    flush_start_paint(hw);
}

pub(super) unsafe fn on_key(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM, k: Kind) -> LRESULT {
    match msg {
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => {
            if k == Kind::Cal && quick_time::dismiss() {
                OVER.set(None);
            } else if k == Kind::Cal && cal_reminders_on() && REM_TEXT.with_borrow(|t| !t.is_empty()) {
                REM_TEXT.set(String::new()); // Esc clears the field first, the next one closes
                ime::reset_rem_field();
                REM_PAST.set(false);
            } else if k == Kind::Start && OPEN_PIN_GROUP.get().is_some() {
                close_pin_group(hw, false); // Esc closes the group pop-up (and cancels any rename)
            } else if k == Kind::Start && POWER_MENU.get() {
                POWER_MENU.set(false); // Esc closes the power menu first
            } else if k == Kind::Start && asks_power() {
                CONFIRM.set(-1); // ...then cancels the power question
                OVER.set(None);
            } else if k == Kind::Start && start_letters_active() {
                close_start_letters(); // Esc closes the letter grid without closing Start
            } else if CTX.with_borrow(|c| c.is_some()) {
                CTX.set(None);
            } else if PASS.with_borrow(|p| p.is_some()) {
                PASS.set(None);
                ime::reset_pass_field();
            } else if k == Kind::Start && QUERY.with_borrow(|q| !q.is_empty()) {
                QUERY.set(String::new()); // Esc clears the search first, the next one closes
                ime::reset_query_caret();
                QUERY_GEN.set(QUERY_GEN.get().wrapping_add(1));
                SCROLL.set(0);
                SCROLL_Y.set(0);
                reset_rail_scroll();
                reset_start_wheel();
                SEL.set(0);
                CHOSEN.set(false);
            } else if (k == Kind::Mixer && mixer::on_escape()) || (k == Kind::Brightness && displays::on_escape()) {
                return 0;
            } else if k == Kind::Menu && submenu::is_open() {
                submenu::hide();
                return 0;
            } else if k == Kind::Menu && MBACK.with_borrow(|a| a.is_some()) {
                run_menu_back();
                return 0;
            } else {
                close();
                return 0;
            }
            if k == Kind::Start {
                repaint_start(hw, true);
            } else {
                InvalidateRect(hw, null(), 0);
                repaint_bar();
            }
        }
        WM_KEYDOWN if k == Kind::Cal => {
            let (vk, ctrl, shift) = (wp as u16, ime::ctrl_down(), ime::shift_down());
            let edit_key = cal_reminders_on()
                && ((ctrl && ime::is_ctrl_edit_key(vk))
                    || (ime::is_edit_nav_key(vk)
                        && (matches!(vk, VK_BACK | VK_DELETE) || REM_TEXT.with_borrow(|t| !t.is_empty()))));
            if edit_key {
                if ime::composing() {
                    return DefWindowProcW(hw, msg, wp, lp);
                }
                let action = ime::rem_key(hw, vk, ctrl, shift);
                if action != ime::KeyAction::Unhandled {
                    reset_caret_timer(hw);
                    if action == ime::KeyAction::Changed {
                        quick_time::dismiss();
                        REM_PAST.set(false);
                    }
                    InvalidateRect(hw, null(), 0);
                    repaint_bar();
                    return 0;
                }
            }
            if !cal_keys::press(hw, vk) {
                return DefWindowProcW(hw, msg, wp, lp);
            }
        }
        WM_KEYDOWN if k == Kind::Wifi && PASS.with_borrow(|p| p.is_some()) => {
            let (vk, ctrl, shift) = (wp as u16, ime::ctrl_down(), ime::shift_down());
            if ime::is_edit_nav_key(vk) || (ctrl && ime::is_ctrl_edit_key(vk)) {
                if ime::composing() {
                    return DefWindowProcW(hw, msg, wp, lp);
                }
                let action = PASS.with(|pass| {
                    ime::pass_key_with(
                        pass,
                        vk,
                        ctrl,
                        shift,
                        || crate::hist::get_text_capped(hw, ime::PASS_LIMIT),
                        |s| crate::hist::set_text(hw, s),
                    )
                });
                if action != ime::KeyAction::Unhandled {
                    InvalidateRect(hw, null(), 0);
                    repaint_bar();
                }
            } else {
                return DefWindowProcW(hw, msg, wp, lp);
            }
        }
        WM_KEYDOWN if k == Kind::Volume => {
            if let Some(delta) = draw::volume_key_delta(wp as u16) {
                add_volume(delta);
                InvalidateRect(hw, null(), 0);
                repaint_bar();
            } else if wp as u16 == VK_SPACE {
                toggle_mute();
                InvalidateRect(hw, null(), 0);
                repaint_bar();
            }
        }
        WM_KEYDOWN if k == Kind::Start && GROUP_RENAME.with_borrow(|r| r.is_some()) => {
            if ime::composing() {
                return DefWindowProcW(hw, msg, wp, lp);
            }
            if handle_group_rename_key(hw, wp) {
                InvalidateRect(hw, null(), 0);
            }
        }
        WM_KEYDOWN if k == Kind::Start && !crate::start_mac() && OPEN_PIN_GROUP.get().is_some() && matches!(wp as u16, VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT) => {
            if move_pin_group_sel(wp) {
                InvalidateRect(hw, null(), 0);
            }
        }
        WM_KEYDOWN if k == Kind::Start && OPEN_PIN_GROUP.get().is_none()
            && ((ime::ctrl_down() && ime::is_ctrl_edit_key(wp as u16))
                || (ime::is_edit_nav_key(wp as u16)
                    && (matches!(wp as u16, VK_BACK | VK_DELETE) || QUERY.with_borrow(|q| !q.is_empty())))) => {
            if ime::composing() {
                return DefWindowProcW(hw, msg, wp, lp);
            }
            let action = ime::query_key(hw, wp as u16, ime::ctrl_down(), ime::shift_down());
            let changed = action == ime::KeyAction::Changed;
            if changed {
                CHOSEN.set(false);
                query_changed(hw);
            }
            repaint_start(hw, changed);
        }
        WM_KEYDOWN if !(k != Kind::Start || crate::start_mac() || start_letters_active() || crate::start_win7() && POWER_MENU.get())
            && matches!(wp as u16, VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT) => {
            if move_start_sel(phone::content_w(size(Kind::Start).0), wp) {
                InvalidateRect(hw, null(), 0);
            }
        }
        WM_KEYDOWN if k == Kind::Start && crate::start_mac() && (wp == VK_DOWN as usize || wp == VK_UP as usize || grid() && (wp == VK_LEFT as usize || wp == VK_RIGHT as usize)) => {
            // arrows move the row (the tile) Enter opens; the list scrolls to keep it in view
            let n = filtered().len();
            if n > 0 {
                let st = if wp == VK_DOWN as usize || wp == VK_UP as usize { start_step() } else { 1 };
                let down = wp == VK_DOWN as usize || wp == VK_RIGHT as usize;
                let chosen = CHOSEN.get().then_some(SEL.get());
                let s = if grid() && (wp == VK_LEFT as usize || wp == VK_RIGHT as usize) {
                    arrow_row(Some(SEL.get()), down, st, n)
                } else {
                    arrow_row(chosen, down, st, n)
                };
                CHOSEN.set(true);
                SEL.set(s);
                let row = s - s % start_step(); // the grid scrolls by whole rows
                SCROLL.set(SCROLL.get().min(row).max((row + start_step()).saturating_sub(start_rows())));
                InvalidateRect(hw, null(), 0);
            }
        }
        WM_KEYDOWN if k == Kind::Menu && submenu::is_open() && submenu::on_key(wp as u16) => return 0,
        WM_KEYDOWN if k == Kind::Menu && wp as u16 == VK_RIGHT && menu_keys::lit().is_some_and(submenu::is_trigger) => {
            submenu::open(hw, true);
            return 0;
        }
        WM_KEYDOWN if k == Kind::Menu && menu_keys::menu_key(wp as u16) => _ = InvalidateRect(hw, null(), 0),
        WM_KEYDOWN if panel_keys::has(k) && panel_keys::key(k, wp as u16) => _ = InvalidateRect(hw, null(), 0),
        WM_CHAR => {
            let unit = wp as u16;
            if unit == 27 {
                if k == Kind::Start {
                    flush_start_paint(hw);
                }
                return 0; // handled in WM_KEYDOWN(VK_ESCAPE); flush now that WM_CHAR(27) is dequeued
            } else if k == Kind::Cal && cal_reminders_on() {
                if unit == 13 {
                    reset_caret_timer(hw);
                    quick_time::dismiss();
                    REM_PAST.set(false);
                    rem_commit();
                    ime::reset_rem_field();
                    refresh_calendar();
                } else if ime::rem_char(unit) {
                    reset_caret_timer(hw);
                    quick_time::dismiss();
                    REM_PAST.set(false);
                } else {
                    return 0;
                }
            } else if k == Kind::Start && GROUP_RENAME.with_borrow(|r| r.is_some()) {
                handle_group_rename_char(hw, unit);
            } else if k == Kind::Wifi && PASS.with_borrow(|p| p.is_some()) {
                let changed = PASS.with(|pass| {
                    NETS.with(|nets| wifi_pass_char(pass, nets, unit, |net, p, g| wifi_join(net, p, g)))
                });
                if !changed {
                    return 0;
                }
            } else if k == Kind::Menu && unit == 13 {
                if !submenu::on_enter() {
                    if menu_keys::lit().is_some_and(submenu::is_trigger) {
                        submenu::open(hw, true);
                    } else {
                        menu_keys::menu_enter();
                    }
                }
                return 0;
            } else if panel_keys::has(k) {
                if matches!(unit, 13 | 32) && lp & (1 << 30) == 0 { // once, however long it is held
                    panel_keys::click(k);
                }
            } else if k == Kind::Menu {
                let ch: String = char::from_u32(unit as u32).into_iter().flat_map(char::to_lowercase).collect();
                let key_ch = if ch.is_ascii() { ch } else { flip_layout(&ch) };
                if submenu::is_open() {
                    let _ = submenu::on_char(&key_ch);
                    return 0;
                }
                let hit = MKEYS.with_borrow_mut(|(typed, keys)| {
                    typed.push_str(&key_ch);
                    let hit = keys.iter().position(|k| *k == typed.as_str());
                    if hit.is_some() || !keys.iter().any(|k| k.starts_with(typed.as_str())) {
                        typed.clear();
                    }
                    hit
                });
                if let Some(i) = hit {
                    if submenu::is_trigger(i as u8) {
                        OVER.set(Some(Act::Menu(i as u8)));
                        InvalidateRect(hw, null(), 0);
                        submenu::open(hw, true);
                    } else {
                        pick_menu(i);
                    }
                    return 0;
                }
            } else if k == Kind::Start {
                let mut changed = false;
                if unit == 13 {
                    if crate::start_win7() && POWER_MENU.get() {
                        POWER_MENU.set(false); // Enter closes the power menu, it does not launch a row behind it
                    } else if asks_power() {
                        CONFIRM.set(-1); // the same for the power question: nothing behind it starts, and nothing is switched off by accident
                        OVER.set(None);
                    } else if start_letters_active() {
                        close_start_letters(); // Enter closes the letter grid without launching an app behind it
                    } else if !crate::start_mac() && OPEN_PIN_GROUP.get().is_some() {
                        if activate_pin_group_sel() {
                            return 0;
                        }
                    } else if !crate::start_mac() {
                        if activate_start_sel(phone::content_w(size(Kind::Start).0)) {
                            return 0;
                        }
                    } else {
                        run_act(enter_target(hw), zeroed(), 0);
                        return 0;
                    }
                } else if ime::query_char(unit) {
                    CHOSEN.set(false);
                    query_changed(hw);
                    changed = true;
                }
                repaint_start(hw, changed);
                return 0;
            }
            InvalidateRect(hw, null(), 0);
            repaint_bar();
        }
        _ => return DefWindowProcW(hw, msg, wp, lp),
    }
    0
}

#[cfg(test)]
mod wifi_pass_tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        VK_A, VK_BACK, VK_C, VK_DELETE, VK_END, VK_HOME, VK_LEFT, VK_RIGHT, VK_V, VK_X, VK_Z,
    };
    use windows_sys::core::GUID;

    fn sample_net(ssid: &str, g: u128) -> Net {
        Net {
            ssid: ssid.into(),
            raw: ssid.as_bytes().to_vec(),
            q: 80,
            secure: true,
            profile: None,
            connected: false,
            auth: 7,
            g: GUID::from_u128(g),
            adapter: String::new(),
            ways: Vec::new(),
            conn: None,
        }
    }

    #[test]
    fn reentrant_clear_during_clipboard_fetch_is_safe() {
        let pass = RefCell::new(Some((0, String::from("abc"), GUID::from_u128(1))));
        ime::reset_pass_field();
        let action = ime::pass_key_with(
            &pass,
            VK_V,
            true,
            false,
            || {
                // Simulate re-entrant close()/open_panel() clearing PASS while GetClipboardData pumps messages.
                pass.replace(None);
                Some(String::from("pasted"))
            },
            |_| true,
        );
        assert_eq!(action, ime::KeyAction::Unhandled);
        assert!(pass.borrow().is_none());
    }

    #[test]
    fn enter_with_oob_network_index_skips_join_without_panic() {
        let pass = RefCell::new(Some((3, String::from("secret"), GUID::from_u128(1))));
        let nets = RefCell::new(vec![sample_net("home", 1)]);
        let mut joined = false;
        assert!(wifi_pass_char(&pass, &nets, 13, |_, _, _| joined = true));
        assert!(!joined);
        assert!(pass.borrow().is_none());
    }

    #[test]
    fn enter_with_valid_network_joins_and_clears_prompt() {
        let g = 0x1234_5678_9abc_def0_1111_2222_3333_4444u128;
        let pass = RefCell::new(Some((0, String::from("hunter2"), GUID::from_u128(g))));
        let nets = RefCell::new(vec![sample_net("office", g)]);
        let mut joined = None;
        assert!(wifi_pass_char(&pass, &nets, 13, |net, p, guid| {
            joined = Some((net.ssid.clone(), p.to_string(), guid.data1))
        }));
        assert_eq!(joined, Some((String::from("office"), String::from("hunter2"), 0x1234_5678)));
        assert!(pass.borrow().is_none());
    }

    #[test]
    fn wifi_password_supports_caret_selection_clipboard_undo_and_surrogates() {
        let pass = RefCell::new(Some((0, String::new(), GUID::from_u128(1))));
        let nets = RefCell::new(vec![sample_net("home", 1)]);
        ime::reset_pass_field();
        for ch in ['a', 'b', 'c'] {
            assert!(wifi_pass_char(&pass, &nets, ch as u16, |_, _, _| panic!("join must not run")));
        }
        // Surrogate pair (😀 = U+1F600)
        assert!(!wifi_pass_char(&pass, &nets, 0xD83D, |_, _, _| panic!("join must not run")));
        assert!(wifi_pass_char(&pass, &nets, 0xDE00, |_, _, _| panic!("join must not run")));
        assert_eq!(pass.borrow().as_ref().unwrap().1, "abc\u{1F600}");

        // Move left over emoji, select 'c', cut to clipboard, undo
        assert_eq!(ime::pass_key_with(&pass, VK_LEFT, false, false, || None, |_| true), ime::KeyAction::Moved);
        assert_eq!(ime::pass_key_with(&pass, VK_LEFT, false, true, || None, |_| true), ime::KeyAction::Moved);
        let mut clip = String::new();
        assert_eq!(
            ime::pass_key_with(&pass, VK_X, true, false, || None, |s| { clip = s.to_string(); true }),
            ime::KeyAction::Changed
        );
        assert_eq!(clip, "c");
        assert_eq!(pass.borrow().as_ref().unwrap().1, "ab\u{1F600}");
        assert_eq!(ime::pass_key_with(&pass, VK_Z, true, false, || None, |_| true), ime::KeyAction::Changed);
        assert_eq!(pass.borrow().as_ref().unwrap().1, "abc\u{1F600}");

        // Home + Delete removes 'a', Ctrl+A + Ctrl+C copies all
        assert_eq!(ime::pass_key_with(&pass, VK_HOME, false, false, || None, |_| true), ime::KeyAction::Moved);
        assert_eq!(ime::pass_key_with(&pass, VK_DELETE, false, false, || None, |_| true), ime::KeyAction::Changed);
        assert_eq!(pass.borrow().as_ref().unwrap().1, "bc\u{1F600}");
        assert_eq!(ime::pass_key_with(&pass, VK_A, true, false, || None, |_| true), ime::KeyAction::Moved);
        assert_eq!(
            ime::pass_key_with(&pass, VK_C, true, false, || None, |s| { clip = s.to_string(); true }),
            ime::KeyAction::Moved
        );
        assert_eq!(clip, "bc\u{1F600}");
        assert_eq!(ime::pass_key_with(&pass, VK_END, false, false, || None, |_| true), ime::KeyAction::Moved);

        // Paste respects 256-char cap and strips controls
        assert_eq!(
            ime::pass_key_with(&pass, VK_V, true, false, || Some(format!("\t12\r\n{}", "x".repeat(300))), |_| true),
            ime::KeyAction::Changed
        );
        let text = pass.borrow().as_ref().unwrap().1.clone();
        assert_eq!(text.chars().count(), 256);
        assert!(text.starts_with("bc\u{1F600}12xxx"));
        assert!(!text.chars().any(char::is_control));

        // Backspace removes the last character even at the 256-char cap.
        assert_eq!(ime::pass_key_with(&pass, VK_BACK, false, false, || None, |_| true), ime::KeyAction::Changed);
        assert_eq!(pass.borrow().as_ref().unwrap().1.chars().count(), 255);
    }

    #[test]
    fn calendar_reminder_supports_caret_selection_word_delete_undo_and_surrogates() {
        REM_TEXT.set("15:30 call mum".into());
        ime::reset_rem_field();
        // Ctrl+Backspace deletes last word ("mum")
        let mut f = winrust_common::text_field::TextField::from_parts("15:30 call mum".into(), None);
        assert_eq!(ime::field_key(&mut f, VK_BACK, true, false, ime::REM_LIMIT, None, |_| true), ime::KeyAction::Changed);
        assert_eq!(f.text, "15:30 call ");
        // Paste replaces \r\n with space (single-line) and inserts at caret
        let pasted = ime::sanitize_single_line("dad\r\nnow");
        assert_eq!(ime::field_key(&mut f, VK_V, true, false, ime::REM_LIMIT, Some(&pasted), |_| true), ime::KeyAction::Changed);
        assert_eq!(f.text, "15:30 call dad now");
        // Move left by word, select, replace with surrogate pair emoji
        assert_eq!(ime::field_key(&mut f, VK_LEFT, true, true, ime::REM_LIMIT, None, |_| true), ime::KeyAction::Moved);
        assert!(!f.push_utf16(0xD83D, ime::REM_LIMIT));
        assert!(f.push_utf16(0xDE00, ime::REM_LIMIT));
        assert_eq!(f.text, "15:30 call dad \u{1F600}");
        // Ctrl+Z undoes emoji replacement
        assert_eq!(ime::field_key(&mut f, VK_Z, true, false, ime::REM_LIMIT, None, |_| true), ime::KeyAction::Changed);
        assert_eq!(f.text, "15:30 call dad now");
        // Ctrl+Right / Ctrl+A / Ctrl+C
        assert_eq!(ime::field_key(&mut f, VK_RIGHT, false, false, ime::REM_LIMIT, None, |_| true), ime::KeyAction::Moved);
        assert_eq!(ime::field_key(&mut f, VK_A, true, false, ime::REM_LIMIT, None, |_| true), ime::KeyAction::Moved);
        let mut clip = String::new();
        assert_eq!(ime::field_key(&mut f, VK_C, true, false, ime::REM_LIMIT, None, |s| { clip = s.into(); true }), ime::KeyAction::Moved);
        assert_eq!(clip, "15:30 call dad now");
        // Direct rem_char surrogate pair on thread-local REM_TEXT
        REM_TEXT.set("hi ".into());
        ime::reset_rem_field();
        assert!(!ime::rem_char(0xD83D));
        assert!(ime::rem_char(0xDE00));
        assert_eq!(REM_TEXT.with_borrow(Clone::clone), "hi \u{1F600}");
        REM_TEXT.set(String::new());
        ime::reset_rem_field();
    }
}
