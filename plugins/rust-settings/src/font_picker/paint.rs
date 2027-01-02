//! Native controls keep their names and keyboard behavior. Only the sample
//! uses the candidate family, so a decorative font cannot obscure the list.
use super::*;

pub(super) fn empty() -> &'static str {
    tr!("rust_settings.no_matching_fonts")
}

pub(super) unsafe fn labels(h: HWND) {
    unsafe {
        SetWindowTextW(h, wide(tr!("rust_settings.interface_font")).as_ptr());
        let search = tr!("rust_settings.search_installed_fonts");
        SetDlgItemTextW(h, 10, wide(search).as_ptr());
        SetDlgItemTextW(h, IDOK, wide(apply()).as_ptr());
        SetDlgItemTextW(h, IDCANCEL, wide(cancel()).as_ptr());
    }
}

pub(crate) fn apply() -> &'static str {
    tr!("rust_settings.apply")
}

pub(crate) fn cancel() -> &'static str {
    tr!("rust_settings.cancel")
}

pub(super) unsafe fn background(h: HWND, picker: &Picker) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let dpi = picker.dpi.get();
        let l = layout::bounds(dpi, picker.rows.get());
        let t = picker.theme;
        let p = |v: i32| v*dpi/96;
        let rd = |v| if t.square { 0 } else { p(v) };
        FillRect(dc, &ps.rcPaint, picker.background);
        shape(dc, l.group, t.group(), rd(diameter::GROUP));
        shape(dc, l.search, t.field(), rd(diameter::CONTROL));
        let focused = GetFocus() == winrust_common::ui::edit_field(h, SEARCH);
        if focused {
            let r = l.search;
            shape(dc, RECT { left: r.left+p(space::TIGHT), top: r.bottom-p(text_entry::UNDERLINE), right: r.right-p(space::TIGHT), ..r }, t.accent, 0);
        }
        let mut ink = Ink::new(l.search, 1.0);
        if selected(h) < 0 {
            ink.clip = l.group;
            ink.body(type_scale::BODY, empty(), l.group, t.dim, DT_CENTER);
            ink.flush(dc, l.group, dpi, &picker.fonts.get());
            ink.clip = l.search;
        }
        ink.icon(glyph_size::ACTION, "\u{E721}", RECT { right: l.search.left+p(nav::SEARCH_ICON), ..l.search }, if focused { t.accent } else { t.dim }, DT_CENTER);
        ink.flush(dc, l.search, dpi, &picker.fonts.get());
        if let Some(r) = layout::thumb(h, picker) { shape(dc, r, t.track(), rd(scrollbar::WIDTH)); }
        EndPaint(h, &ps);
    }
}

pub(super) unsafe fn draw(h: HWND, picker: &Picker, item: &DRAWITEMSTRUCT) {
    let t = picker.theme;
    let (dc, r) = (item.hDC, item.rcItem);
    let dpi = picker.dpi.get();
    let p = |n: i32| n * dpi / 96;
    let rd = if t.square { 0 } else { p(diameter::CONTROL) };
    let state = item.itemState;
    let fonts = picker.fonts.get();
    unsafe {
        let saved = SaveDC(dc);
        let mut ink = Ink::new(r, 1.0);
        FillRect(dc, &r, picker.background);
        match item.CtlID as i32 {
            LIST => {
                let index = selection(h, item.itemID as usize);
                let on = state & ODS_SELECTED != 0;
                FillRect(dc, &r, picker.surface);
                if let Some(name) = picker.names.get(index as usize) {
                    if on {
                        let bg = if t.contrast { t.accent } else { mix(t.group(), t.fg, surface::NAV_SELECTION) };
                        shape(dc, RECT { top: r.top+p(1), bottom: r.bottom-p(1), ..r }, bg, rd);
                        let col = if t.contrast { t.on_accent } else { t.accent };
                        ink.icon(glyph_size::ACTION, "\u{E73E}", RECT { right: r.right-p(space::CONTROL), ..r }, col, DT_RIGHT);
                        if GetFocus() == GetDlgItem(h, LIST) {
                            shape(dc, RECT { left: r.left+p(space::SMALL), right: r.right-p(space::SMALL), top: r.bottom-p(3), bottom: r.bottom-p(1) }, col, 0);
                        }
                    }
                    let fg = if on && t.contrast { t.on_accent } else { t.fg };
                    ink.body(type_scale::BODY, name, RECT { left: r.left+p(space::CONTROL), right: r.right-p(control::ICON_SLOT), ..r }, fg, DT_LEFT);
                }
            }
            SAMPLE => {
                {
                    let name = picker.names.get(selected(h) as usize).unwrap_or(&picker.current);
                    let inner = inset(r, p(FORM_PAD));
                    let mid = (r.top+r.bottom)/2;
                    shape(dc, r, t.group(), if t.square { 0 } else { p(diameter::GROUP) });
                    for (height, weight, s, rect, color) in [
                        (type_scale::FONT_SAMPLE, type_scale::SEMIBOLD, overview::title(), RECT { bottom: mid+p(space::TIGHT), ..inner }, t.fg),
                        (type_scale::BODY.px().round() as i32, type_scale::REGULAR, "Aa  Bb  Cc   0123456789   !? & @", RECT { top: mid+p(space::TIGHT), ..inner }, t.dim),
                    ] {
                        let sample = CreateFontW(-p(height), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, wide(name).as_ptr());
                        let font = if sample.is_null() { fonts[0] } else { sample as _ };
                        let restore = SaveDC(dc);
                        text(dc, font, s, rect, color, DT_LEFT);
                        RestoreDC(dc, restore);
                        if !sample.is_null() { DeleteObject(sample); }
                    }
                }
            }
            _ => action_button(dc, item, &mut ink, &t, dpi),
        }
        ink.flush(dc, r, dpi, &fonts);
        RestoreDC(dc, saved);
    }
}

pub(crate) unsafe fn action_button(dc: HDC, item: &DRAWITEMSTRUCT, ink: &mut Ink, t: &Theme, dpi: i32) {
    let (id,r,state) = (item.CtlID as i32,item.rcItem,item.itemState);
    let p = |n: i32| n*dpi/96;
    let rd = if t.square { 0 } else { p(diameter::CONTROL) };
    unsafe {
        let disabled = state & ODS_DISABLED != 0;
        let primary = id == IDOK && !disabled;
        let bg = if primary { t.accent } else if disabled { t.group() } else { t.field() };
        let fg = if disabled { t.dim } else if primary { t.on_accent } else { t.fg };
        shape(dc, r, if state & ODS_SELECTED != 0 { mix(bg, fg, surface::OPTION_HOVER) } else { bg }, rd);
        ink.body(type_scale::BODY, if id == IDOK { apply() } else { cancel() }, r, fg, DT_CENTER);
        button_focus(item,t,dpi,fg);
    }
}
