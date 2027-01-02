#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
mod events;
pub(crate) use events::dispatch_loop_key;

pub(crate) unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        winrust_common::launch::refresh_env(m, lp);
        if !desk() && m != WM_NULL && m == pins::changed_msg() { if wp != h as usize { ui::nav_refresh_pins(); } return 0; }
        if !desk() && m != WM_NULL && m == folders::changed_msg() { if wp != h as usize && !ui::searching() && folders::changed_is(lp, &cur_dir()) { reload_kept(h); } return 0; }
        if !desk() && m == WM_ACTIVATE {
            if (wp & 0xffff) != WA_INACTIVE as usize { ui::nav_refresh_pins(); } else { ui::dismiss_tip(); }
        }
        if desk() && m != WM_NULL && m == desk::shell_hint::taskbar_created_msg() {
            desk::on_taskbar_created(h);
            return 0;
        }
        if desk() && m != WM_NULL && m == desktop::shadow::changed_msg() {
            if wp != h as usize { desktop::shadow::sync_desktop(h, ST.with_borrow(|st| st.list), true); }
            return 0;
        }
        if desk() && m == WM_SETTINGCHANGE {
            desktop::shadow::sync_desktop(h, ST.with_borrow(|st| st.list), false);
        }
        if !desk() && date_format::changed(m) { date_format::repaint(); return 0; }
        if !desk() && title_path::changed(m) { title_path::refresh(h); return 0; }
        if !desk() && size_format::changed(m) { size_format::repaint(); return 0; }
        if m != WM_NULL && m == icons_only::msg() {
            if icons_only::reload() { icons_only::apply(h); }
            return 0;
        }
        if m != WM_NULL && m == desk_arrow::msg() {
            if wp != h as usize && desk_arrow::reload() { desk_arrow::apply(h); }
            return 0;
        }
        if desk() && m != WM_NULL && m == show_hidden_changed_msg() {
            if reload_show_hidden() { SetTimer(h, 8, 300, None); }
            return 0;
        }
        if m == WM_SETTINGCHANGE && icons_only::reload() { icons_only::apply(h); }
        if m == WM_SETTINGCHANGE {
            // Unicode Win32: lParam, when non-null, is a NUL-terminated LPCWSTR.
            let section = if wp != 0 { None }
                else if lp == 0 { Some(String::new()) }
                else { Some(wstr(lp as *const u16)) };
            if hide_ext::association_setting_change(section.as_deref()) && hide_ext::reload_for_setting_change() { hide_ext::apply(h); }
            if wp == 0 {
                actions::sync_single_click(section.as_deref());
                if section.as_deref().is_some_and(|s| s.is_empty() || s.eq_ignore_ascii_case("ShellState") || s.eq_ignore_ascii_case("Policy")) {
                    if reload_show_hidden() {
                        if desk() { SetTimer(h, 8, 300, None); } else { reload_kept(h); }
                    }
                    if !desk() && compact::reload() { apply_compact(); }
                    if !desk() && ui::checks::reload() { ui::checks::apply(); }
                }
            }
        }
        // Explorer can run without topbar. Desktop labels have a separate Windows font.
        let style_changed = m == winrust_common::style::msg()
            || (m == WM_SETTINGCHANGE && (wp == SPI_SETNONCLIENTMETRICS as usize || (desk() && wp == SPI_SETICONTITLELOGFONT as usize)));
        const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
        let windows_changed = (m == WM_THEMECHANGED || m == WM_DWMCOLORIZATIONCOLORCHANGED || (m == WM_SETTINGCHANGE && wp == 0))
            && winrust_common::style::refresh_windows_look();
        let text_changed = !desk() && m == WM_SETTINGCHANGE && text_size::reload();
        if style_changed || windows_changed || text_changed {
            // the topbar switched the WinRust style or UI font: take it now (the desktop's list keeps its see-through colours)
            if style_changed { ownstyle::load(); winrust_common::style::reload(); }
            menu::invalidate();
            if desk() {
                ui::dark_mode();
                desk_alpha::clear_label_cache(); fences::refresh_look(h);
                let list = ST.with_borrow(|st| st.list);
                if !list.is_null()
                    && style_changed {
                        set_desktop_spacing(list);
                        place_desk_list(list);
                    }
                if windows_changed { follow_wallpaper(h); }
                redraw_desktop(h);
            } else {
                rowicons::refresh_types();
                thumbicons::clear_cache(); listing::pictures::clear_caches();
                ui::restyle(h);
                winrust_common::icons::apply_explorer(h);
            }
            return 0;
        }
        if m == winrust_common::shortcuts::msg() {
            winrust_common::shortcuts::reload();
            return 0;
        }
        match m {
            WM_CREATE => on_create(h),
            WM_DPICHANGED => {
                let old = ui::sc(96) as u32;
                let raw_dpi = (wp & 0xFFFF) as u32;
                let dpi = ui::window_dpi(desk(), raw_dpi, ui::dpi_default());
                if raw_dpi == 0 || dpi == 0 || dpi == old { return 0; }
                let list = ST.with_borrow(|st| st.list);
                ui::set_dpi(dpi);
                if desk() {
                    // The desktop spans the virtual screen, independently of the suggested window rectangle.
                    apply_icon_size(list);
                    place_desk_list(list);
                    redraw_desktop(h);
                } else {
                    rescale_thumbs();
                    ui::restyle(h); // re-measures the columns at the new DPI
                    if !restoring_place() && lp != 0 {
                        let r = &*(lp as *const RECT);
                        SetWindowPos(h, ptr::null_mut(), r.left, r.top, r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top), SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                    let mut client = RECT::default();
                    GetClientRect(h, &mut client);
                    ui::layout_children(client.right, client.bottom);
                }
                0
            }
            // the bar came, went or changed size (it sets the work area), or the screen changed: the icon list follows
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE if desk() => {
                desk::work_area_changed();
                if m == WM_DISPLAYCHANGE {
                    ui::set_dpi(ui::dpi_default());
                    desk_alpha::clear_label_cache(); // resolution or monitor DPI changed: refresh the font and cached labels
                    apply_icon_size(ST.with_borrow(|st| st.list));
                    reload_wall(); // monitors came, went or changed resolution: each one gets its picture again
                    let (vx, vy, vw, vh) = virt();
                    SetWindowPos(h, HWND_BOTTOM, vx, vy, vw, vh, SWP_NOACTIVATE);
                    desk::size_workerw(h, vw, vh); // sync w_host/w_wall even when (vx, vy) changed without changing (vw, vh)
                    desk_alpha::invalidate_wallpaper(ST.with_borrow(|st| st.list));
                    redraw_desktop(h);
                } else if wp == SPI_SETDESKWALLPAPER as usize || (wp == 0 && is_desktop_setting(lp)) {
                    follow_wallpaper(h);
                } else if wp == SPI_SETWORKAREA as usize {
                    winrust_common::style::reload();
                    let list = ST.with_borrow(|st| st.list);
                    if !list.is_null() {
                        set_desktop_spacing(list);
                        place_desk_list(list);
                    }
                }
                0
            }
            windows_sys::Win32::UI::WindowsAndMessaging::WM_SYSCOLORCHANGE if desk() => { follow_wallpaper(h); 0 }
            // mouse buttons 4 / 5 (and keyboard media keys) arrive as APPCOMMAND_BROWSER_BACKWARD / _FORWARD
            0x0319 if !desk() && matches!((lp >> 16) & 0x7FF, 1 | 2) => { nav(h, (lp >> 16) & 0x7FF == 1); 1 }
            // the list reports its button downs here: middle click on a folder row opens it in a new tab
            WM_PARENTNOTIFY if !desk() && (wp & 0xFFFF) as u32 == WM_MBUTTONDOWN => {
                let list = ST.with_borrow(|st| st.list);
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                if WindowFromPoint(pt) == list {
                    ScreenToClient(list, &mut pt);
                    let mut ht: LVHITTESTINFO = std::mem::zeroed();
                    ht.pt = pt;
                    let i = put(list, LVM_SUBITEMHITTEST, 0, &mut ht as *mut _ as isize);
                    let dir = ST.with_borrow(|st| usize::try_from(i).ok().and_then(|i| st.rows.get(i)).filter(|r| r.dir && !r.hdr).map(|r| crate::exact::row_path(&st.dir, &r.name)));
                    if let Some(d) = dir { tab_open(d); }
                }
                0
            }
            WM_SIZE => {
                let list = ST.with_borrow(|st| st.list);
                let (cw, ch) = ((lp & 0xFFFF) as i32, ((lp >> 16) & 0xFFFF) as i32);
                if desk() {
                    if wp == SIZE_MINIMIZED as usize { ShowWindow(h, SW_SHOWNOACTIVATE); return 0; } // else a lone "rs-desktop" title bar (#3423)
                    place_desk_list(list);
                    desk::size_workerw(h, cw, ch); desk::check_live(h, list);
                } else {
                    static WAS_MINIMIZED: AtomicBool = AtomicBool::new(false);
                    ui::layout_children(cw, ch);
                    InvalidateRect(h, ptr::null(), 0);
                    if cw > 0 && ch > 0 && wp != SIZE_MINIMIZED as usize {
                        startup::drain_pending_select(h);
                    }
                    if wp == SIZE_MINIMIZED as usize {
                        WAS_MINIMIZED.store(true, Relaxed);
                    } else if WAS_MINIMIZED.swap(false, Relaxed) && ST.with_borrow(|st| !st.dir.as_os_str().is_empty()) {
                        let dir = cur_dir();
                        maybe_auto_calc_folder_sizes(h, &dir);
                    }
                }
                0
            }
            WM_PAINT if !desk() => { ui::paint_status(h); 0 }
            WM_COPYDATA if !desk() => {
                let c = &*(lp as *const windows_sys::Win32::System::DataExchange::COPYDATASTRUCT);
                if (c.dwData != TAB_MAGIC && c.dwData != TAB_MOVE_MAGIC) || c.lpData.is_null() { return 0; }
                keep_open(h);
                let s: Vec<u16> = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize).as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                let s = String::from_utf16_lossy(&s);
                if c.dwData == TAB_MOVE_MAGIC {
                    let Some((slot, dir)) = parse_tab_move(&s) else { return 0 };
                    // later: a slow folder must not hold up the sender
                    PostMessageW(h, WM_TAB_MOVE, Box::into_raw(Box::new((slot, dir))) as usize, 0);
                    return 1;
                }
                // later: a slow folder must not hold up the sender
                let _ = wm::TAB.post(h as isize, s);
                1
            }
            WM_TAB_DRAG if !desk() => {
                let (sx, sy) = (wp as isize as i32, lp as i32);
                ui::remote_tab_drag(h, sx, sy).map_or(0, |slot| slot as isize + 1)
            }
            WM_TAB_DRAG_LEAVE if !desk() => { ui::clear_remote_tab_drag(h); 0 }
            WM_TAB_MOVE => {
                let (slot, dir) = *Box::from_raw(wp as *mut (usize, PathBuf));
                ui::clear_remote_tab_drag(h);
                tab_insert(h, slot, dir, true);
                if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); }
                winrust_common::fg::force(h);
                0
            }
            WM_TAB => { startup::on_tab_select(h, &wm::TAB.take(wp)); 0 }
            wm::WM_UI => on_ui(h, wp, lp),
            // WM_DEVICECHANGE: a drive came or went (device tree changed, arrival, removal): debounce so bus resets don't stall (#186)
            0x0219 if !desk() && matches!(wp, 0x0007 | 0x8000 | 0x8004) => { navigate::ejected::device_event(h, wp, lp); SetTimer(h, 9, 400, None); 1 }
            WM_ERASEBKGND if desk() && desk::erase(wp as _, h) => 1,
            WM_WINDOWPOSCHANGING if desk() => { // the desktop never rises above other windows
                desk::on_windowposchanging(h, lp as *mut WINDOWPOS);
                0
            }
            WM_WINDOWPOSCHANGED if desk() => {
                desk::on_windowposchanged(h, lp as *const WINDOWPOS);
                DefWindowProcW(h, m, wp, lp)
            }
            WM_DRAWITEM | WM_MEASUREITEM if menu::message(h, m, lp) => 1,
            WM_INITMENUPOPUP => {
                let result = sh::menu_msg(m, wp, lp);
                if menu::themed_shell_active() { menu::init_shell_popup(wp as HMENU); }
                result.unwrap_or_else(|| DefWindowProcW(h, m, wp, lp))
            }
            WM_MENUCHAR => sh::menu_msg(m, wp, lp).filter(|&r| r != 0) // our own popups need it as much as themed Shell rows
                .or_else(|| menu::menu_char(lp as HMENU, wp as u16))
                .unwrap_or_else(|| DefWindowProcW(h, m, wp, lp)),
            WM_DRAWITEM | WM_MEASUREITEM => sh::menu_msg(m, wp, lp)
                .unwrap_or_else(|| DefWindowProcW(h, m, wp, lp)),
            WM_NOTIFY => on_notify(h, lp),
            WM_SETFOCUS => { edits::restore_focus(); 0 }
            WM_APP => { reload(h); 0 }
            WM_RETRY => { retry_rename(h); 0 }
            WM_RENAMED => { show_renamed(wm::RENAMED.take(wp)); 0 }
            wm::WM_ROWS => { listing::answered(h, wm::ROWS.take(wp)); 0 }
            WM_SELECT => { startup::on_select_msg(h, &wm::SELECT.take(wp)); 0 }
            WM_NET => {
                let (request, p, result) = wm::NET.take(wp);
                if !wm::NETWORK_NAV.is_live(request) { return 0; }
                match result {
                    Ok(()) => go(h, p),
                    Err(e) if e.raw_os_error() == Some(ERROR_CANCELLED as i32) => (),
                    Err(e) => {
                        if MessageBoxW(h, w(&not_opened_text(&p, &e.to_string())).as_ptr(), w("WinRust Explorer").as_ptr(), MB_RETRYCANCEL | MB_ICONWARNING | MB_DEFBUTTON2) == IDRETRY && wm::NETWORK_NAV.is_live(request) {
                            open_path(h, p);
                        }
                    }
                }
                0
            }
            wm::WM_SHELL_SELECT => { keep_open(h); shell_select(h as isize, wm::SHELL_SELECT.take(wp)); 0 }
            wm::WM_DROP_TRANSFER => { actions::run_drop(h, wm::DROP_TRANSFER.take(wp)); 0 }
            wm::WM_SHELL_TRANSFER => { actions::finish_shell_transfer(h, wm::SHELL_TRANSFER.take(wp)); 0 }
            WM_JOB => {
                let done = wm::JOB.take(wp);
                if done.invalidate_undo { record_unsupported(); }
                if let Some(undo) = done.undo { arrived(&undo); record(undo); }
                actions::finish_job_transfer(h, done.err.is_none() && !jobs::last_cancelled());
                show_pasted(h);
                ui::status_dirty(h);
                if let Some(e) = done.err { MessageBoxW(h, w(&e).as_ptr(), w("WinRust Explorer").as_ptr(), MB_ICONWARNING); }
                if let Some(seq) = done.cut { actions::cut_arrived(seq); }
                if let Some((files, open)) = done.taken { actions::taken(h, files, open); }
                actions::drain_queued(h); // a paste that waited for this job
                0
            }
            WM_NAV => events::on_nav(h, wp),
            wm::WM_SIZE_WATCH => { listing::size_watch::ready(h, wp as u32); 0 }
            WM_DIRSIZE => events::on_dirsize(h, wp),
            wm::WM_SIZE_OPTIONS if !desk() => { smart::changed(h, wp != 0); 0 }
            wm::WM_SIZE_RESULTS if !desk() => { smart::deliver(h, wp as u32); 0 }
            WM_ICON => { rowicons::drain(h); 0 }
            WM_SEARCH => { on_search_step(h, wm::SEARCH.take(wp)); 0 }
            wm::WM_GONE => { drop_hits(h, wm::GONE.take(wp)); 0 }
            WM_LOOK => { look(h); 0 }
            WM_PICTURE => { listing::pictures::made_later(wp, lp); 0 }
            WM_THUMB => { listing::pictures::drain(h); 0 }
            WM_THUMB_ICON => { thumbicons::drain(h); 0 }
            WM_DESTHUMB => {
                let res = wm::DESTHUMB.take(wp);
                if !icons_only::on() {
                    let list = ST.with_borrow(|st| st.list);
                    desk_thumbs::on_result(list, res);
                }
                0
            }
            WM_GO => events::on_go(h, wp),
            WM_CONTEXTMENU if desk() => {
                desk::defer_context_menu(h, wp, lp);
                0
            }
            wm::WM_DESK_CONTEXTMENU if desk() => {
                desk::context_menu(h, ST.with_borrow(|st| st.list), lp);
                0
            }
            winrust_common::touch::WM_GESTURENOTIFY if !desk() => {
                winrust_common::touch::allow_vertical_pan(h);
                DefWindowProcW(h, m, wp, lp)
            }
            winrust_common::touch::WM_GESTURE if !desk() => events::on_gesture(h, m, wp, lp),
            // a left press in the list margins starts the drag in the list, like a drag inside the list
            WM_LBUTTONDOWN if !desk() => {
                if ui::forward_margin_press(h, wp, lp) { 0 } else { DefWindowProcW(h, m, wp, lp) }
            }
            // the list margins belong to the window, not the list: right-clicking them opens the folder's own menu
            WM_RBUTTONUP if !desk() => {
                let mut at = POINT { x: lp as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
                ClientToScreen(h, &mut at);
                bg_menu(h, Some(at));
                0
            }
            WM_DESKCHANGED => { SetTimer(h, 8, 300, None); 0 } wm::WM_FENCE_PROBE => { fences::PROBE_DONE.store(true, Relaxed); 0 } // debounce; fence hang probe
            wm::WM_BIN_ICON => { if desk() { desktop::show_bin(ST.with_borrow(|st| st.list)); } 0 }
            WM_CLIPBOARDUPDATE => { PostMessageW(h, wm::WM_CLIPCUE, 0, 0); 0 }
            wm::WM_CLIPCUE => { clipcue::refresh(); 0 }
            wm::WM_SHELL_BADGES => { crate::shell_badges::changed(h, wp, lp); 0 }
            wm::WM_PORTABLE_DEVICES => { let (scan_id, result) = wm::PORTABLE_DEVICES.take(wp); ui::on_portable_devices(h, scan_id, result); 0 }
            wm::WM_DRIVES => { let (scan_id, drives, onedrive) = wm::DRIVES.take(wp); ui::on_drives(h, scan_id, drives, onedrive); 0 }
            wm::WM_NAV_TREE => { let (generation, key, dirs) = wm::NAV_TREE.take(wp); ui::on_nav_tree(generation, key, dirs); 0 }
            wm::WM_ROTATE => {
                let failures = wm::ROTATE.take(wp);
                let text = failures.iter().map(|(path, reason)| trf!("rust_explorer.couldn_t_rotate", path.display(), reason)).collect::<Vec<_>>().join("\n");
                actions::warn(h, &text);
                0
            }
            desk::SPAWN_WORKERW if desk() => { desk::spawn_workerw(h); 0 }
            WM_TIMER => events::on_timer(h, wp).unwrap_or_else(|| DefWindowProcW(h, m, wp, lp)),
            // Alt+F4 on the desktop or its icon list (Windows passes it up to us) ends up here. Like Explorer's desktop it
            // offers to shut down; DefWindowProcW would destroy the desktop, wallpaper and icons included (#189)
            WM_CLOSE if desk() => { power::ask(); 0 }
            WM_CLOSE if defer_job_close(h) => 0,
            WM_DESTROY => { if desk() { RemovePropW(h, w(winrust_common::desktop::DESKTOP_PROP).as_ptr()); desk::shell_hint::clear_desktop_non_rude(h); desk::destroy_hosts(); } fences::trace("chrome WM_DESTROY (main window destroyed -> quit)"); navigate::zoom::flush_zoom_save(h); ui::smooth_scroll::cancel_all(); wm::NETWORK_NAV.bump(); wm::LISTING.bump(); OWNER_ALIVE.store(false, Relaxed); lan_qr::signal_close_all(); cancel_dir_sizes(); rowicons::clear_inbox(); listing::pictures::clear_inbox(); listing::pictures::clear_caches(); thumbicons::clear_cache(); if !desk() && GetWindowLongW(h, GWL_STYLE) as u32 & WS_OVERLAPPEDWINDOW != 0 { save_place(h); startup::session::save_if_enabled(); } clipcue::leave(h); crate::shell_badges::stop(h); shellwin::revoke(); PostQuitMessage(0); 0 }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_change_decodes_utf16_association_sections() {
        let src = include_str!("mod.rs").split("#[cfg(test)]").next().unwrap_or_default();
        assert!(src.contains("wstr(lp as *const u16)"), "WM_SETTINGCHANGE must decode LPCWSTR via wstr");
        assert!(!src.contains("CStr::from_ptr"), "no ANSI CStr decoding in a Unicode process");
        for (text, want) in [
            ("ShellState", true),
            ("Associations", true),
            (r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts", true),
            ("SPI_SETNONCLIENTMETRICS", false),
            ("WindowsThemeElement", false),
        ] {
            let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
            let section = wstr(wide.as_ptr());
            assert_eq!(section, text);
            assert_eq!(hide_ext::association_setting_change(Some(&section)), want, "{text:?}");
        }
        assert!(hide_ext::association_setting_change(Some(""))); // lp == 0
        assert!(!hide_ext::association_setting_change(None)); // wp != 0
    }
}
