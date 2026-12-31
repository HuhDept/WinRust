//! Optional flat app buttons. The hit slots, Start, Search and notification area stay unchanged.
use super::*;
use crate::workarea::Edge;

pub(crate) fn enabled() -> bool {
    opt(Opt::Win10Buttons) != 0 && !mac() && !win7() && style() != i18n::style::Style::Win98
        && !winrust_common::style::caelestia()
}

// COLORREF (BGR). Use dark text on the yellow attention background in both themes.
const AMBER: u32 = 0x00bfff;
pub(crate) const INK: u32 = 0x181818;

fn rects(slot: RECT, client: RECT, edge: Edge, px: i32) -> (RECT, RECT) {
    let button = if edge.is_vert() {
        RECT { left: client.left, right: client.right, ..slot }
    } else {
        RECT { top: client.top, bottom: client.bottom, ..slot }
    };
    let mut line = button;
    if edge.is_vert() {
        let pad = px.min(((button.bottom - button.top - 1) / 2).max(0));
        line.top += pad;
        line.bottom -= pad;
    } else {
        let pad = px.min(((button.right - button.left - 1) / 2).max(0));
        line.left += pad;
        line.right -= pad;
    }
    match edge {
        Edge::Top => line.bottom = (button.top + px).min(button.bottom),
        Edge::Bottom => line.top = (button.bottom - px).max(button.top),
        Edge::Left => line.right = (button.left + px).min(button.right),
        Edge::Right => line.left = (button.right - px).max(button.left),
    }
    (button, line)
}

pub(crate) unsafe fn draw(dc: HDC, slot: RECT, client: RECT, edge: Edge, wins: &[HWND], (hot, active, attention): (bool, bool, bool)) {
    let (button, line) = rects(slot, client, edge, sc(2).max(1));
    if attention {
        fill(dc, button, AMBER, 0);
    } else if active || hot {
        let amount = if active && hot { 0.28 } else if active { 0.20 } else { 0.12 };
        fill(dc, button, mix(pal().bg, pal().text, amount), 0);
    }
    // Dot, Wide and None are explicit overrides. Only the default pill becomes an edge line.
    if !wins.is_empty() && opt(Opt::IndicatorStyle) == 0 {
        let color = super::icons::mark_color(wins).unwrap_or(pal().accent);
        fill(dc, line, if active { color } else { mix(pal().bg, color, 0.80) }, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_line_meets_each_outer_edge_and_stays_in_its_slot() {
        let client = RECT { left: 0, top: 0, right: 84, bottom: 84 };
        let slot = RECT { left: 10, top: 15, right: 74, bottom: 69 };
        for (edge, expected) in [
            (Edge::Top, [14, 0, 70, 4]), (Edge::Bottom, [14, 80, 70, 84]),
            (Edge::Left, [0, 19, 4, 65]), (Edge::Right, [80, 19, 84, 65]),
        ] {
            let (b, l) = rects(slot, client, edge, 4);
            assert_eq!([l.left, l.top, l.right, l.bottom], expected);
            assert_eq!((b.right - b.left, b.bottom - b.top), if edge.is_vert() { (84, 54) } else { (64, 84) });
        }
    }

    #[test]
    fn classic_line_fits_even_a_tiny_slot() {
        let r = RECT { left: 3, top: 4, right: 5, bottom: 5 };
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            let (_, l) = rects(r, r, edge, 4);
            assert_eq!([l.left, l.top, l.right, l.bottom], [3, 4, 5, 5]);
        }
    }
}
