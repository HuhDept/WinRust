//! Drawing the menu of an app in Start.
use super::*;
use crate::fly::draw::{frost, mac_menu_head, mac_menu_row};

/// Draws the menu over Start's finished picture (`bits`: `w` x `h`), blurred under it. `fonts`: names, small, symbols.
pub(in crate::fly) unsafe fn paint(dc: HDC, bits: *mut u32, (w, h): (i32, i32), [f_txt, f_small, f_glyph]: [HFONT; 3]) {
    super::with(|m| {
        let (mut pane, rows) = super::rows(m);
        // it unfolds from the pointer (whole at once with animation effects off)
        let t = if winrust_common::motion::enabled() { ease((now_ms().saturating_sub(m.t0) as f32 / 140.0).min(1.0)) } else { 1.0 };
        if t < 1.0 {
            BUSY.set(true);
        }
        let whole = pane.bottom;
        pane.bottom = pane.top + ((whole - pane.top) as f32 * (0.55 + 0.45 * t)) as i32;
        frost(bits, w, h, pane, sc(12));
        winrust_common::dwrite::begin_text_frame(dc, w, h);
        for (rc, i) in rows.iter().filter(|(rc, _)| rc.bottom <= pane.bottom) {
            let it = &m.items[*i].0;
            if it.head {
                mac_menu_head(dc, *rc, it, f_small);
            } else {
                mac_menu_row(dc, *rc, it, OVER.get() == Some(Act::Ctx(*i as u8)), 0, true, [f_txt, f_small, f_glyph]);
            }
        }
        winrust_common::dwrite::finish_text_frame();
    });
}
