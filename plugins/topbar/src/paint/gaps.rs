//! A layered window passes alpha-zero pixels to the window underneath.
//! Keep the full hit box of every control, including the air inside icons.
use super::*;

pub(super) fn mask(hwnd: HWND, width: i32, alpha: u8) -> Option<Vec<bool>> {
    if alpha != 1 || opt(Opt::ClickThroughGaps) == 0 || hwnd != BAR.load(Relaxed) as HWND
        || width <= 0 || vert() || dock() || i18n::style::caelestia() || i18n::style::bar_opacity() != 0
        || BAR_P.get() < 1.0 || BUTTON_DRAG.with_borrow(|d| d.is_some()) || BUSY.get() {
        return None;
    }
    let l = layout(width);
    let n = primary_n() as i32;
    if n < 1 || l.bw <= 0 || l.apps.0 <= 0 || l.apps.0 > width { return None; }

    let gear = gear_on_bar().then(|| l.gear_x + sc(GEAR_X.1));
    let (pinned, off_row) = (start_in_corner(), start_off_row());
    let apps = (1..n).map(|i| (l.btn_pos(i), l.btn_width(i)));
    Some(columns(width, &l, pinned, off_row, gear, apps))
}

fn columns(width: i32, l: &Layout, pinned: bool, off_row: bool, gear: Option<i32>, apps: impl Iterator<Item = (i32, i32)>) -> Vec<bool> {
    let mut gaps = vec![true; width as usize];
    let mut keep = |x: i32, end: i32| {
        gaps[x.clamp(0, width) as usize..end.max(x).clamp(0, width) as usize].fill(false);
    };
    // The entire right group includes widgets, tray, status, clock and Show Desktop.
    keep(l.apps.0, width);
    keep(l.wid.0, l.wid.1); // Argus can now stand to the left of the tray
    if let Some(end) = gear { keep(0, end); }
    if pinned { keep(0, l.start_x + l.bw); }
    if l.edge { keep(0, l.x0); }
    // Search can span four consecutive slots. Keep the whole navigation group.
    let slots = l.lead + i32::from(!off_row);
    if slots > 0 { keep(l.x0, l.x0 + slots * (l.bw + l.gap) - l.gap); }
    for (x, w) in apps { keep(x, x + w); }
    gaps
}

pub(super) fn apply(px: &mut [u32], gaps: &[bool], top: bool, edge_rows: usize) {
    // The screen-edge reveal strip must intercept clicks and window resize drags.
    let height = px.len() / gaps.len();
    let interior = height.saturating_sub(edge_rows);
    let first = if top { height - interior } else { 0 };
    for row in px.chunks_exact_mut(gaps.len()).skip(first).take(interior) {
        for (pixel, &gap) in row.iter_mut().zip(gaps) {
            // Only the opacity floor is removed. A painted foreground stays intact.
            if gap && *pixel >> 24 == 1 { *pixel = 0; }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_controls_and_tray_including_blank_parts_of_buttons() {
        let l = Layout {
            gear_x: 1, start_x: 2, x0: 12, bw: 4, gap: 1, lead: 1, apps: (36, 40),
            power: (0, 0), sys: (0, 0), wid: (0, 0), clock: (0, 0), showdesk_x: 0,
            btn_x: vec![], btn_w: vec![], edge: false,
        };
        let mask = columns(40, &l, true, true, Some(9), [(17, 4), (22, 9)].into_iter());
        for (x, &gap) in mask.iter().enumerate() {
            assert_eq!(gap, matches!(x, 9..=11 | 16 | 21 | 31..=35), "x={x}");
        }
        let centered = columns(40, &l, false, false, None, std::iter::empty());
        assert!(centered[..12].iter().all(|&gap| gap));
        assert!(centered[12..21].iter().all(|&gap| !gap));
        assert!(centered[36..].iter().all(|&gap| !gap));
        let hidden = columns(40, &l, false, true, None, std::iter::empty()); // no Start button: only Search keeps its slot
        assert!((0..36).all(|x| hidden[x] != (12..16).contains(&x)));
        let compact = Layout { wid: (29, 40), ..l };
        let mask = columns(40, &compact, false, false, None, std::iter::empty());
        assert!(mask[21..29].iter().all(|&gap| gap));
        assert!(mask[29..].iter().all(|&gap| !gap));
    }

    #[test]
    fn reveal_strip_keeps_hits_at_either_edge() {
        let bg = 1 << 24;
        for top in [false, true] {
            for strip in [1, 4, 6, 12] {
                let mut px = [bg; 16];
                apply(&mut px, &[true, false], top, strip);
                for (y, row) in px.chunks_exact(2).enumerate() {
                    let from_edge = if top { y } else { 7 - y };
                    assert_eq!(row, [if from_edge < strip { bg } else { 0 }, bg]);
                }
            }
        }
    }

    #[test]
    fn only_background_in_gaps_loses_its_hit_target() {
        let bg = composite_pixel(0x123456, 0x123456, 1);
        let ink = composite_pixel(0x123456, 0xffffff, 1);
        let mut px = [bg, bg, ink, bg, bg, bg];
        apply(&mut px, &[false, true, true], false, 0);
        assert_eq!(px, [bg, 0, ink, bg, 0, 0]);
        assert_eq!(bg >> 24, 1);
    }
}
