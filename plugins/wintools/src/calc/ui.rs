use super::{eval::{categories, clean, convert, calc}, history, keys::press, num::{Num, RADIANS, show}};
use crate::gui::*;
use std::cell::{Cell, RefCell};
use winrust_common::tr;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mode {
    Standard,
    Scientific,
    Programmer,
    Converter,
}

pub(super) const BASE: [&str; 24] = ["(", ")", "%", "C", "sqrt", "^", "⌫", "/", "7", "8", "9", "*", "4", "5", "6", "-", "1", "2", "3", "+", "±", "0", ".", "="];
pub(super) const SCI: [&str; 12] = ["sin", "cos", "tan", "asin", "acos", "atan", "ln", "log", "exp", "π", "e", "!"];
pub(super) const PROG: [&str; 12] = ["A", "B", "C ", "D", "E", "F", "and", "or", "xor", "~", "<<", ">>"];
pub(super) const MEMORY: [&str; 4] = ["MC", "MR", "M+", "M−"];
// control ids
pub(super) const FIELD: usize = 1;
pub(super) const HISTORY: usize = 2;
pub(super) const BASES: usize = 3;
pub(super) const CAT: usize = 4;
pub(super) const FROM: usize = 5;
pub(super) const TO: usize = 6;
pub(super) const RESULT: usize = 7;
pub(super) const KEY0: usize = 100; // BASE, then MEMORY
pub(super) const EXTRA0: usize = 200; // SCI or PROG
pub(super) const ANGLE: usize = 220; // DEG or RAD, under SCI

thread_local! {
    pub(super) static MODE: Cell<Mode> = const { Cell::new(Mode::Standard) };
    pub(super) static STORED: Cell<Num> = Cell::default();
    static RESULT_SHOWN: RefCell<Option<String>> = const { RefCell::new(None) }; // what "=" left in the field, until it changes
    pub(super) static MAIN_H: Cell<isize> = const { Cell::new(0) };
    pub(super) static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; // results, as the history list shows them
}

pub(super) fn item(id: usize) -> HWND {
    unsafe { GetDlgItem(MAIN_H.get() as HWND, id as i32) }
}

pub(super) fn put(s: &str) {
    RESULT_SHOWN.take(); // 150 put over the result 15 is not a 0 typed after it
    let f = item(FIELD);
    set_text(f, s);
    let n = s.encode_utf16().count();
    send(f, EM_SETSEL, n, n as isize);
}

/// Keeps `v` in the memory; MC and MR are grey while there is nothing in it.
pub(super) fn store(v: Num) {
    STORED.set(v);
    for i in 0..2 {
        unsafe { EnableWindow(item(KEY0 + BASE.len() + i), (v.v != 0.0) as i32) };
    }
}

pub(super) fn equals(h: HWND) {
    let s = closed(text(item(FIELD)));
    if s.is_empty() {
        return;
    }
    match calc(&s) {
        Some(v) => {
            let r = v.show();
            if r != s {
                history::add(&format!("{s} = {r}"), &r);
            }
            put(&r);
            RESULT_SHOWN.set(Some(r));
        }
        None => info(h, tr!("wintools.cannot_calculate_that")),
    }
}

/// `s` with the brackets that were left open closed, as the history shows it.
pub(super) fn closed(s: String) -> String {
    let open = s.matches('(').count().saturating_sub(s.matches(')').count());
    s + &")".repeat(open)
}

pub(super) fn show_converted(category: usize, v: Option<Num>, from: usize, to: usize) -> String {
    v.map(|v| convert(category, v.v, from, to)).filter(|r| r.is_finite()).map_or(String::new(), show)
}

pub(super) fn update() {
    let v = calc(&text(item(FIELD)));
    if MODE.get() == Mode::Programmer {
        set_text(item(BASES), &v.map_or(String::new(), Num::bases));
    }
    if MODE.get() == Mode::Converter {
        let sel = |id| send(item(id), CB_GETCURSEL, 0, 0).max(0) as usize;
        set_text(item(RESULT), &show_converted(sel(CAT), v, sel(FROM), sel(TO)));
    }
}

pub(super) fn fill_units() {
    let c = send(item(CAT), CB_GETCURSEL, 0, 0).max(0) as usize;
    for (id, first) in [(FROM, 0), (TO, 1)] {
        send(item(id), CB_RESETCONTENT, 0, 0);
        for (name, _) in categories()[c].1 {
            send(item(id), CB_ADDSTRING, 0, w(name).as_ptr() as isize);
        }
        send(item(id), CB_SETCURSEL, first, 0);
    }
}

pub(super) fn set_mode(h: HWND, mode: Mode) {
    let left = text(item(FIELD));
    if clean(&left, mode) != left {
        // the other modes have no hex digits: 0xff would turn into 0 at the next key, and 2e+1 of the scientific mode into 20
        put(&calc(&left).map_or(String::new(), Num::show));
    }
    MODE.set(mode);
    let visible = |id: usize, on: bool| unsafe { ShowWindow(item(id), if on { SW_SHOW } else { SW_HIDE }) };
    let keys = mode != Mode::Converter;
    for i in 0..BASE.len() + MEMORY.len() {
        visible(KEY0 + i, keys);
    }
    let labels: &[&str] = if mode == Mode::Programmer { &PROG } else { &SCI };
    for (i, label) in labels.iter().enumerate() {
        set_text(item(EXTRA0 + i), label.trim());
        visible(EXTRA0 + i, mode == Mode::Scientific || mode == Mode::Programmer);
    }
    visible(ANGLE, mode == Mode::Scientific);
    visible(HISTORY, keys);
    visible(BASES, mode == Mode::Programmer);
    for id in [CAT, FROM, TO, RESULT] {
        visible(id, !keys);
    }
    let (width, height) = match mode {
        Mode::Standard => (560, 500),
        Mode::Scientific => (760, 500),
        Mode::Programmer => (760, 580),
        Mode::Converter => (440, 260),
    };
    unsafe {
        SetWindowPos(h, std::ptr::null_mut(), 0, 0, px(width), px(height), SWP_NOMOVE | SWP_NOZORDER);
        send(h, WM_SIZE, 0, 0);
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(h, std::ptr::null(), 1);
    }
    update();
}

pub(super) fn layout(h: HWND) {
    let (cx, cy) = client(h);
    let gap = px(4);
    let mode = MODE.get();
    place(item(FIELD), gap, gap, cx - 2 * gap, px(52));
    let mut top = px(60);
    if mode == Mode::Converter {
        place(item(CAT), gap, top, cx - 2 * gap, px(200));
        place(item(FROM), gap, top + px(34), cx / 2 - 2 * gap, px(240));
        place(item(TO), cx / 2 + gap, top + px(34), cx / 2 - 2 * gap, px(240));
        place(item(RESULT), gap, top + px(72), cx - 2 * gap, px(52));
        return;
    }
    if mode == Mode::Programmer {
        place(item(BASES), gap, top, cx - 2 * gap, px(76));
        top += px(80);
    }
    let history = px(170);
    let columns = if mode == Mode::Standard { 4 } else { 7 };
    let area = cx - history - 2 * gap;
    let (kw, kh) = (area / columns, (cy - top - gap) / 7);
    // a keypad keeps its order in every language: the mirrored window gets the columns counted the other way
    let rtl = winrust_common::lang().is_rtl();
    let column = |i: i32, of: i32| if rtl { of - 1 - i } else { i };
    for i in 0..4 {
        place(item(KEY0 + BASE.len() + i as usize), gap + column(i, 4) * (area / 4), top, area / 4 - gap, kh - gap);
    }
    let left = if columns == 4 { 0 } else { 3 };
    for i in 0..24 {
        place(item(KEY0 + i as usize), gap + (left + column(i % 4, 4)) * kw, top + (i / 4 + 1) * kh, kw - gap, kh - gap);
    }
    for i in 0..12 {
        place(item(EXTRA0 + i as usize), gap + column(i % 3, 3) * kw, top + (i / 3 + 1) * kh, kw - gap, kh - gap);
    }
    place(item(ANGLE), gap, top + 5 * kh, 3 * kw - gap, kh - gap);
    place(item(HISTORY), cx - history, top, history - gap, cy - top - gap);
}

pub(super) unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            MAIN_H.set(h as isize);
            let e = ctl(h, "EDIT", "", WS_TABSTOP | (ES_RIGHT | ES_AUTOHSCROLL) as u32, WS_EX_CLIENTEDGE, FIELD);
            send(e, WM_SETFONT, font("Segoe UI", 20) as usize, 1);
            ctl(h, "LISTBOX", "", WS_TABSTOP | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_HSCROLL, WS_EX_CLIENTEDGE, HISTORY);
            let b = ctl(h, "EDIT", "", (ES_MULTILINE | ES_READONLY) as u32, 0, BASES);
            send(b, WM_SETFONT, font("Consolas", 11) as usize, 1);
            for (i, k) in BASE.iter().chain(&MEMORY).enumerate() {
                let b = ctl(h, "BUTTON", k, WS_TABSTOP, 0, KEY0 + i);
                set_kind(b, if *k == "=" { KIND_ACCENT } else if i >= BASE.len() { KIND_FLAT } else { 0 });
            }
            store(Num::default());
            for i in 0..12 { ctl(h, "BUTTON", "", WS_TABSTOP, 0, EXTRA0 + i); }
            ctl(h, "BUTTON", "DEG", WS_TABSTOP, 0, ANGLE);
            let cat = ctl(h, "COMBOBOX", "", WS_TABSTOP | CBS_DROPDOWNLIST as u32, 0, CAT);
            for (name, _) in categories() {
                send(cat, CB_ADDSTRING, 0, w(name).as_ptr() as isize);
            }
            send(cat, CB_SETCURSEL, 0, 0);
            for id in [FROM, TO] {
                ctl(h, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, 0, id);
            }
            let r = ctl(h, "EDIT", "", (ES_RIGHT | ES_READONLY) as u32, WS_EX_CLIENTEDGE, RESULT);
            send(r, WM_SETFONT, font("Segoe UI", 20) as usize, 1);
            fill_units();
            menu(h, &[(tr!("wintools.mode"), &[(10, tr!("wintools.standard_ctrl_1")), (11, tr!("wintools.scientific_ctrl_2")), (12, tr!("wintools.programmer_ctrl_3")), (13, tr!("wintools.converter_ctrl_4"))]),
                (tr!("wintools.history"), &[
                    (history::COPY, tr!("wintools.copy_result")),
                    (history::CLEAR, tr!("wintools.clear_history"))])]);
        }
        WM_SIZE => layout(h),
        WM_SETFOCUS => unsafe { SetFocus(item(FIELD)); },
        WM_CONTEXTMENU if wp as HWND == item(HISTORY) => history::menu(h, lp),
        WM_COMMAND => {
            let (id, code) = (wp & 0xffff, (wp >> 16) as u32);
            match id {
                FIELD if code == EN_CHANGE => {
                    // typed or pasted letters vanish, the caret stays where it was
                    let s = text(item(FIELD));
                    if let Some(new) = RESULT_SHOWN.take().and_then(|r| super::after_result(&r, &s)) {
                        put(&new);
                        return 0;
                    }
                    let good = clean(&s, MODE.get());
                    if good != s {
                        let mut end = 0u32;
                        send(item(FIELD), EM_GETSEL, 0, &mut end as *mut u32 as isize);
                        let at = (end as usize).saturating_sub(s.encode_utf16().count().saturating_sub(good.encode_utf16().count()));
                        set_text(item(FIELD), &good);
                        send(item(FIELD), EM_SETSEL, at, at as isize);
                    }
                    update();
                }
                CAT if code == CBN_SELCHANGE => {
                    fill_units();
                    update();
                }
                FROM | TO if code == CBN_SELCHANGE => update(),
                HISTORY if code == LBN_DBLCLK => history::take(),
                8 if unsafe { GetFocus() } == item(HISTORY) => history::take(),
                8 => equals(h),
                9 => put(""),
                10 => set_mode(h, Mode::Standard),
                11 => set_mode(h, Mode::Scientific),
                12 => set_mode(h, Mode::Programmer),
                13 => set_mode(h, Mode::Converter),
                history::COPY => {
                    if let Some(r) = history::chosen() {
                        copy_text(h, &r);
                    }
                }
                history::CLEAR => history::clear(),
                ANGLE if code == BN_CLICKED => {
                    RADIANS.set(!RADIANS.get());
                    set_text(item(ANGLE), if RADIANS.get() { "RAD" } else { "DEG" });
                    unsafe { SetFocus(item(FIELD)) };
                }
                i if i >= KEY0 && code == BN_CLICKED => {
                    let key = if i >= EXTRA0 {
                        if MODE.get() == Mode::Programmer { PROG[i - EXTRA0] } else { SCI[i - EXTRA0] }
                    } else {
                        BASE.iter().chain(&MEMORY).nth(i - KEY0).copied().unwrap_or("")
                    };
                    press(h, key);
                    unsafe { SetFocus(item(FIELD)) };
                }
                _ => {}
            }
        }
        WM_DESTROY => {
            super::last::keep(MODE.get());
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_taken_from_the_history_replaces_the_one_on_display() {
        let h = window("wr-calc-history-test", "", 560, 500, proc, MAIN, 0);
        put("3*5");
        equals(h);
        assert_eq!(text(item(FIELD)), "15");
        history::add("75*2 = 150", "150");
        history::take();
        assert_eq!(text(item(FIELD)), "150");
        put("3*5");
        equals(h);
        set_text(item(FIELD), "157"); // a 7 typed after the result starts a new sum
        assert_eq!(text(item(FIELD)), "7");
        unsafe { DestroyWindow(h) };
    }
}
