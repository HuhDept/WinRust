//! The top bar's picture: its glass, the logo, the app's name and menus, the dock's right group, and a maximized app's
//! window buttons.

use super::*;

pub(super) unsafe fn paint(hwnd: HWND) {
    as_group(|| {
        let (hot, hv, press) = STATE.with_borrow_mut(|s| (s.hot, std::mem::take(&mut s.hv), s.press));
        // the main dock's hover and fades make room for this bar's
        let main = (HOT.replace(hot), HV.replace(hv), PRESS.replace(press), BUSY.replace(false));
        second::glass_bar(hwnd, false, |dc, cr, fonts| content(dc, cr, fonts));
        if BUSY.get() {
            winrust_common::frames::next(hwnd, FRAME_TIMER);
        } else {
            KillTimer(hwnd, FRAME_TIMER);
        }
        HOT.set(main.0);
        let hv = HV.replace(main.1);
        PRESS.set(main.2);
        BUSY.set(main.3);
        STATE.with_borrow_mut(|s| s.hv = hv);
    });
}

pub(super) unsafe fn content(dc: HDC, cr: RECT, fonts: [HFONT; 4]) {
    winrust_common::dwrite::begin_text_frame(dc, cr.right, cr.bottom);
    let line = sc(1).max(1); // the lower edge, set off from a window under it
    mac::wash(dc, RECT { top: cr.bottom - line, ..cr }, 0.16, 0);
    let l = layout(cr.right);
    let air = sc(3);
    let logo = left::logo();
    mac::wash(dc, RECT { left: logo.0, top: air, right: logo.1, bottom: cr.bottom - air }, crate::hv(LOGO, HOT.get() == LOGO) * 0.1 + press_t(LOGO) * 0.07, sc(8));
    mac::start_mark(dc, (logo.0 + logo.1) as f32 / 2.0, cr.bottom as f32 / 2.0, sc(13) as f32, pal().text, 0.95);
    SelectObject(dc, fonts[3]);
    unread::paint(dc, cr, air);
    let from = clock_place::left_end() + unread::width();
    speed::name_ends(title::paint_left(dc, cr, &left::app_in_front(), (from, speed::name_limit(&l)), fonts, air));
    speed::paint(dc, cr, &l, fonts[1], air);
    mac::right_group(dc, cr, &l, fonts, air);
    title::paint_buttons(dc, cr, fonts, air);
    winrust_common::dwrite::finish_text_frame();
}
