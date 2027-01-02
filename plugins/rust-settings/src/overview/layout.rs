//! Where the cards of the overview and their parts are.

use super::*;

pub(super) struct Layout {
    pub(super) cards: Vec<RECT>,
    pub(super) parts: Vec<(Part, RECT)>,
    pub(super) height: i32,
    pub(super) display_card: usize,
    pub(super) new_card: Option<RECT>,
}

/// Places everything for a column `w` wide (logical px, from its top left corner): two columns of cards, one when narrow.
pub(super) fn layout(w: i32, rates: usize, bright: bool, new_items: usize) -> Layout {
    let two = w >= panel::TWO_COLUMNS;
    let half = if two { (w - GAP) / 2 } else { w };
    let at = |x: i32, y: i32, w: i32, h: i32| RECT { left: x, top: y, right: x + w, bottom: y + h };
    let (mut cards, mut parts) = (vec![], vec![]);
    // New in this update (shown only after an update until dismissed)
    let (mut y0, mut new_card) = (0, None);
    if new_items > 0 {
        let cols = if two { 2 } else { 1 };
        let lines = new_items.div_ceil(cols as usize) as i32;
        let h = 44 + lines * 46;
        let nc = at(0, 0, w, h);
        cards.push(nc);
        new_card = Some(nc);
        let niw = w - 2 * PAD;
        let dw = 120.min(niw / 3).max(48);
        parts.push((Part::DismissNew, at(w - PAD - dw, 8, dw, 28)));
        let tw = (niw - panel::PART_GAP * (cols - 1)) / cols;
        for k in 0..new_items as i32 {
            parts.push((Part::NewItem(k as usize), at(PAD + (k % cols) * (tw + panel::PART_GAP), 44 + (k / cols) * 46, tw, 38)));
        }
        y0 = h + GAP;
    }
    // Display
    let display_card = cards.len();
    let iw = half - 2 * PAD;
    cards.push(at(0, y0, half, panel::DISPLAY_H));
    parts.push((Part::Title(0), at(PAD, y0 + 8, iw, 28)));
    parts.push(if bright { (Part::Bright, at(PAD, y0 + 68, iw, 28)) } else { (Part::Scale, at(PAD + iw / 2, y0 + 54, iw - iw / 2, 30)) });
    for k in 0..rates {
        let n = rates as i32;
        let (l, r) = (iw * k as i32 / n, iw * (k as i32 + 1) / n);
        parts.push((Part::Hz(k), at(PAD + l, y0 + 126, r - l, 36)));
    }
    parts.push((Part::Night, at(PAD, y0 + 178, iw, 34)));
    parts.push((Part::Res, at(PAD, y0 + 226, iw, 34)));
    // Sound, Power & storage
    let (x, y) = if two { (w - half, y0) } else { (0, y0 + panel::DISPLAY_H + GAP) };
    cards.push(at(x, y, half, panel::SOUND_H));
    parts.push((Part::Title(1), at(x + PAD, y + 8, iw, 28)));
    parts.push((Part::Vol, at(x + PAD, y + 68, iw, 28)));
    parts.push((Part::Out, at(x + PAD, y + 124, iw, FIELD_H)));
    let y = y + panel::SOUND_H + GAP;
    cards.push(at(x, y, half, panel::POWER_H));
    parts.push((Part::Title(2), at(x + PAD, y + 8, iw, 28)));
    parts.push((Part::Disk, at(x + PAD, y + 44, (iw - panel::PART_GAP) / 2, 28)));
    parts.push((Part::Power, at(x + PAD + (iw + panel::PART_GAP) / 2, y + 44, (iw - panel::PART_GAP) / 2, 28)));
    // Network & devices
    let (y, iw) = (y + panel::POWER_H + GAP, w - 2 * PAD);
    // Give both labels the full width when the padded status rows would crowd each other.
    let stack = iw < 2 * control::FIELD_MAX + panel::PART_GAP;
    let row_w = if stack { iw } else { (iw - panel::PART_GAP) / 2 };
    let extra = if stack { 32 + space::TIGHT } else { 0 };
    cards.push(at(0, y, w, panel::WIDE_H + extra));
    parts.push((Part::Title(NET_PAGE), at(PAD, y + 8, iw, 28)));
    parts.push((Part::Net, at(PAD, y + 42, row_w, 32)));
    parts.push((Part::Bt, at(w - PAD - row_w, y + 42 + extra, row_w, 32)));
    // Windows Update
    let y = y + panel::WIDE_H + extra + GAP;
    cards.push(at(0, y, w, panel::WIDE_H));
    parts.push((Part::Title(WU_PAGE), at(PAD, y + 8, iw, 28)));
    parts.push((Part::Update, at(PAD, y + 42, (iw - panel::PART_GAP) * 2 / 3, 32)));
    parts.push((Part::Check, at(w - PAD - (iw - panel::PART_GAP) / 3, y + 42, (iw - panel::PART_GAP) / 3, 32)));
    // Security & settings
    let y = y + panel::WIDE_H + GAP;
    let cols = if two { 4 } else { 2 };
    let lines = TILES.len() as i32 / cols;
    cards.push(at(0, y, w, 44 + lines * 58));
    let tw = (iw - panel::PART_GAP * (cols - 1)) / cols;
    for k in 0..TILES.len() as i32 {
        parts.push((Part::Tile(k as usize), at(PAD + (k % cols) * (tw + panel::PART_GAP), y + 42 + (k / cols) * 58, tw, 48)));
    }
    Layout { cards, parts, height: y + 44 + lines * 58, display_card, new_card }
}

/// Extend feedback into the card margin without moving the content. Input uses the same bounds.
pub(super) fn hit_rect(part: Part, row: RECT, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    match part {
        Part::Net | Part::Bt | Part::Update | Part::NewItem(_) | Part::Tile(_) => RECT { left: row.left - p(space::COMPACT), ..row },
        Part::Disk | Part::Power => inset(row, -p(space::TIGHT)),
        _ => row,
    }
}

/// Cap the highlight at the end of the label, leaving the full row clickable.
pub(super) fn status_row(row: RECT, bounds: RECT, dpi: i32, width: i32) -> (RECT, RECT, RECT) {
    let p = |v: i32| v * dpi / 96;
    let (icon, label) = icon_label(row, &p);
    let pad = p(space::COMPACT + (glyph_size::NAV.px() as i32 - glyph_size::ACTION.px() as i32) / 2);
    let background = RECT { right: (label.left + width + pad).min(bounds.right), ..bounds };
    (background, icon, RECT { right: background.right - pad, ..label })
}

/// Which of `rates` (lowest first) become buttons, as indices: all of up to four, else the current one, the lowest from
/// 60 Hz up and the highest ones. 59 beside 60 and the like count once.
pub(super) fn segments(rates: &[u32], cur: u32) -> Vec<usize> {
    let twin = |i: usize| rates.get(i + 1).is_some_and(|&n| n - rates[i] <= 1 && rates[i] != cur);
    let all: Vec<usize> = (0..rates.len()).filter(|&i| !twin(i) && (i == 0 || rates[i] - rates[i - 1] > 1 || rates[i - 1] != cur)).collect();
    if all.len() <= 4 {
        return all;
    }
    let low = all.iter().copied().find(|&i| rates[i] >= 60);
    let mut out: Vec<usize> = all.iter().copied().filter(|&i| rates[i] == cur).chain(low).chain(all.iter().rev().copied()).collect();
    let mut seen = vec![];
    out.retain(|i| !seen.contains(i) && { seen.push(*i); true });
    out.truncate(4);
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_row_keeps_both_insets_even_with_a_long_label() {
        for dpi in [96, 120, 144, 168, 192] {
            let p = |v: i32| v * dpi / 96;
            let row = RECT { left: p(16), right: p(316), top: 0, bottom: p(32) };
            for width in [p(145), p(600)] {
                let bounds = hit_rect(Part::Update, row, dpi);
                let (bg, icon, label) = status_row(row, bounds, dpi, width);
                let glyph = (glyph_size::ACTION.px() * dpi as f32 / 96.0).round() as i32;
                let inset = icon.left - bg.left + (icon.right - icon.left - glyph) / 2;
                assert!(inset >= p(space::COMPACT));
                assert!((bg.right - label.right - inset).abs() <= 1);
                assert_eq!(icon.left, row.left);
                assert_eq!(icon.right, row.left + p(16));
                assert_eq!(label.left, row.left + p(26));
                assert_eq!(bg.left, row.left - p(space::COMPACT));
                assert!(bg.right <= row.right);
                if width < p(200) { assert_eq!(label.right - label.left, width); }
                else { assert_eq!(bg.right, row.right); }
            }
        }
    }

    #[test]
    fn expanded_targets_cover_the_margin_without_reaching_a_neighbor() {
        for dpi in [96, 106, 120, 144, 168, 192, 240] {
            for w in [330, 473, 474, 475, 599, 600, 697, 860] {
                let l = layout(w, 4, true, 4);
                let screen = |r: &RECT| place(r, w * dpi / 96, dpi, 31);
                let targets: Vec<_> = l.parts.iter().map(|(part, r)| hit_rect(*part, screen(r), dpi)).collect();
                for (i, r) in targets.iter().enumerate() {
                    let (part, row) = &l.parts[i];
                    if matches!(part, Part::Net | Part::Bt | Part::Update | Part::NewItem(_) | Part::Tile(_)) {
                        assert_eq!(r.left, screen(row).left - space::COMPACT * dpi / 96);
                    }
                    assert!(l.cards.iter().map(screen).any(|c| r.left >= c.left && r.right <= c.right && r.top >= c.top && r.bottom <= c.bottom));
                    for o in &targets[i + 1..] {
                        assert!(o.left >= r.right || o.right <= r.left || o.top >= r.bottom || o.bottom <= r.top, "{part:?} at {w}, {dpi}");
                    }
                }
            }
        }
    }

    #[test]
    fn network_and_bluetooth_get_separate_rows_when_narrow() {
        for w in [330, 368, 698, 860] {
            let l = layout(w, 0, false, 0);
            let rect = |part| l.parts.iter().find(|(p, _)| *p == part).unwrap().1;
            let (net, bt) = (rect(Part::Net), rect(Part::Bt));
            assert_eq!(net.right - net.left, bt.right - bt.left);
            if w < 400 {
                assert_eq!(net.left, bt.left);
                assert!(net.bottom < bt.top);
            } else {
                assert_eq!(net.top, bt.top);
                assert!(net.right < bt.left);
            }
            assert!(bt.bottom < rect(Part::Title(WU_PAGE)).top);
        }
    }

    #[test]
    fn parts_stay_inside_one_card_and_never_overlap_at_any_width() {
        for w in (330..=900).step_by(10) {
            for new_items in [0, 1, 2, 4] {
                for (rates, bright) in [(0, false), (1, true), (4, true)] {
                    let l = layout(w, rates, bright, new_items);
                    assert_eq!(l.new_card.is_some(), new_items > 0);
                    assert_eq!(l.display_card, usize::from(new_items > 0));
                    for (i, (pt, r)) in l.parts.iter().enumerate() {
                    assert!(r.right > r.left && r.bottom > r.top, "{pt:?} is empty at {w}");
                    assert_eq!(l.cards.iter().filter(|c| r.left >= c.left && r.right <= c.right && r.top >= c.top && r.bottom <= c.bottom).count(), 1, "{pt:?} at {w}");
                    for (other, o) in &l.parts[i + 1..] {
                        assert!(o.left >= r.right || o.right <= r.left || o.top >= r.bottom || o.bottom <= r.top, "{pt:?} over {other:?} at {w}");
                    }
                }
                    assert!(l.cards.iter().all(|c| c.left >= 0 && c.right <= w && c.bottom <= l.height));
                }
            }
        }
    }

    #[test]
    fn display_has_separate_rows_for_the_rate_and_night_light() {
        for w in [368, 600, 698, 900] {
            let l = layout(w, 4, true, 0);
            let rect = |part| l.parts.iter().find(|(p, _)| *p == part).unwrap().1;
            let hz = rect(Part::Hz(3));
            assert!(rect(Part::Night).top - hz.bottom >= 16);
            assert!(hz.top - rect(Part::Bright).bottom >= 28);
            assert!(hz.right - hz.left >= 64);
            if w >= panel::TWO_COLUMNS { assert_eq!(l.cards[0].bottom, l.cards[2].bottom); }
        }
    }

    #[test]
    fn rate_buttons_keep_the_current_rate_and_the_highest() {
        let picked = |r: &[u32], cur| segments(r, cur).into_iter().map(|i| r[i]).collect::<Vec<_>>();
        assert_eq!(picked(&[60, 165], 165), [60, 165]);
        assert_eq!(picked(&[59, 60, 119, 120, 144], 144), [60, 120, 144]);
        assert_eq!(picked(&[59, 60, 120], 59), [59, 120]); // the rate in use is never hidden by its twin
        assert_eq!(picked(&[24, 50, 60, 75, 100, 120, 144, 240], 75), [60, 75, 144, 240]);
        assert_eq!(picked(&[24, 50, 60, 75, 100, 120, 144, 240], 240), [60, 120, 144, 240]);
        assert!(picked(&[], 0).is_empty());
    }
}
