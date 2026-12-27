//! topbar flyouts: keyboard and character input handling.

use super::*;

/// Drop the password and the prompt together, even if a refresh removed this network.
fn submit_password(
    pass: &RefCell<Option<(usize, Line, windows_sys::core::GUID)>>,
    nets: &RefCell<Vec<Net>>,
    join: impl FnOnce(&Net, &str, &windows_sys::core::GUID),
) {
    if let Some((i, line, g)) = pass.take() && let Some(net) = nets.borrow().get(i) {
        join(net, &line.text, &g);
    }
}

/// The whole character a WM_CHAR completes: an emoji comes as two messages, one half of it in each.
fn typed_char(unit: u16) -> Option<u32> {
    thread_local!(static FIRST: Cell<Option<u16>> = const { Cell::new(None) });
    let first = FIRST.take();
    match unit {
        0xD800..=0xDBFF => {
            FIRST.set(Some(unit));
            None
        }
        0xDC00..=0xDFFF => char::decode_utf16([first?, unit]).next()?.ok().map(u32::from),
        _ => Some(unit.into()),
    }
}

#[test]
fn an_emoji_is_typed_in_two_halves() {
    assert_eq!(typed_char(b'a'.into()), Some('a' as u32));
    assert_eq!((typed_char(0xD83D), typed_char(0xDE00)), (None, Some(0x1F600)));
    assert_eq!(typed_char(0xDE00), None); // a second half alone
    assert_eq!((typed_char(0xD83D), typed_char(b'b'.into())), (None, Some('b' as u32)));
}

pub(super) unsafe fn on_key(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM, k: Kind) -> LRESULT {
    match msg {
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => {
            if k == Kind::Cal && quick_time::dismiss() {
                OVER.set(None);
            } else if k == Kind::Cal && cal_reminders_on() && REM_TEXT.with_borrow(|t| !t.text.is_empty()) {
                fields::reset(); // Esc clears the field first, the next one closes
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
            } else {
                close();
                return 0;
            }
            InvalidateRect(hw, null(), 0);
            repaint_bar();
        }
        WM_KEYDOWN if k == Kind::Cal && cal_keys::press(hw, wp as u16) => {}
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
            if handle_group_rename_key(hw, wp) {
                InvalidateRect(hw, null(), 0);
            }
        }
        WM_KEYDOWN if k == Kind::Start && !crate::start_mac() && OPEN_PIN_GROUP.get().is_some() && matches!(wp as u16, VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT) => {
            if move_pin_group_sel(wp) {
                InvalidateRect(hw, null(), 0);
            }
        }
        WM_KEYDOWN if k == Kind::Start && OPEN_PIN_GROUP.get().is_none() && QUERY.with_borrow(|q| !q.is_empty())
            && matches!(wp as u16, VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_DELETE) => {
            if ime::composing() {
                return DefWindowProcW(hw, msg, wp, lp);
            }
            if ime::query_key(wp as u16, GetKeyState(VK_SHIFT as i32) < 0) {
                CHOSEN.set(false);
                query_changed(hw);
            }
            InvalidateRect(hw, null(), 0);
        }
        WM_KEYDOWN if !(k != Kind::Start || crate::start_mac() || start_letters_active() || crate::start_win7() && POWER_MENU.get())
            && matches!(wp as u16, VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT) => {
            if move_start_sel(size(Kind::Start).0, wp) {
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
        WM_KEYDOWN if k == Kind::Menu && menu_keys::menu_key(wp as u16) => _ = InvalidateRect(hw, null(), 0),
        WM_KEYDOWN if panel_keys::has(k) && panel_keys::key(k, wp as u16) => _ = InvalidateRect(hw, null(), 0),
        WM_CHAR => {
            let Some(c) = typed_char(wp as u16) else { return 0 };
            if c == 27 {
                return 0; // handled in WM_KEYDOWN(VK_ESCAPE)
            } else if k == Kind::Cal && cal_reminders_on() {
                if c == 13 {
                    quick_time::dismiss();
                    rem_commit();
                    refresh_calendar();
                }
            } else if k == Kind::Start && GROUP_RENAME.with_borrow(|r| r.is_some()) {
                handle_group_rename_char(hw, c);
            } else if k == Kind::Wifi && PASS.with_borrow(|p| p.is_some()) {
                if c == 13 {
                    PASS.with(|pass| NETS.with(|nets| submit_password(pass, nets, |net, p, g| wifi_join(net, p, g))));
                }
            } else if k == Kind::Menu && c == 13 {
                menu_keys::menu_enter();
                return 0;
            } else if panel_keys::has(k) {
                if matches!(c, 13 | 32) && lp & (1 << 30) == 0 { // once, however long it is held
                    panel_keys::click(k);
                }
            } else if k == Kind::Menu {
                let ch: String = char::from_u32(c).into_iter().flat_map(char::to_lowercase).collect();
                let hit = MKEYS.with_borrow_mut(|(typed, keys)| {
                    typed.push_str(&if ch.is_ascii() { ch } else { flip_layout(&ch) });
                    let hit = keys.iter().position(|k| *k == typed.as_str());
                    if !keys.iter().any(|k| k.starts_with(typed.as_str())) {
                        typed.clear();
                    }
                    hit
                });
                if let Some(i) = hit {
                    pick_menu(i);
                    return 0;
                }
            } else if k == Kind::Start {
                if c == 13 {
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
                        if activate_start_sel(size(Kind::Start).0) {
                            return 0;
                        }
                    } else {
                        run_act(enter_target(hw), zeroed(), 0);
                        return 0;
                    }
                } else if c == 22 {
                    // Ctrl+V: the search field is owner-drawn, so no EDIT control ever receives WM_PASTE
                    let mut clip = None;
                    for _ in 0..3 {
                        clip = unsafe { crate::hist::get_text_capped(hw, 256) };
                        if clip.is_some() { break }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    if let Some(clip) = clip {
                        if ime::query_paste(&clip) {
                            CHOSEN.set(false);
                            query_changed(hw);
                        }
                    }
                } else {
                    if ime::query_char(c) {
                        CHOSEN.set(false);
                        query_changed(hw);
                    }
                }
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

    fn password(text: &str) -> Line {
        let mut line = Line::password();
        line.insert(text, 256);
        line
    }

    #[test]
    fn enter_with_oob_network_index_skips_join_without_panic() {
        let pass = RefCell::new(Some((3, password("secret"), GUID::from_u128(1))));
        let nets = RefCell::new(vec![sample_net("home", 1)]);
        let mut joined = false;
        submit_password(
            &pass,
            &nets,
            |_, _, _| joined = true,
        );
        assert!(!joined);
        assert!(pass.borrow().is_none());
    }

    #[test]
    fn enter_with_valid_network_joins_and_clears_prompt() {
        let g = 0x1234_5678_9abc_def0_1111_2222_3333_4444u128;
        let pass = RefCell::new(Some((0, password("hunter2"), GUID::from_u128(g))));
        let nets = RefCell::new(vec![sample_net("office", g)]);
        let mut joined = None;
        submit_password(
            &pass,
            &nets,
            |net, p, guid| joined = Some((net.ssid.clone(), p.to_string(), guid.data1)),
        );
        assert_eq!(joined, Some((String::from("office"), String::from("hunter2"), 0x1234_5678)));
        assert!(pass.borrow().is_none());
    }
}
