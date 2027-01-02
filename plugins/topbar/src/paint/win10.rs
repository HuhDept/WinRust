//! Optional flat app buttons. The hit slots, Start, Search and notification area stay unchanged.
use super::*;
use crate::workarea::Edge;

pub(crate) fn enabled() -> bool {
    opt(Opt::Win10Buttons) != 0 && !mac() && !win7()
        && i18n::style::resolved_bar().bar_surface != i18n::style::BarSurfaceKind::Win98Bevel
        && !caelestia_bar()
}

// COLORREF (BGR). Windows 10 at 175% uses a muted orange tile and a brighter four-pixel edge.
// Sampled dark tiles ranged from RGB A65F26 to AA6329 over the translucent taskbar.
const TILE: u32 = 0x2861a8;
const EDGE: u32 = 0x0072ff;
pub(crate) const INK: u32 = 0xffffff;

thread_local! {
    static STARTS: RefCell<HashMap<HWND, u64>> = RefCell::new(HashMap::new());
}

// HSHELL_FLASH arrives when the first highlight starts. Two off phases later it stays on.
fn pulse(elapsed: u64) -> (bool, Option<u32>) {
    if elapsed >= 2000 { return (true, None); }
    ((elapsed / 500).is_multiple_of(2), Some((500 - elapsed % 500) as u32))
}

/// Repeated shell events must neither restart an alert nor make another button blink again.
pub(crate) fn sync_pulses(now: u64, blinking: bool) -> Option<u32> {
    STARTS.with_borrow_mut(|starts| {
        if !blinking { starts.clear(); return None; }
        FLASH.with_borrow(|f| {
            starts.retain(|w, _| f.contains(w));
            for &w in f { starts.entry(w).or_insert(now); }
        });
        starts.values().filter_map(|&t| pulse(now.saturating_sub(t)).1).min()
    })
}

pub(crate) unsafe fn attention(wins: &[HWND]) -> bool {
    if wins.is_empty() || !flash_phase() { return false; }
    if !enabled() || attention_mode() != crate::attention::Mode::Blink { return flashing_in(wins); }
    let now = now_ms();
    STARTS.with_borrow(|starts| flashing_where(wins, |w| {
        starts.get(&w).is_none_or(|&start| pulse(now.saturating_sub(start)).0)
    }))
}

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
    // The native two-DIP stripe rounds to four physical pixels at 175%, unlike sc's truncation.
    let px = ((2.0 * display_scale()).round() as i32).max(1);
    let (button, line) = rects(slot, client, edge, px);
    if attention {
        fill(dc, button, TILE, 0);
    } else if active || hot {
        let amount = if active && hot { 0.28 } else if active { 0.20 } else { 0.12 };
        fill(dc, button, mix(pal().bg, pal().text, amount), 0);
    }
    // Dot, Wide and None are explicit overrides. Only the default pill becomes an edge line.
    if !wins.is_empty() && opt(Opt::IndicatorStyle) == 0 {
        if attention {
            let stripe = if edge.is_vert() { RECT { top: button.top, bottom: button.bottom, ..line } }
                else { RECT { left: button.left, right: button.right, ..line } };
            fill(dc, stripe, EDGE, 0);
            return;
        }
        let color = super::icons::mark_color(wins).unwrap_or(pal().accent);
        fill(dc, line, if active { color } else { mix(pal().bg, color, 0.80) }, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blink_settles_on_the_third_highlight_and_stops_the_timer() {
        for (ms, lit, delay) in [
            (0, true, Some(500)), (499, true, Some(1)), (500, false, Some(500)),
            (1000, true, Some(500)), (1500, false, Some(500)), (1999, false, Some(1)),
            (2000, true, None), (8000, true, None),
        ] {
            assert_eq!(pulse(ms), (lit, delay));
        }
    }

    #[test]
    fn repeated_flashes_keep_independent_clocks_and_activation_releases_them() {
        let old = FLASH.replace(vec![10 as HWND]);
        assert_eq!(sync_pulses(10, true), Some(500));
        assert_eq!(sync_pulses(410, true), Some(100));
        FLASH.set(vec![10 as HWND, 20 as HWND]);
        assert_eq!(sync_pulses(2010, true), Some(500));
        assert_eq!(sync_pulses(4010, true), None);
        FLASH.set(vec![20 as HWND]);
        assert_eq!(sync_pulses(4500, true), None);
        STARTS.with_borrow(|s| assert_eq!(s.len(), 1));
        assert_eq!(sync_pulses(4600, false), None);
        STARTS.with_borrow(|s| assert!(s.is_empty()));
        FLASH.set(old);
    }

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
