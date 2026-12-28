//! rust-settings: the text prompt and the Wi-Fi dialogs.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

pub(super) unsafe fn close_prompt(hwnd: HWND) {
    unsafe {
        let ed = APP.with_borrow_mut(|a| {
            a.prompt = None;
            std::mem::take(&mut a.edit)
        });
        if ed != 0 {
            SetWindowTextW(ed as HWND, wide("").as_ptr());
            DestroyWindow(ed as HWND);
            SetFocus(hwnd);
        }
    }
}

/// Shows the prompt with an empty text field (hidden characters for a password).
pub(super) unsafe fn open_prompt(hwnd: HWND, pr: Prompt) {
    unsafe {
        close_prompt(hwnd);
        let key = matches!(pr, Prompt::Key(..) | Prompt::EapPass(..) | Prompt::HotPass);
        let limit = match pr {
            Prompt::Ssid => 32,
            Prompt::Proxy(_) | Prompt::CtxCustom => 300,
            Prompt::EapUser(_) => 64,
            Prompt::HotName => 32,
            Prompt::HotPass => 63,
            Prompt::ThemeName(_) => 64,
            Prompt::ThemeImport => winrust_common::style::MAX_SHARE_CODE_BYTES,
            _ => 128,
        };
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let (dpi, font) = APP.with_borrow(|a| (a.dpi, a.fonts[0]));
        let e = prompt_field(rc.right, rc.bottom, dpi);
        let style = WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32 | if key { ES_PASSWORD as u32 } else { 0 };
        let ed = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), style, e.left, e.top, e.right - e.left, e.bottom - e.top, hwnd, null_mut(), GetModuleHandleW(null()), null());
        if ed.is_null() {
            return;
        }
        SendMessageW(ed, WM_SETFONT, font as usize, 0);
        SendMessageW(ed, EM_LIMITTEXT, limit, 0);
        if let Prompt::Dns(prefill) | Prompt::Ipv4(prefill) | Prompt::ThemeName(prefill) = &pr
            && !prefill.is_empty() {
                SetWindowTextW(ed, wide(prefill).as_ptr());
                SendMessageW(ed, EM_SETSEL, 0, -1);
            }
        EDIT_PROC.store(SetWindowLongPtrW(ed, GWLP_WNDPROC, edit_proc as *const () as isize), std::sync::atomic::Ordering::Relaxed);
        SetFocus(ed);
        APP.with_borrow_mut(|a| (a.prompt, a.edit, a.msg) = (Some(pr), ed as isize, None));
        InvalidateRect(hwnd, null(), 0);
    }
}

/// The field's text; the buffer it passed through is wiped (it may be a password).
pub(super) unsafe fn edit_text(ed: isize) -> String {
    unsafe {
        let mut buf = vec![0u16; winrust_common::style::MAX_SHARE_CODE_BYTES + 64];
        let n = GetWindowTextW(ed as HWND, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        let s = String::from_utf16_lossy(&buf[..n]);
        buf.fill(0);
        s
    }
}

/// A connection was started: the bottom bar says so until its result comes (or 30 s pass).
pub(super) unsafe fn start_wait(hwnd: HWND, ssid: String, profile: String, new: bool) {
    unsafe {
        APP.with_borrow_mut(|a| {
            a.msg = Some(trf!("rust_settings.connecting_to", ssid));
            a.connecting = Some((ssid, profile, new));
        });
        SetTimer(hwnd, 3, 30_000, None);
    }
}

/// A new network: saves its profile and connects, or shows why not.
pub(super) unsafe fn add_network(hwnd: HWND, n: &wifi::Net, sec: wifi::Sec, key: &str, hidden: bool) -> bool {
    unsafe {
        // a typed name can be one Windows already knows: saving would overwrite it, and a failure would delete it
        if let Some(guid) = hidden.then(|| wifi::saved(&n.ssid, Some(&n.iface))).flatten() {
            let text = trf!("rust_settings.is_already_saved_yes_replace_it_with_the", n.ssid);
            match MessageBoxW(hwnd, wide(&text).as_ptr(), wide("Wi-Fi").as_ptr(), MB_YESNOCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2) {
                IDYES => {}
                answer => {
                    close_prompt(hwnd);
                    if answer == IDNO && wifi::connect(&n.ssid, &guid) {
                        start_wait(hwnd, n.ssid.clone(), n.ssid.clone(), false);
                    }
                    return true;
                }
            }
        }
        match wifi::add_and_connect(&n.ssid, &n.raw, sec, key, hidden, Some(&n.iface)) {
            Ok(p) => {
                close_prompt(hwnd);
                start_wait(hwnd, n.ssid.clone(), p, true);
                true
            }
            Err(e) => {
                APP.with_borrow_mut(|a| a.msg = Some(e));
                false
            }
        }
    }
}

/// Enter in the prompt: the hidden network's name leads to its password; a password saves the network and connects.
pub(super) unsafe fn submit_prompt(hwnd: HWND) {
    unsafe {
        let ed = APP.with_borrow(|a| a.edit);
        let mut s = edit_text(ed);
        match APP.with_borrow_mut(|a| a.prompt.take()) {
            Some(Prompt::Ssid) if s.trim().is_empty() || s.len() > 32 => {
                APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::Ssid), Some(tr!("rust_settings.network_name_1_to_32_bytes").into())));
            }
            Some(Prompt::Ssid) => {
                let n = wifi::Net { raw: s.as_bytes().to_vec(), ssid: s.clone(), quality: 0, connected: false, profile: None, sec: Some(wifi::Sec::Wpa2 { tkip: false }), eap: None, iface: std::mem::zeroed() };
                open_prompt(hwnd, Prompt::Key(n, true));
            }
            Some(Prompt::Proxy(pac)) => {
                let v = s.trim().to_string();
                if if pac { ext::valid_pac(&v) } else { ext::valid_proxy(&v) } {
                    ext::set_proxy(pac, &v);
                    close_prompt(hwnd);
                    refresh_page(hwnd);
                } else {
                    APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::Proxy(pac)), Some(tr!("rust_settings.not_a_valid_address").into())));
                }
            }
            Some(Prompt::HotName) if !hotspot::valid_ssid(&s) => {
                APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::HotName), Some(tr!("rust_settings.network_name_1_to_32_bytes").into())));
            }
            Some(Prompt::HotPass) if !hotspot::valid_pass(&s) => {
                APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::HotPass), Some(tr!("rust_settings.password_8_to_63_ascii_characters").into())));
                SendMessageW(ed as HWND, EM_SETSEL, 0, -1);
            }
            Some(Prompt::HotName) => {
                close_prompt(hwnd);
                hotspot::configure(Some(s.trim().to_string()), None, ping);
            }
            Some(Prompt::HotPass) => {
                close_prompt(hwnd);
                hotspot::configure(None, Some(s.clone()), ping);
            }
            Some(Prompt::EapUser(n)) if s.trim().is_empty() => APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::EapUser(n)), Some(tr!("rust_settings.enter_the_user_name").into()))),
            Some(Prompt::EapUser(n)) => open_prompt(hwnd, Prompt::EapPass(n, s.trim().to_string())),
            Some(Prompt::EapPass(n, user)) => match wifi::add_eap_and_connect(&n.ssid, &n.raw, n.eap.unwrap_or("WPA2"), &user, &s, false, Some(&n.iface)) {
                Ok(profile) => {
                    close_prompt(hwnd);
                    start_wait(hwnd, n.ssid.clone(), profile, true);
                }
                Err(e) => {
                    APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::EapPass(n, user)), Some(e)));
                    SendMessageW(ed as HWND, EM_SETSEL, 0, -1);
                }
            },
            Some(Prompt::Key(n, hidden)) => {
                let sec = if hidden && s.is_empty() { wifi::Sec::Open } else { n.sec.unwrap_or(wifi::Sec::Wpa2 { tkip: false }) };
                if !add_network(hwnd, &n, sec, &s, hidden) {
                    APP.with_borrow_mut(|a| a.prompt = Some(Prompt::Key(n, hidden)));
                    SendMessageW(ed as HWND, EM_SETSEL, 0, -1);
                }
            }
            Some(Prompt::NightSchedule) => match ext::submit_schedule(&s) { Ok(()) => { close_prompt(hwnd); refresh_page(hwnd); } Err(m) => APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::NightSchedule), Some(m))) },
            Some(Prompt::CtxCustom) => match menu::custom_ui::submit_custom(&s) { Ok(m) => { close_prompt(hwnd); APP.with_borrow_mut(|a| a.msg = Some(m)); refresh_page(hwnd); } Err(m) => APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::CtxCustom), Some(m))) },
            Some(Prompt::Dns(prefill)) => match net::dns::submit_custom(&s) {
                Ok(msg) => {
                    close_prompt(hwnd);
                    APP.with_borrow_mut(|a| a.msg = msg);
                }
                Err(m) => {
                    APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::Dns(prefill)), Some(m)));
                    SendMessageW(ed as HWND, EM_SETSEL, 0, -1);
                }
            },
            Some(Prompt::Ipv4(prefill)) => match net::ip::submit_manual(&s) {
                Ok(msg) => {
                    close_prompt(hwnd);
                    APP.with_borrow_mut(|a| a.msg = msg);
                }
                Err(m) => {
                    APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::Ipv4(prefill)), Some(m)));
                    SendMessageW(ed as HWND, EM_SETSEL, 0, -1);
                }
            },
            Some(Prompt::ThemeName(prefill)) => match theme_builder::actions::submit_save(&s) {
                Ok(msg) => { close_prompt(hwnd); APP.with_borrow_mut(|a| a.msg = Some(msg)); refresh_page(hwnd); }
                Err(m) => { APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::ThemeName(prefill)), Some(m))); SendMessageW(ed as HWND, EM_SETSEL, 0, -1); }
            },
            Some(Prompt::ThemeImport) => match theme_builder::actions::submit_import(&s) {
                Ok(msg) => { close_prompt(hwnd); APP.with_borrow_mut(|a| a.msg = Some(msg)); refresh_page(hwnd); }
                Err(m) => { APP.with_borrow_mut(|a| (a.prompt, a.msg) = (Some(Prompt::ThemeImport), Some(m))); SendMessageW(ed as HWND, EM_SETSEL, 0, -1); }
            },
            None => {}
        }
        s.as_bytes_mut().fill(0);
        InvalidateRect(hwnd, null(), 0);
    }
}

/// A click on a Wi-Fi network.
pub(super) unsafe fn wifi_click(hwnd: HWND, n: wifi::Net) {
    unsafe {
        close_prompt(hwnd);
        match (&n.profile, n.sec) {
            _ if n.connected => APP.with_borrow_mut(|a| a.msg = Some(tr!("rust_settings.disconnect_or_forget_right_click").into())),
            (Some(p), _) => {
                winrust_common::portal::clear();
                if wifi::connect(p, &n.iface) {
                    start_wait(hwnd, n.ssid.clone(), p.clone(), false);
                } else {
                    note(trf!("rust_settings.could_not_connect_to", n.ssid));
                }
            }
            (None, Some(s)) if !s.needs_key() => drop(add_network(hwnd, &n, s, "", false)),
            (None, Some(_)) => open_prompt(hwnd, Prompt::Key(n, false)),
            (None, None) if n.eap.is_some() => open_prompt(hwnd, Prompt::EapUser(n)),
            (None, None) => APP.with_borrow_mut(|a| a.msg = Some(tr!("rust_settings.this_network_signs_in_with_a_certificate").into())),
        }
        SetTimer(hwnd, 2, 1500, None); // look again soon: the list changes as the connection goes
    }
}

/// Right click on a saved network: disconnect / connect, forget.
pub(super) unsafe fn wifi_menu(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let device = APP.with_borrow(|a| {
            (!a.home).then(|| row_at_scrolled(a, rc.right, x, y)).flatten().and_then(|i| match a.pages.get(a.page)?.rows.get(i)? {
                Row::Item(name, _, Cmd::BtDevice(id)) => Some((name.clone(), id.clone())),
                _ => None,
            })
        });
        if let Some((name, id)) = device {
            let connected = bt::connected(&id);
            let act_label = if connected {
                wide(tr!("rust_settings.disconnect"))
            } else {
                wide(tr!("rust_settings.connect"))
            };
            let remove = wide(tr!("rust_settings.remove_device"));
            let m = CreatePopupMenu();
            AppendMenuW(m, MF_STRING, 1, act_label.as_ptr());
            AppendMenuW(m, MF_STRING, 2, remove.as_ptr());
            let mut pt = POINT { x, y };
            ClientToScreen(hwnd, &mut pt);
            winrust_common::style::menus();
            let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
            DestroyMenu(m);
            match cmd {
                1 => bt::connect(id, name, !connected, ping),
                2 => bt::unpair(id, ping),
                _ => {}
            }
            return;
        }
        let hit = APP.with_borrow(|a| {
            (!a.home).then(|| row_at_scrolled(a, rc.right, x, y)).flatten().and_then(|i| match a.pages.get(a.page)?.rows.get(i)? {
                Row::Wifi(n, _) if n.profile.is_some() => Some(n.clone()),
                _ => None,
            })
        });
        let Some(n) = hit else { return };
        let Some(profile) = n.profile.clone() else { return };
        let (on, off, forget) = (wide(tr!("rust_settings.connect")), wide(tr!("rust_settings.disconnect")), wide(tr!("rust_settings.forget_network")));
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING, 1, if n.connected { off.as_ptr() } else { on.as_ptr() });
        AppendMenuW(m, MF_STRING, 2, forget.as_ptr());
        let mut pt = POINT { x, y };
        ClientToScreen(hwnd, &mut pt);
        winrust_common::style::menus();
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
        DestroyMenu(m);
        match cmd {
            1 if n.connected => { winrust_common::portal::clear(); let _ = wifi::disconnect(&n.iface); }
            1 => wifi_click(hwnd, n),
            2 => { winrust_common::portal::clear(); let _ = wifi::forget(&profile); }
            _ => return,
        }
        SetTimer(hwnd, 2, 1500, None);
        InvalidateRect(hwnd, null(), 0);
    }
}
