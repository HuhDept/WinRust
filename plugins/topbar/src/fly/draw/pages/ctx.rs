#![allow(unsafe_op_in_unsafe_fn)]

use super::*;

/// The right-click menu of the Wi-Fi panel and the volume mixer, over everything else on it. `g`: the panel's highlight.
pub(in crate::fly::draw) unsafe fn paint_ctx(dc: HDC, [f_txt, f_icon]: [HFONT; 2], card: u32, g: &dyn Fn(Act, RECT, u32, u32, i32)) {
    // the right-click menu unfolds downward from where it was opened (drawn whole with animation effects off)
    if let Some((ssid, ag, mx, my, t0)) = CTX.with_borrow(|c| c.clone()) {
        let items = ctx_items(&ssid, &ag);
        let t = if winrust_common::motion::enabled() { ease((now_ms().saturating_sub(t0) as f32 / 150.0).min(1.0)) } else { 1.0 };
        if t < 1.0 {
            BUSY.set(true);
        }
        winrust_common::dwrite::flush_text_frame();
        let full = sc(12 + CTX_ROW * items.len() as i32);
        let mr = RECT { left: mx, top: my, right: mx + sc(ctx_w(&items)), bottom: my + (full as f32 * (0.4 + 0.6 * t)) as i32 };
        fill(dc, RECT { left: mr.left - 1, top: mr.top + sc(2), right: mr.right + 1, bottom: mr.bottom + sc(4) }, mix(pal().bg, 0, if style().light() { 0.12 } else { 0.5 }), sc(14));
        surface(dc, mr, card, sc(12));
        for ((ir, a), (label, what)) in ctx_rects().iter().zip(&items) {
            if ir.bottom > mr.bottom - sc(4) {
                break; // still unfolding
            }
            g(*a, *ir, card, if *what == 2 { mix(card, BAD, 0.12) } else { mix(card, pal().text, 0.06) }, sc(8));
            let icon = crate::fly::mixer::context::glyph(*what);
            if let Some(icon) = icon {
                SelectObject(dc, f_icon);
                crate::status::themes::control(dc, icon, RECT { left: ir.left + sc(6), right: ir.left + sc(34), ..*ir }, mix(pal().dim, pal().text, 0.5), DT_CENTER);
            }
            SelectObject(dc, f_txt);
            let from = ir.left + sc(if icon.is_some() { 38 } else { 12 });
            text(dc, label, RECT { left: from, ..*ir }, if *what == 2 { BAD } else { pal().text }, DT_LEFT | DT_END_ELLIPSIS);
        }
    }
}
