use super::{moves, print::print, replace::Plan};
use super::session::{enabled as session_enabled, on_session_sync, persist_session, schedule_save, toggle_restore_session};
use super::state::*;
use super::tabs::{WM_SHOW_ME, close_all, close_tab, new_tab, open, open_request, save, switch};
use crate::{gui::*, richedit::*};
use std::path::PathBuf;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{
        Controls::Dialogs::*,
        Shell::{DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
    },
};
use winrust_common::{tr, trf};
pub(super) fn ask_find() -> bool {
    let last = moves::selected_words(edit()).unwrap_or_else(|| FIND.with_borrow(|f| f.0.clone()));
    let Some(s) = prompt(main_h(), tr!("wintools.find"), &last) else { return false };
    FIND.with_borrow_mut(|f| f.0 = s);
    true
}
pub(super) fn replace() {
    if !ask_find() {
        return;
    }
    let last = FIND.with_borrow(|f| f.1.clone());
    let Some(with) = prompt(main_h(), tr!("wintools.replace_with"), &last) else { return };
    let needle = FIND.with_borrow_mut(|f| { f.1.clone_from(&with); f.0.clone() });
    let e = edit();
    let old = text(e).replace("\r\n", "\n").replace('\r', "\n");
    let too_large = || info(main_h(), tr!("wintools.the_replacement_result_is_too_large_the"));
    let Some(plan) = Plan::new(&old, &needle, &with, CASE.get()) else { return too_large() };
    let n = plan.count;
    if n == 0 {
        return info(main_h(), tr!("wintools.not_found"));
    }
    let question = trf!("wintools.replace_matches", n = n);
    if confirm(main_h(), &question) && apply_replacement(e, &plan).is_none() { too_large(); }
}

pub(super) fn apply_replacement(e: HWND, plan: &Plan<'_>) -> Option<()> {
    let (mut sel, mut view): (CHARRANGE, POINT) = unsafe { std::mem::zeroed() };
    send(e, EM_EXGETSEL, 0, &mut sel as *mut _ as isize);
    send(e, EM_GETSCROLLPOS, 0, &mut view as *mut _ as isize);
    let (new, at) = plan.build(sel.cpMin as usize)?;
    // one replacement of everything, so one Ctrl+Z takes it all back
    send(e, EM_SETSEL, 0, -1);
    send(e, EM_REPLACESEL, 1, new.as_ptr() as isize);
    invalidate_place();
    // it leaves the caret after the last letter of the file: back to the place the user was at
    send(e, EM_SETSEL, at, at as isize);
    send(e, EM_SETSCROLLPOS, 0, &view as *const _ as isize);
    send(e, EM_SCROLLCARET, 0, 0);
    titles();
    Some(())
}

pub(super) fn choose_font() {
    let mut lf: LOGFONTW = FACE.with_borrow(|f| *f).unwrap_or_else(|| {
        let mut lf: LOGFONTW = unsafe { std::mem::zeroed() };
        unsafe {
            let tmp = crate::gui::font("Consolas", 11);
            GetObjectW(tmp, size_of::<LOGFONTW>() as i32, (&mut lf as *mut LOGFONTW).cast());
            DeleteObject(tmp);
        }
        lf
    });
    let mut c: CHOOSEFONTW = unsafe { std::mem::zeroed() };
    c.lStructSize = size_of::<CHOOSEFONTW>() as u32;
    c.hwndOwner = main_h();
    c.lpLogFont = &mut lf;
    c.Flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_NOVERTFONTS;
    if unsafe { ChooseFontW(&mut c) } != 0 && super::face::horizontal_face(&mut lf) && set_editor_font(lf) {
        super::face::keep(&lf);
    }
}
pub(super) fn zoom(step: i32) {
    ZOOM.set(if step == 0 { 100 } else { (ZOOM.get() as i32 + step).clamp(20, 500) as u32 });
    for d in DOCS.with_borrow(Clone::clone) {
        send(d.edit as HWND, EM_SETZOOM, ZOOM.get() as usize, 100);
    }
    status_redraw();
}

/// Ctrl + wheel is our own zoom, not the edit control's: the status line and Ctrl + "+" would not know about that one.
/// The right-click menu is ours too: the control has none.
pub(super) unsafe extern "system" fn wheel_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    const CONTROL: usize = 8; // MK_CONTROL
    if msg == WM_MOUSEWHEEL && wp & CONTROL != 0 {
        zoom(if (wp >> 16) as i16 > 0 { 10 } else { -10 });
        return 0;
    }
    if msg == WM_CONTEXTMENU {
        super::context::open(h, lp);
        return 0;
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

fn sync_view_menu() {
    for (id, on) in [(19, session_enabled()), (28, super::wrap::on()), (30, CASE.get())] {
        unsafe { CheckMenuItem(BAR.get() as HMENU, id, MF_BYCOMMAND | if on { MF_CHECKED } else { MF_UNCHECKED }) };
    }
}

pub(super) fn command(id: usize) {
    match id {
        1 => new_tab(),
        2 => {
            if let Some(p) = open_file(main_h(), "*.txt|*.txt|*.*|*.*|") {
                open(p);
            }
        }
        3 => { save(false); }
        4 => { save(true); }
        5 => close_all(),
        6 => {
            if ask_find() {
                moves::search(false);
            }
        }
        7 => moves::search(unsafe { GetKeyState(VK_SHIFT as i32) } < 0), // Shift+F3 comes as F3
        25 => moves::search(true),
        26 => moves::go_to_line(),
        27 => moves::insert_now(),
        8 => { send(edit(), EM_SETSEL, 0, -1); }
        9 => print(),
        10 => close_tab(CUR.get()),
        29 => super::closed::reopen(),
        31 => super::format::choose(),
        11 => { send(edit(), EM_UNDO, 0, 0); }
        12 => { send(edit(), EM_REDO, 0, 0); }
        13 => replace(),
        14 => choose_font(),
        15 => zoom(10),
        16 => zoom(-10),
        17 => zoom(0),
        18 => {
            let n = DOCS.with_borrow(Vec::len);
            switch((CUR.get() + 1) % n);
        }
        21..=24 => {
            send(edit(), [WM_CUT, WM_COPY, WM_PASTE, WM_CLEAR][id - 21], 0, 0);
        }
        20 => {
            let n = DOCS.with_borrow(Vec::len);
            switch((CUR.get() + n - 1) % n);
        }
        19 => {
            toggle_restore_session();
            sync_view_menu();
        }
        30 => {
            CASE.set(!CASE.get());
            sync_view_menu();
        }
        28 => {
            super::wrap::toggle();
            sync_view_menu();
        }
        _ => {}
    }
}

pub(super) const WM_CLOSE_TAB: u32 = WM_APP + 23;

fn tab_index(tab: isize) -> Option<usize> {
    DOCS.with_borrow(|d| d.iter().position(|d| d.tab == tab))
}

pub(super) unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            MAIN_H.set(h as isize);
            set_kind(ctl(h, "BUTTON", "+", BS_PUSHBUTTON as u32, 0, 90), KIND_FLAT_STRIP);
            unsafe { SetPropW(h, w("wr-strip").as_ptr(), 1 as HANDLE) };
            menu(h, &[
                (tr!("wintools.file"), &[(1, tr!("wintools.new_tab_ctrl_n")), (29, tr!("wintools.reopen_closed_tab_ctrl_shift_t")), (2, tr!("wintools.open_ctrl_o")), (3, tr!("wintools.save_ctrl_s")), (4, tr!("wintools.save_as_ctrl_shift_s")), (9, tr!("wintools.print_ctrl_p")), (31, tr!("wintools.encoding_and_line_ends")), (0, ""), (10, tr!("wintools.close_tab_ctrl_w")), (5, tr!("wintools.exit"))]),
                (tr!("wintools.edit"), &[(11, tr!("wintools.undo_ctrl_z")), (12, tr!("wintools.redo_ctrl_y")), (0, ""),
                    (21, tr!("wintools.cut_ctrl_x")),
                    (22, tr!("wintools.copy_ctrl_c_2")),
                    (23, tr!("wintools.paste_ctrl_v")),
                    (24, tr!("wintools.delete_del")),
                    (0, ""), (6, tr!("wintools.find_ctrl_f")), (7, tr!("wintools.find_next_f3")), (25, tr!("wintools.find_previous_shift_f3")), (13, tr!("wintools.replace_ctrl_h")), (30, tr!("wintools.match_case")), (26, tr!("wintools.go_to_line_ctrl_g")), (8, tr!("wintools.select_all_ctrl_a")),
                    (27, tr!("wintools.time_and_date_f5"))]),
                (tr!("wintools.view"), &[(14, tr!("wintools.font")), (15, tr!("wintools.zoom_in_ctrl")), (16, tr!("wintools.zoom_out_ctrl")), (17, tr!("wintools.reset_zoom_ctrl_0")), (28, tr!("wintools.word_wrap")),
                    (0, ""), (19, tr!("wintools.restore_previous_session"))]),
            ]);
            // the menus open from buttons under the tabs, not from a bar above them
            unsafe {
                BAR.set(GetMenu(h) as isize);
                for i in [1, 2] {
                    crate::theme::mark_checkable_menu(GetSubMenu(BAR.get() as HMENU, i));
                }
                SetMenu(h, std::ptr::null_mut());
            }
            sync_view_menu();
            for (i, name) in [tr!("wintools.file"), tr!("wintools.edit"), tr!("wintools.view")].into_iter().enumerate() {
                set_kind(ctl(h, "BUTTON", name, BS_PUSHBUTTON as u32, 0, MENUS + i), KIND_FLAT);
            }
            unsafe { DragAcceptFiles(h, 1) };
        }
        WM_SIZE => layout(),
        WM_PAINT => paint(h),
        WM_LBUTTONDOWN if super::format::on_names(h, crate::draw::point(lp)) => super::format::choose(),
        WM_NOTIFY if unsafe { (*(lp as *const NMHDR)).code } == RE_SELCHANGE => status_redraw(),
        WM_SETFOCUS if DOCS.with_borrow(|d| !d.is_empty()) => {
            unsafe { SetFocus(edit()) };
        }
        WM_COMMAND if lp != 0 && wp & 0xffff == 1 && (wp >> 16) as u32 == EN_CHANGE => {
            invalidate_place();
            DOCS.with_borrow_mut(|all| if let Some(d) = all.iter_mut().find(|d| d.edit == lp) { d.text_id = 0; });
            titles();
            schedule_save();
        }
        // A modal prompt pumps queued messages. Its answer must still apply to the same document.
        WM_COMMAND | WM_CLOSE_TAB | WM_CLOSE | WM_DROPFILES | WM_PARENTNOTIFY if unsafe { IsWindowEnabled(h) } == 0 => {
            if msg == WM_DROPFILES {
                unsafe { DragFinish(wp as HDROP) };
            }
        }
        WM_COMMAND if lp != 0 => {
            let (id, code) = (wp & 0xffff, (wp >> 16) as u32);
            if code == BN_CLICKED && id == 90 {
                new_tab();
            } else if code == BN_CLICKED && (MENUS..MENUS + 3).contains(&id) {
                if id == MENUS + 2 {
                    sync_view_menu();
                }
                drop_menu(id - MENUS);
            } else if code == BN_CLICKED
                && let Some(i) = tab_index(lp) {
                    // the cross at the tab's right end closes it
                    let mut at = POINT { x: 0, y: 0 };
                    unsafe {
                        GetCursorPos(&mut at);
                        ScreenToClient(lp as HWND, &mut at);
                    }
                    let width = client(lp as HWND).0;
                    let cross = crate::theme::tab_cross(width, i == CUR.get()); // before it becomes the current one
                    switch(i);
                    if cross && at.x > width - px(30) {
                        close_tab(i);
                    }
                }
        }
        WM_COMMAND => command(wp & 0xffff),
        WM_PARENTNOTIFY if wp as u32 & 0xffff == WM_MBUTTONDOWN => {
            let (x, y) = crate::draw::point(lp);
            let hit = unsafe { ChildWindowFromPointEx(h, POINT { x, y }, CWP_SKIPINVISIBLE) } as isize;
            if tab_index(hit).is_some() {
                // Let the button finish handling the press before destroying it.
                unsafe { PostMessageW(h, WM_CLOSE_TAB, hit as usize, 0) };
            }
        }
        WM_CLOSE_TAB => {
            if let Some(i) = tab_index(wp as isize) {
                close_tab(i);
            }
        }
        WM_COPYDATA => return open_request(h, lp),
        WM_SHOW_ME => winrust_common::fg::force_restore(h),
        WM_SESSION_SYNC => on_session_sync(wp != 0),
        WM_DROPFILES => {
            let mut b = vec![0u16; 32768];
            let drop = wp as HDROP;
            let count = unsafe { DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0) };
            let files: Vec<PathBuf> = (0..count)
                .filter_map(|i| (unsafe { DragQueryFileW(drop, i, b.as_mut_ptr(), b.len() as u32) } > 0).then(|| from_w(&b).into()))
                .collect();
            unsafe { DragFinish(drop) };
            files.into_iter().for_each(open);
        }
        WM_TIMER if wp == SAVE_TIMER => {
            unsafe { KillTimer(h, SAVE_TIMER) };
            persist_session();
        }
        WM_CLOSE => close_all(),
        WM_QUERYENDSESSION => {
            if OWNS_SESSION.get() && session_enabled() {
                unsafe { KillTimer(h, SAVE_TIMER) };
                if persist_session() {
                    return 1;
                }
            }
            return DOCS.with_borrow(|d| d.clone()).iter().all(|d| !modified(d.edit as HWND)) as LRESULT;
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        WM_NCDESTROY => {
            // Every child RichEdit is already destroyed here, so deleting the shared editor font is safe.
            drop_editor_font();
            invalidate_place();
            DOCS.with_borrow_mut(Vec::clear);
            return unsafe { DefWindowProcW(h, msg, wp, lp) };
        }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}
