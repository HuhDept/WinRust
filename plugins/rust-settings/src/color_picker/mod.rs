//! One picker for personalization and solid wallpaper. No changes before Apply.
use crate::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
use winrust_common::ui::{self, tokens::dialog as size};
mod color;
mod paint;
use color::{Hsv, parse_hex};

struct Picker {
    t: Theme,
    bg: HBRUSH,
    field: HBRUSH,
    dpi: Cell<i32>,
    fonts: Cell<[isize; 7]>,
    hsv: Cell<Hsv>,
    updating: Cell<bool>,
    invalid: Cell<i32>,
    drag: Cell<Option<bool>>,
}

pub(crate) fn pick_color(owner: HWND, start: u32) -> Option<u32> {
    let t = theme();
    unsafe {
        let picker = Picker {
            t, bg: CreateSolidBrush(t.bg), field: CreateSolidBrush(t.field()),
            dpi: Cell::new(96), fonts: Cell::default(), hsv: Cell::new(Hsv::from_color(start,0.0)),
            updating: Cell::default(), invalid: Cell::default(), drag: Cell::default(),
        };
        let id = DialogBoxParamW(GetModuleHandleW(null()), 203 as _, owner, Some(proc), (&raw const picker) as isize);
        DeleteObject(picker.bg);
        DeleteObject(picker.field);
        for f in picker.fonts.take() { if f != 0 { DeleteObject(f as _); } }
        (id == IDOK as isize).then(|| picker.hsv.get().color())
    }
}

fn title() -> &'static str {
    tr!("rust_settings.choose_a_color")
}

unsafe fn sync(h: HWND, picker: &Picker, skip: i32) {
    let c = picker.hsv.get().color();
    picker.updating.set(true);
    unsafe {
        let [r,g,b,_] = c.to_le_bytes();
        let values = [format!("#{r:02X}{g:02X}{b:02X}"),r.to_string(),g.to_string(),b.to_string()];
        for (id,value) in (10..=13).zip(values) {
            if id != skip { SetDlgItemTextW(h,id,wide(&value).as_ptr()); }
        }
        picker.updating.set(false);
        picker.invalid.set(0);
        EnableWindow(GetDlgItem(h, IDOK),1);
        InvalidateRect(h,null(),0);
    }
}

unsafe fn changed(h: HWND, picker: &Picker, id: i32) {
    if picker.updating.get() { return; }
    unsafe {
        let value = |id| edit_text(GetDlgItem(h,id) as isize);
        let color = if id == 10 { parse_hex(&value(id)) } else {
            let mut channels = [0u8; 4];
            for i in 11..=13 {
                let Ok(n) = value(i).parse::<u8>() else {
                    picker.invalid.set(i);
                    EnableWindow(GetDlgItem(h,IDOK),0);
                    InvalidateRect(h,null(),0);
                    return;
                };
                channels[(i-11) as usize] = n;
            }
            Some(u32::from_le_bytes(channels))
        };
        if let Some(c) = color {
            picker.hsv.set(Hsv::from_color(c,picker.hsv.get().hue));
            sync(h,picker,id);
        } else {
            picker.invalid.set(id);
            EnableWindow(GetDlgItem(h,IDOK),0);
            InvalidateRect(h,null(),0);
        }
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG { SetWindowLongPtrW(h,GWLP_USERDATA,lp); }
        let Some(p) = (GetWindowLongPtrW(h,GWLP_USERDATA) as *const Picker).as_ref() else { return 0 };
        match msg {
            WM_INITDIALOG => {
                winrust_common::style::set_dark_title_bar(h,!p.t.light);
                SetWindowTextW(h,wide(title()).as_ptr());
                let edge = frame_color(&p.t);
                windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(h,34,(&raw const edge).cast(),4);
                SetDlgItemTextW(h,IDOK,wide(font_picker::apply()).as_ptr());
                SetDlgItemTextW(h,IDCANCEL,wide(font_picker::cancel()).as_ptr());
                paint::place(h,p,None);
                for id in 10..=13 { SendDlgItemMessageW(h,id,EM_LIMITTEXT,if id == 10 { 7 } else { 3 },0); }
                sync(h,p,0);
                SetFocus(GetDlgItem(h,10));
                SendDlgItemMessageW(h,10,EM_SETSEL,0,-1);
                return 0;
            }
            WM_DPICHANGED if lp != 0 => paint::place(h,p,Some((&*(lp as *const RECT),(wp&0xffff) as i32))),
            WM_COMMAND => match ((wp&0xffff) as i32,(wp>>16) as u32) {
                (id @ 10..=13, EN_CHANGE) => changed(h,p,id),
                (10..=13, EN_SETFOCUS | EN_KILLFOCUS) => { InvalidateRect(h,null(),0); }
                (IDOK,_) if p.invalid.get() == 0 => { EndDialog(h,IDOK as isize); }
                (IDCANCEL,_) => { EndDialog(h,0); }
                _ => return 0,
            },
            WM_CLOSE => { EndDialog(h,0); }
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED => paint::pointer(h,p,msg,lp),
            WM_CTLCOLORDLG => return p.bg as _,
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                let edit = msg == WM_CTLCOLOREDIT;
                SetTextColor(wp as _,if edit { p.t.fg } else { p.t.dim });
                SetBkColor(wp as _,if edit { p.t.field() } else { p.t.bg });
                return if edit { p.field } else { p.bg } as _;
            }
            WM_PAINT => paint::background(h,p),
            WM_DRAWITEM if lp != 0 => {
                let item = &*(lp as *const DRAWITEMSTRUCT);
                let mut ink = Ink::new(item.rcItem,1.0);
                FillRect(item.hDC,&item.rcItem,p.bg);
                font_picker::action_button(item.hDC,item,&mut ink,&p.t,p.dpi.get());
                ink.flush(item.hDC,item.rcItem,p.dpi.get(),&p.fonts.get());
            }
            _ => return 0,
        }
        1
    }
}
