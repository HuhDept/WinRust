//! A quick settings tile like Windows 11's (`Opt::QuickWin11`): the button is the switch, its name stands under it.

#![allow(unsafe_op_in_unsafe_fn)]

use super::*;

/// Tile `i` at `(l, t)`: `face` = its glyph, name and state; `q` = the Wi-Fi signal; `fonts` = glyphs, small glyphs, the name.
pub(super) unsafe fn tile(dc: HDC, i: usize, (l, t): (i32, i32), face: (&str, &str, &str), on: bool, q: i32, lifted: bool, [f_glyph, f_gs, f_small]: [HFONT; 3]) {
    let (card, over) = (card(), OVER.get());
    let g = |a: Act, rc: RECT, from: u32, to: u32, rad: i32| glow(dc, rc.top * 4096 + rc.left + 1_000_000, over == Some(a), rc, from, to, rad);
    let (glyph, label, state) = face;
    let btn = win11::button(l, t);
    if lifted {
        winrust_common::dwrite::flush_text_frame();
        // lifted off the grid: a soft shadow under it
        fill(dc, RECT { left: btn.left - sc(2), top: btn.top + sc(4), right: btn.right + sc(2), bottom: btn.bottom + sc(6) }, mix(pal().bg, 0, if style().light() { 0.12 } else { 0.5 }), sc(12));
    }
    let (base, ink) = if on { (pal().accent, on_accent()) } else { (card, pal().text) };
    panel(dc, btn, base, if on { base } else { edge(card) }, sc(10));
    g(Act::Tile(i as u8), inset(btn, 1), base, mix(base, ink, 0.08), sc(8));
    let arrow = more(i as u8);
    let icon = win11::icon(l, t, arrow.is_some());
    if !crate::status::themes::tile(dc, i, q, icon, ink) {
        if i == 0 {
            // the same arcs as the bar: lit by the signal, a cross when not connected
            wifi_glyph(dc, (icon.left + icon.right) / 2, (icon.top + icon.bottom) / 2 - sc(1), sc(16), if q >= 0 { arcs_lit(q) } else { 0 }, ink, mix(ink, base, 0.55), if q < 0 { 1 } else { 0 });
        } else {
            SelectObject(dc, f_glyph);
            text(dc, glyph, icon, ink, DT_CENTER);
        }
    }
    if let Some(m) = arrow {
        // the right part of the button opens the list, behind a thin line
        let mr = win11::more(l, t);
        fill(dc, RECT { left: mr.left, top: mr.top + sc(1), right: mr.left + sc(1).max(1), bottom: mr.bottom - sc(1) }, mix(base, ink, 0.15), 0);
        if over == Some(m) {
            g(m, inset(mr, sc(3)), base, mix(base, ink, 0.12), sc(8));
        }
        SelectObject(dc, f_gs);
        crate::status::themes::control(dc, "\u{E76C}", mr, ink, DT_CENTER);
    }
    if let Some((qr, qa)) = vpn_quit_rect(i as u8).filter(|_| !lifted) {
        if over == Some(qa) {
            g(qa, qr, base, mix(base, ink, 0.12), sc(20));
        }
        SelectObject(dc, f_gs);
        crate::status::themes::control(dc, "\u{E711}", qr, if over == Some(qa) { ink } else { mix(ink, base, 0.45) }, DT_CENTER);
    }
    // On two lines when it needs them. On and off are the button's colour; Wi-Fi says which network it is on instead, and a
    // VPN that it is connecting.
    let name = if !state.is_empty() && ((i == 0 && on) || (i == 9 && crate::quick::vpn_connecting())) { state } else { label };
    SelectObject(dc, f_small);
    winrust_common::dwrite::draw_text(dc, name, win11::name(l, t), pal().text, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS);
}
