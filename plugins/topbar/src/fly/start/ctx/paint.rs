//! Drawing the menu of an app in Start.
use super::*;
use crate::fly::draw::{frost, mac_menu_drop, mac_menu_head, mac_menu_row};

/// Draws the menu over Start's finished picture (`bits`: `w` x `h`), blurred under it. `fonts`: names, small, symbols.
/// It comes out of the pointer and goes back there (liquid/pop).
pub(in crate::fly) unsafe fn paint(dc: HDC, bits: *mut u32, (w, h): (i32, i32), [f_txt, f_small, f_glyph]: [HFONT; 3]) {
    use crate::liquid::pop;
    let open = super::with(|m| {
        let at = super::rows(m).0;
        let (x, y) = (m.from.0.clamp(at.left, at.right), m.from.1.clamp(at.top, at.bottom));
        let d = sc(5);
        pop::Pane { at, from: RECT { left: x - d, top: y - d, right: x + d, bottom: y + d }, corner: sc(12) }
    });
    if pop::step_inner(super::POP, open).is_none() {
        return;
    }
    let busy = pop::draw_inner(super::POP, bits, (w, h), || _ = super::with(|m| {
        let (pane, rows) = super::rows(m);
        frost(bits, w, h, pane, sc(12));
        let on = rows.iter().find(|(_, i)| OVER.get() == Some(Act::Ctx(*i as u8))).map(|(rc, i)| (*rc, &m.items[*i].0));
        mac_menu_drop(dc, drops::Mark::Pane, on);
        winrust_common::dwrite::begin_text_frame(dc, w, h);
        for (rc, i) in &rows {
            let it = &m.items[*i].0;
            if it.head {
                mac_menu_head(dc, *rc, it, f_small);
            } else {
                mac_menu_row(dc, *rc, it, OVER.get() == Some(Act::Ctx(*i as u8)), 0, true, [f_txt, f_small, f_glyph]);
            }
        }
        winrust_common::dwrite::finish_text_frame();
    }));
    if busy {
        BUSY.set(true);
    }
}
