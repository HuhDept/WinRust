//! How it looks: the app's name and its menus behind the logo, the three window buttons in the far corner.

use super::*;

const BUTTON: i32 = 40; // logical px
const BUTTONS: [(i32, &str); 3] = [(MIN, "\u{E921}"), (RESTORE, "\u{E923}"), (CLOSE, "\u{E8BB}")];

/// The px the bar's right group leaves free for the window buttons.
pub(crate) fn room() -> i32 {
    if part() == Part::Group && shown() { sc(BUTTON) * 3 } else { 0 }
}

/// The window button at `x` of a bar `width` px wide; the last one reaches into the screen's corner.
pub(super) fn button_at(x: i32, width: i32) -> Option<i32> {
    let from = width - sc(BUTTON) * 3;
    (shown() && x >= from).then(|| BUTTONS[((x - from) / sc(BUTTON)).clamp(0, 2) as usize].0)
}

unsafe fn wash(dc: HDC, h: i32, left: i32, right: i32, bottom: i32, air: i32) {
    mac::wash(dc, RECT { left, top: air, right, bottom: bottom - air }, crate::hv(h, HOT.get() == h) * 0.1 + press_t(h) * 0.07, sc(8));
}

/// The name `app` from `from` on, then the menus as far as there is room before `limit`. Gives where it ends.
pub(in crate::menubar) unsafe fn paint_left(dc: HDC, cr: RECT, app: &str, (from, limit): (i32, i32), fonts: [HFONT; 4], air: i32) -> i32 {
    let mut spots = Vec::new();
    let mut x = from;
    let mut put = |h: i32, name: &str, font: HFONT, most: i32| {
        SelectObject(dc, font);
        let wide = winrust_common::dwrite::measure_text(dc, name, 0, DT_SINGLELINE | DT_NOPREFIX).0.min(most) + sc(1);
        let right = x + wide + sc(16);
        if h != NAME && right > limit {
            return false;
        }
        let right = right.min(limit);
        wash(dc, h, x, right, cr.bottom, air);
        text(dc, name, RECT { left: x + sc(8), right: right - sc(7), ..cr }, pal().text, DT_LEFT);
        spots.push((h, x, right));
        x = right;
        true
    };
    put(NAME, app, fonts[3], sc(360));
    SHOWN.with_borrow(|s| {
        for (i, m) in (0..).zip(&s.menus) {
            if !put(MENU - i, &m.name, fonts[1], sc(200)) { break; }
        }
    });
    SPOTS.set(spots);
    x - sc(8)
}

/// Minimize, restore, close: the last one red under the pointer, as everywhere in Windows.
pub(in crate::menubar) unsafe fn paint_buttons(dc: HDC, cr: RECT, fonts: [HFONT; 4], air: i32) {
    if !shown() {
        return;
    }
    let from = cr.right - sc(BUTTON) * 3;
    for (i, (h, glyph)) in (0..).zip(BUTTONS) {
        let (left, right) = (from + i * sc(BUTTON), from + (i + 1) * sc(BUTTON));
        let hot = HOT.get() == h;
        let (l, r) = (left + sc(3), right - sc(3));
        if h == CLOSE && hot {
            liquid::fill(dc, l as f32, air as f32, (r - l) as f32, (cr.bottom - 2 * air) as f32, sc(8) as f32, rgb(196, 43, 28), 0.9);
        } else {
            wash(dc, h, l, r, cr.bottom, air);
        }
        glyph_in(dc, glyph, RECT { left, right, ..cr }, if h == CLOSE && hot { rgb(255, 255, 255) } else { pal().text }, fonts[2]);
    }
}

/// The caption symbols are drawn smaller than the bar's others, as in a title bar.
unsafe fn glyph_in(dc: HDC, s: &str, r: RECT, c: u32, fallback: HFONT) {
    thread_local! { static SMALL: Cell<(i32, HFONT)> = const { Cell::new((0, null_mut())) }; }
    let px = sc(10);
    if SMALL.get().0 != px {
        if !SMALL.get().1.is_null() { DeleteObject(SMALL.get().1); }
        SMALL.set((px, CreateFontW(-px, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::icon_face()).as_ptr())));
    }
    let f = SMALL.get().1;
    SelectObject(dc, if f.is_null() { fallback } else { f });
    text(dc, s, r, c, DT_CENTER);
}
