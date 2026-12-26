//! The row of tabs that Win+. and Win+V share, as in Windows' own panel: emoji, kaomoji, symbols, clipboard.
//! The clipboard is a window of its own (`hist/`); it opens in the same place, so the two look like one panel.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab { Emoji, Kaomoji, Symbols, Clipboard }

pub(crate) const TABS: [Tab; 4] = [Tab::Emoji, Tab::Kaomoji, Tab::Symbols, Tab::Clipboard];

/// The tabs in a panel `w` device pixels wide.
pub(crate) fn rects(w: i32) -> [(RECT, Tab); 4] {
    let (tab, gap, top) = (sc(64), sc(8), sc(22));
    let left = (w - 4 * tab - 3 * gap) / 2;
    std::array::from_fn(|i| {
        let x = left + i as i32 * (tab + gap);
        (RECT { left: x, top, right: x + tab, bottom: top + sc(30) }, TABS[i])
    })
}

pub(crate) unsafe fn paint_tabs(dc: HDC, w: i32, active: Tab, hover: Option<Tab>) {
    let p = pal();
    let (f_icon, f_text) = (make_font(sc(16), winrust_common::style::icon_face(), 400), make_font(sc(14), ui_face(), 600));
    let old = SelectObject(dc, f_icon as _);
    for (r, tab) in rects(w) {
        if hover == Some(tab) { fill(dc, r, p.hover, sc(6)); }
        let (font, face) = match tab {
            Tab::Emoji => (f_icon, "\u{E76E}"),
            Tab::Kaomoji => (f_text, ";-)"),
            Tab::Symbols => (f_text, "Ω"),
            Tab::Clipboard => (f_icon, "\u{E77F}"),
        };
        SelectObject(dc, font as _);
        text(dc, face, RECT { bottom: r.bottom - sc(2), ..r }, if tab == active { p.text } else { p.dim }, DT_CENTER);
        if tab == active {
            let mid = (r.left + r.right) / 2;
            fill(dc, RECT { left: mid - sc(10), top: r.bottom - sc(3), right: mid + sc(10), bottom: r.bottom }, p.accent, sc(3));
        }
    }
    winrust_common::dwrite::flush_text_frame(); // before the fonts are gone
    SelectObject(dc, old);
    DeleteObject(f_icon as _);
    DeleteObject(f_text as _);
}

#[cfg(test)]
#[test]
fn the_tabs_stand_side_by_side_inside_the_panel() {
    let r = rects(sc(W_DP));
    assert!(r[0].0.left >= 0 && r[3].0.right <= sc(W_DP) && r.windows(2).all(|p| p[0].0.right <= p[1].0.left));
    assert_eq!(r.map(|t| t.1), TABS);
}
