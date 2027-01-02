//! rust-explorer: WM_NOTIFY dispatch and list context menus.

use super::{EDITING, RETRY, TYPED, ask_picture, look_soon, renamed, utf16_prefix_len};
use crate::*;

pub(crate) unsafe fn on_notify(h: HWND, lp: LPARAM) -> LRESULT {
        let nm = &*(lp as *const NMHDR);
        let list = ST.with_borrow(|st| st.list);
        match nm.code {
            NM_CUSTOMDRAW if nm.hwndFrom == list && !desk() => return ui::list_draw(lp), // the rows are painted by hand
            LVN_ITEMCHANGING => {
                // a date heading is a handle, not a file: clicking it must not select or focus it
                let lv = &*(lp as *const NMLISTVIEW);
                if lv.uChanged & LVIF_STATE != 0 && lv.uNewState & LVIS_SELECTED != 0 && lv.uOldState & LVIS_SELECTED == 0 {
                    let hdr = ST.with_borrow(|st| usize::try_from(lv.iItem).ok().and_then(|i| st.rows.get(i)).is_some_and(|r| r.hdr));
                    if hdr { return 1; }
                }
            }
            LVN_ITEMCHANGED | LVN_ODSTATECHANGED => {
                ui::trim_pending_shift(nm.hwndFrom);
                ui::invalidate_expanded_label(nm.hwndFrom);
                ui::status_dirty(h);
                details::refresh();
                if desk() {
                    desk_alpha::request_render(list);
                } else if nm.code == LVN_ITEMCHANGED && ST.with_borrow(|st| st.thumbs && !st.grouped_icons && !viewmode::compact_icon()) {
                    let lv = &*(lp as *const NMLISTVIEW);
                    if lv.uChanged & LVIF_STATE != 0 && (lv.uNewState ^ lv.uOldState) & (LVIS_SELECTED | LVIS_FOCUSED) != 0 {
                        // Selection/focus flips between full untruncated label and compact 2-line label: redraw cleanly.
                        InvalidateRect(nm.hwndFrom, ptr::null(), 0);
                    }
                }
            }
            LVN_GETDISPINFOW if nm.hwndFrom == list => {
                let it = &mut (*(lp as *mut NMLVDISPINFOW)).item;
                // a request that arrives while ST is borrowed is skipped; icon extraction runs outside the borrow (#722)
                let need_icon = ST.with(|c| {
                    let Ok(mut st) = c.try_borrow_mut() else { return None };
                    let State { dir, rows, labels, thumbs, himl, ghiml, grouped_icons, .. } = &mut *st;
                    let drives = this_pc(dir) && !ui::searching();
                    let full_paths = ui::searching() || is_home(dir);
                    let i = usize::try_from(it.iItem).ok()?;
                    let n = rows.len();
                    let r = rows.get_mut(i)?;
                    if it.mask & LVIF_TEXT != 0 && it.cchTextMax > 0 {
                        let s = match it.iSubItem {
                            col if drives => ui::drive_text(&r.name, col),
                            0 if r.hdr => r.name[1..].to_string(),
                            _ if r.hdr => String::new(),
                            0 if *thumbs && !viewmode::compact_icon() => {
                                let full = display_label(&r.name, false, full_paths, r.dir);
                                // Only the focused selected thumbnail expands to show the complete filename
                                // (matching `draw_expanded_selected_label`); unselected items stay compact at 2 lines.
                                let cur = SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_FOCUSED) as isize) as u32;
                                let both = LVIS_SELECTED | LVIS_FOCUSED;
                                let expanded = (cur & both) == both || (it.state & both) == both;
                                if expanded {
                                    ui::thumb_expanded_label(list, &full)
                                } else {
                                    if labels.len() != n { labels.resize(n, String::new()); }
                                    if labels[i].is_empty() { labels[i] = ui::thumb_label(list, &full); }
                                    labels[i].clone()
                                }
                            },
                            0 => display_label(&r.name, desk(), full_paths, r.dir),
                            1 => date_text(r.shown_time()),
                            2 => type_text(&r.name, r.dir),
                            3 if r.size != SIZE_UNKNOWN => size_format::details(r.size),
                            4 => crate::availability::text(r.avail).to_string(),
                            col if col as usize == ui::PATH_ITEM && ui::search_paths() => listing::hit_parent(&r.name).to_string(),
                            _ => String::new(),
                        };
                        let u: Vec<u16> = s.encode_utf16().take(utf16_prefix_len(&s, it.cchTextMax as usize - 1)).collect();
                        ptr::copy_nonoverlapping(u.as_ptr(), it.pszText, u.len());
                        *it.pszText.add(u.len()) = 0;
                    }
                    if r.hdr { if it.mask & LVIF_IMAGE != 0 { it.iImage = I_IMAGENONE; } return None; }
                    // the thumbnail view's own drawing dims a cut file's picture (LVIS_CUT); the details rows are painted by hand (ui.rs)
                    if it.mask & LVIF_STATE != 0 && it.stateMask & LVIS_CUT != 0 && !drives && clipcue::state(&crate::exact::row_path(dir, &r.name)) == clipcue::CUT { it.state |= LVIS_CUT; }
                    if it.mask & LVIF_IMAGE != 0 && *thumbs && !drives && !viewmode::compact_icon() {
                        let no_thumbs = icons_only::on();
                        if !no_thumbs {
                            ask_picture(h, dir, r, i);
                            // -1: decode on its way; -2: the bounded queue refused it this time (#4267), so
                            // the look retries admission for the visible rows once a worker frees a slot
                            if matches!(r.thumb, -2 | -1) { look_soon(list, i); }
                        }
                        it.iImage = if !no_thumbs && r.thumb >= 0 { r.thumb } else { I_IMAGENONE };
                        // until the picture comes (or when thumbnails are off): the file type's HD icon,
                        // made below outside the borrow (#722), padded for ghiml in the grouped icon view.
                        if no_thumbs || r.thumb < 0 {
                            let target = if *grouped_icons { Some((*ghiml, true)) } else { Some((*himl, false)) };
                            return Some((r.icon, r.dir, (r.icon < 0).then(|| (dir.clone(), r.name.clone(), r.dir)), i, target));
                        }
                    } else if it.mask & LVIF_IMAGE != 0 {
                        return Some((r.icon, r.dir, (r.icon < 0).then(|| (dir.clone(), r.name.clone(), r.dir)), i, None));
                    }
                    None
                });
                if let Some((cached, is_dir, fetch, i, thumb_list)) = need_icon {
                    let sys = match fetch {
                        Some((dir, name, is_dir)) if !desk() => icon_soon(h, &dir, i, &name, is_dir),
                        Some((dir, name, is_dir)) => {
                            let idx = icon_of(&dir.join(&name), is_dir);
                            store_row_icon(&dir, i, &name, is_dir, idx);
                            idx
                        }
                        None => cached,
                    };
                    it.iImage = match thumb_list {
                        Some((himl, grouped)) => thumbicons::thumb_icon(h, himl, grouped, sys, is_dir, Some(i)).unwrap_or(I_IMAGENONE),
                        None if desk() => desktop_icon(sys),
                        None => sys,
                    };
                }
            }
            LVN_ODFINDITEMW if nm.hwndFrom == list => {
                // typing a name in the list selects the matching row (#81, #130); -1 = no match, the selection stays
                let f = &*(lp as *const NMLVFINDITEMW);
                if f.lvfi.flags & (LVFI_STRING | LVFI_PARTIAL) == 0 || f.lvfi.psz.is_null() { return -1; }
                let mut n = 0;
                while *f.lvfi.psz.add(n) != 0 { n += 1; }
                let typed = String::from_utf16_lossy(std::slice::from_raw_parts(f.lvfi.psz, n));
                TYPED.set(Some(std::time::Instant::now()));
                let start = usize::try_from(f.iStart).unwrap_or(0);
                let hit = ST.with(|c| c.try_borrow().ok().and_then(|st| {
                    let drives = this_pc(&st.dir) && !ui::searching(); // a drive is found by its label and by its letter
                    let full_paths = ui::searching() || is_home(&st.dir);
                    find_row(st.rows.len(), start, &typed, |i| st.rows.get(i).filter(|r| !r.hdr).into_iter()
                        .flat_map(move |r| [Some(display_label(&r.name, desk(), full_paths, r.dir)), drives.then(|| ui::drive_text(&r.name, 0))]).flatten())
                }));
                return hit.map_or(-1, |i| i as LRESULT);
            }
            LVN_ITEMACTIVATE => {
                let a = &*(lp as *const NMITEMACTIVATE);
                open_row(h, a.iItem, a.uKeyFlags);
            }
            NM_CLICK | NM_DBLCLK if nm.hwndFrom == list && !desk() => {
                let a = &*(lp as *const NMITEMACTIVATE);
                if a.iItem >= 0 {
                    // Details group headings are handled directly in list_proc WM_LBUTTONDOWN (chevron folds, title selects group).
                } else if nm.code == NM_DBLCLK && !ui::in_grouped_margin_press() && ui::empty_click_up_enabled() {
                    // A deliberate double click on empty space goes up, even when files open with one click (#5405).
                    PostMessageW(h, WM_NAV, 4, 0);
                }
            }
            NM_RCLICK if nm.hwndFrom == list && !desk() => {
                let a = &*(lp as *const NMITEMACTIVATE);
                let mut at = a.ptAction;
                windows_sys::Win32::Graphics::Gdi::ClientToScreen(list, &mut at);
                list_menu(h, a.iItem as isize, at);
                return 1; // else WM_CONTEXTMENU opens a second menu (#262)
            }
            LVN_COLUMNCLICK => {
                if showing_drives() { return 0; } // volumes stay in drive-letter order
                let c = ui::sort_id((*(lp as *const NMLISTVIEW)).iSubItem as usize);
                if c == listing::PATH_COL && !ui::search_paths() { return 0; }
                let asc = if SORT_COL.load(Relaxed) == c { !SORT_ASC.load(Relaxed) } else { true };
                sort_column(h, list, c, asc);
            }
            code if code == LVN_BEGINDRAG || (code == LVN_BEGINRDRAG && !desk()) => {
                ui::finish_pending_shift(list);
                let lv = &*(lp as *const NMLISTVIEW);
                if !desk() && lv.iItem >= 0 && put(list, LVM_GETITEMSTATE, lv.iItem as usize, LVIS_SELECTED as isize) == 0 {
                    let valid = ST.with_borrow(|st| usize::try_from(lv.iItem).ok().and_then(|i| st.rows.get(i)).is_some_and(|r| !r.hdr && !is_special_row(&r.name)));
                    if valid {
                        let mut it: LVITEMW = std::mem::zeroed();
                        it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                        put(list, LVM_SETITEMSTATE, usize::MAX, &it as *const _ as isize);
                        it.state = LVIS_SELECTED | LVIS_FOCUSED;
                        put(list, LVM_SETITEMSTATE, lv.iItem as usize, &it as *const _ as isize);
                        put(list, LVM_SETSELECTIONMARK, 0, lv.iItem as isize);
                    }
                }
                let (_, _, paths) = selected();
                if let Some(result) = sh::try_zip_drag(h, list as _, &paths) {
                    if let Err(e) = result { warn(h, &e.message()); }
                    return 0;
                }
                if drag_taken_by_job(h, &paths) { return 0; }
                let paths = match real_paths(&paths) { Ok(p) => p, Err(e) => { warn(h, &e); return 0; } }; // out of a zip: real files first
                drag_log(&format!("BEGINDRAG desk={} selected={}", desk(), paths.len()));
                if desk() && paths.is_empty() { // only the Recycle Bin: no file for OLE (#261)
                    let p = (*(lp as *const NMLISTVIEW)).ptAction;
                    desk::drag_start((p.x, p.y));
                    desk::drag_icon(h, list);
                }
                if !paths.is_empty() {
                    let is_desk = desk();
                    if is_desk {
                        let p = (*(lp as *const NMLISTVIEW)).ptAction;
                        desk::drag_start((p.x, p.y));
                        desk::drag_preview_begin(list);
                    }
                    // Desktop drags draw their own snapped target preview; the OLE drag gets no separate floating image.
                    let r = if is_desk { sh::drag(h, std::ptr::null_mut(), &paths) } else { sh::drag(h, list as _, &paths) };
                    drag_log(&format!("drag finished: {r:?}"));
                    if desk() { desk::forget_if_cancelled(); }
                    // dropped on the desktop itself: the icons were moved (or went into a folder icon), no reload needed
                    let handled = is_desk && desk::drag_end(h, list);
                    drag_log(&format!("moved on the desktop: {handled}"));
                    if !handled { after_job(h); }
                }
            }
            LVN_KEYDOWN => {
                return 0; // handled in the message loop via handle_list_key

            }
            LVN_BEGINLABELEDITW => {
                EDITING.take();
                if showing_drives() { return 1; }
                let idx = usize::try_from((*(lp as *const NMLVDISPINFOW)).item.iItem).ok();
                let row = idx.and_then(|i| ST.with_borrow(|st| st.rows.get(i).map(|r| (r.hdr, r.dir, r.name.clone()))));
                if row.as_ref().is_some_and(|(hdr, _, name)| *hdr || is_special_row(name)) { return 1; } // a heading, a namespace row or the home folder cannot be renamed
                let orig = row.as_ref().map(|r| r.2.clone());
                EDITING.set(orig.clone().map(|name| (cur_dir(), name)));
                let e = SendMessageW(list, LVM_GETEDITCONTROL, 0, 0) as HWND;
                if e != 0 as HWND {
                    LABEL_OLD.store(SetWindowLongPtrW(e, GWLP_WNDPROC, label_proc as *const () as isize), std::sync::atomic::Ordering::Relaxed);
                    if let (Some(i), Some((_, is_dir, name))) = (idx, row) {
                        if desk() { desk_alpha::begin_rename(list, e, i, is_dir, &name); } // widen the box for the full name (#682)
                        else { ui::begin_rename(list, e, i, is_dir, &name); }
                    }
                    if let Some((at, for_name, typed)) = RETRY.with_borrow_mut(|r| r.take())
                        && idx == Some(at) && orig.as_deref() == Some(for_name.as_str()) {
                            // a refused rename reopening (#683): the typed text back in, selected to fix; posted so it lands after begin_rename's own label and selection
                            let _ = wm::LABEL_FULL.post(e as isize, (w(&typed), usize::MAX)); // usize::MAX: select it all
                        }
                }
                if desk() { desk_alpha::request_render(list); }
            }
            LVN_ENDLABELEDITW => {
                ui::end_rename(list);
                let it = &(*(lp as *const NMLVDISPINFOW)).item;
                // the rows may have shifted under the name box (a reload): go by the name it opened on, never by the index
                let row = EDITING.take().and_then(|(dir, old)| ST.with_borrow(|st| {
                    if st.dir != dir { return None; }
                    let i = st.rows.iter().position(|r| !r.hdr && r.name == old)?;
                    Some((i, dir, old, st.rows[i].dir))
                }));
                if !it.pszText.is_null() {
                    let new = wstr(it.pszText);
                    if !new.is_empty() && ui::has_invalid_name_chars(&new) {
                        // refused (#683): returning FALSE ends this editor, so retry_rename reopens it on the typed text with an explanation; separators alone would also move the item
                        if let Some((i, _, orig, _)) = row {
                            RETRY.with_borrow_mut(|r| *r = Some((i, orig, new)));
                            PostMessageW(h, WM_RETRY, 0, 0);
                        }
                    } else if !new.is_empty()
                        && let Some((_, dir, old, is_dir)) = row {
                            let from = exact::row_path(&dir, &old);
                            let new = ui::keep_link_ext(&from, new);
                            let old_file = from.file_name().map(exact::show_name).unwrap_or_default();
                            if new != old_file {
                                RENAMING.store(true, Relaxed);
                                let (outcome, name) = desk::rename_file(h, &from, &new);
                                RENAMING.store(false, Relaxed);
                                match outcome {
                                    sh::Outcome::Done => {
                                        record_rename(&from, name.as_deref());
                                        match name {
                                            Some(name) if !desk() => renamed(h, &old, &from, &name, &dir, is_dir),
                                            // the desktop maps its saved cells by name: reload there; a folder window keeps the row in place, unless its folder was merged into another
                                            _ => _ = PostMessageW(h, WM_APP, 0, 0),
                                        }
                                    }
                                    sh::Outcome::Failed(e) if exact::beyond_shell(&from) => warn(h, &e),
                                    _ => {} // shell reports failures itself; cancelled does nothing
                                }
                            }
                        }
                }
                if desk() { desk_alpha::request_render(list); }
            }
            _ => {}
        }
        0
}

/// The menu for row `i` (-1: none) of a folder window, opened at `at` (screen): a drive's own menu, the item menu of the
/// selection, or the background menu. A right click and the keyboard (#670) both open it.
unsafe fn list_menu(h: HWND, i: isize, at: POINT) {
    if showing_drives() {
        if let Some(drive) = drive_at(i) {
            let menu = CreatePopupMenu();
            menu::item(menu, 1, "\u{E838}", tr!("rust_explorer.open_2"), false);
            menu::item(menu, 3, "\u{E8A7}", open_tab_label(), false);
            if context_menus::eject::can_eject(&drive) {
                menu::item(menu, 4, "\u{E898}", context_menus::eject::label(), false);
            }
            menu::item(menu, 2, "\u{E946}", tr!("rust_explorer.properties"), false);
            match menu::track(h, menu) {
                1 => go(h, drive),
                3 => tab_open(drive),
                4 => context_menus::eject::eject(h, &drive),
                2 => properties(&drive),
                _ => {}
            }
        } else { bg_menu(h, Some(at)); }
        return;
    }
    let (_, dir, paths) = selected();
    if !paths.is_empty() { item_menu(h, &dir, &paths, Some(at)); }
    else { bg_menu(h, Some(at)); }
}

/// The context-menu key and Shift+F10 in a folder window: the menu under the focused selected row, or the background menu
/// at the list's corner when nothing is selected. The desktop has its own desk::context_menu (#670).
pub(crate) unsafe fn keyboard_menu(h: HWND, list: HWND) {
    let (i, at) = under_selected(list);
    list_menu(h, i, at);
}

/// The focused selected row and the screen point under its name; -1 and the list's corner when nothing is selected.
pub(crate) unsafe fn under_selected(list: HWND) -> (isize, POINT) {
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    let i = put(list, LVM_GETNEXTITEM, usize::MAX, (LVNI_FOCUSED | LVNI_SELECTED) as isize);
    let mut r = RECT { left: LVIR_LABEL as i32, ..std::mem::zeroed() };
    let mut at = if i >= 0 && put(list, LVM_GETITEMRECT, i as usize, &mut r as *mut _ as isize) != 0 { POINT { x: r.left, y: r.bottom } } else { POINT { x: ui::sc(8), y: ui::sc(8) } };
    ClientToScreen(list, &mut at);
    (i, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The row the list is told when `typed` is typed with the search starting at row `start`.
    fn typed_row(start: i32, typed: &str) -> isize {
        let text = w(typed);
        let mut f: NMLVFINDITEMW = unsafe { std::mem::zeroed() }; // no window: `hwndFrom` is null, like `ST.list` in a test
        f.hdr.code = LVN_ODFINDITEMW;
        f.iStart = start;
        f.lvfi.flags = LVFI_STRING | LVFI_PARTIAL;
        f.lvfi.psz = text.as_ptr();
        unsafe { on_notify(ptr::null_mut(), &f as *const _ as LPARAM) }
    }

    fn show(dir: &str, names: &[&str]) {
        ST.with_borrow_mut(|st| {
            st.dir = PathBuf::from(dir);
            st.rows = names.iter().map(|n| Row { avail: 0, display_date: None, name: n.to_string(), dir: false, size: 0, time: 0, created: 0, duration: None, icon: -1, thumb: -2, hdr: false, grp: -1 }).collect();
        });
    }

    #[test]
    fn search_paths_are_parent_directories_and_sort_independently_of_names() {
        let cell = |i, column: usize| {
            let mut buf = [0u16; 1024];
            let mut info = NMLVDISPINFOW::default();
            info.hdr.code = LVN_GETDISPINFOW;
            info.item.mask = LVIF_TEXT;
            info.item.iItem = i;
            info.item.iSubItem = column as i32;
            info.item.pszText = buf.as_mut_ptr();
            info.item.cchTextMax = buf.len() as i32;
            unsafe {
                on_notify(ptr::null_mut(), &mut info as *mut _ as LPARAM);
                wstr(buf.as_ptr())
            }
        };
        let long = format!(r"D:\{}\中文", "资料".repeat(140));
        show(THIS_PC, &[r"C:\B\report", r"C:\A\report", r"C:\report", &format!(r"{long}\report"), r"\\nas\share\work\report"]);
        ui::set_search(Some("report".into()));
        ST.with_borrow_mut(|s| s.rows[3].dir = true);
        for (i, dir) in [r"C:\B", r"C:\A", r"C:\", &long, r"\\nas\share\work"].iter().enumerate() {
            assert_eq!(cell(i as i32, 0), "report");
            assert_eq!(cell(i as i32, ui::PATH_ITEM), *dir);
        }
        show(THIS_PC, &[r"C:\B\a", r"C:\A\z", r"C:\A\a"]);
        for (asc, first) in [(true, r"C:\A"), (false, r"C:\B")] {
            ST.with_borrow_mut(|s| sort_rows(&mut s.rows, ui::sort_id(ui::PATH_ITEM), asc, None));
            assert_eq!(cell(0, ui::PATH_ITEM), first);
            assert_eq!(cell(0, 0), "a");
        }
        ui::set_search(None);
        show(r"C:\A", &["report"]);
        assert_eq!(cell(0, ui::PATH_ITEM), "");
        show("", &[]);
    }

    #[test]
    fn typing_selects_by_the_name_the_list_shows() {
        // search results carry whole paths, the list shows the file names
        show(r"C:\", &[r"C:\a\report.txt", r"C:\b\tool.lnk"]);
        ui::set_search(Some("o".into()));
        assert_eq!(typed_row(0, "rep"), 0);
        assert_eq!(typed_row(0, "Tool"), 1);
        assert_eq!(typed_row(0, "c"), -1, "no shown name starts with the drive letter");
        ui::set_search(None);
        // a folder
        show(r"C:\a", &["notes.txt", "report.txt", "Reports"]);
        assert_eq!(typed_row(0, "rep"), 1);
        assert_eq!(typed_row(2, "rep"), 2);
        assert_eq!(typed_row(0, "x"), -1);
        // This PC: by the volume label and by the letter
        show(THIS_PC, &[r"C:\", r"D:\"]);
        ui::DRIVES.set([(r"C:\", "System (C:)"), (r"D:\", "Games (D:)")].map(|(root, title)| ui::Drive { root: root.into(), title: title.into(), kind: "", cap: None, icon: 0, sys: -1 }).into());
        assert_eq!(typed_row(0, "games"), 1);
        assert_eq!(typed_row(0, "d"), 1);
        assert_eq!(typed_row(0, "c"), 0);
        ui::DRIVES.take();
        show("", &[]);
    }

    #[test]
    fn selected_thumbnail_shows_full_name_and_keeps_expanded_during_shell_menu() {
        let _lock = wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let host = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_POPUP, 0, 0, 480, 320, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | LVS_ICON | LVS_OWNERDATA | LVS_SHOWSELALWAYS, 0, 0, 460, 300, host, ptr::null_mut(), inst, ptr::null());
            assert!(!host.is_null() && !list.is_null());
            SetWindowSubclass(list, Some(ui::list_sub), 1, 0);
            let long_name = "[SweetSub&EnkanRec&VCB-Studio] Magia Record [02][Ma10p_1080p][x265_flac].mkv";
            let prev = ST.with_borrow_mut(|st| {
                let old = (st.dir.clone(), std::mem::take(&mut st.rows), std::mem::take(&mut st.labels), st.list, st.main_list, st.thumbs);
                st.dir = PathBuf::from(r"D:\Videos");
                st.rows = vec![Row { avail: 0, display_date: None, name: long_name.to_string(), dir: false, size: 0, time: 0, created: 0, duration: None, icon: -1, thumb: -2, hdr: false, grp: -1 }];
                st.list = list;
                st.main_list = list;
                st.thumbs = true;
                old
            });
            put(list, LVM_SETITEMCOUNT, 1, 0);

            let query_text = |selected_flag: u32| -> String {
                let mut buf = [0u16; 260];
                let mut di: NMLVDISPINFOW = std::mem::zeroed();
                di.hdr.hwndFrom = list;
                di.hdr.code = LVN_GETDISPINFOW;
                di.item.iItem = 0;
                di.item.iSubItem = 0;
                di.item.mask = LVIF_TEXT;
                di.item.state = selected_flag;
                di.item.pszText = buf.as_mut_ptr();
                di.item.cchTextMax = buf.len() as i32;
                on_notify(host, &mut di as *mut _ as LPARAM);
                wstr(buf.as_ptr())
            };

            let want = display_label(long_name, false, false, false);
            let compact = query_text(0);
            assert!(compact.ends_with('…'), "unselected long thumbnail should stay compact with ellipsis, got {compact:?}");
            assert_ne!(compact, want);

            let mut sel: LVITEMW = std::mem::zeroed();
            sel.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            sel.state = LVIS_SELECTED | LVIS_FOCUSED;
            put(list, LVM_SETITEMSTATE, 0, &sel as *const _ as isize);

            let expanded = query_text(0);
            assert!(!expanded.ends_with('…'), "selected thumbnail must not truncate with ellipsis, got {expanded:?}");
            let rejoined: String = expanded.lines().collect::<Vec<_>>().join("");
            let want_flat: String = want.chars().filter(|c| !c.is_whitespace()).collect();
            let got_flat: String = rejoined.chars().filter(|c| !c.is_whitespace()).collect();
            assert_eq!(got_flat, want_flat, "selected thumbnail must expose every character of full display name");

            // While our off-thread Shell context menu host holds focus for `host`, WM_KILLFOCUS is suppressed on `list`.
            sh::set_test_menu_owner(host as _);
            assert!(sh::menu_active_for(host as _));
            assert_eq!(SendMessageW(list, WM_KILLFOCUS, 0, 0), 0);
            sh::set_test_menu_owner(ptr::null_mut());
            assert!(!sh::menu_active_for(host as _));

            ST.with_borrow_mut(|st| {
                st.dir = prev.0;
                st.rows = prev.1;
                st.labels = prev.2;
                st.list = prev.3;
                st.main_list = prev.4;
                st.thumbs = prev.5;
            });
            DestroyWindow(host);
        }
    }
}
