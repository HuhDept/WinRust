//! Pure OCR overlay state, word selection bounds, and action bar layout.

use super::ui::Rect;
use std::collections::HashSet;

fn px(v: i32, scale: f32) -> i32 {
    ((v as f32) * scale.max(1.0)).round() as i32
}

/// One recognized word in selection-local coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OcrWord {
    #[allow(dead_code)] // read when OCR copy/selection input wiring lands
    pub(crate) text: String,
    pub(crate) rect: Rect,
}

/// One recognized line of words in reading order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OcrLine {
    pub(crate) words: Vec<OcrWord>,
}

/// Action on the floating OCR overlay bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OcrAction {
    CopyAll,
    Copy,
    Back,
}

/// Active OCR overlay state inside a screenshot selection.
#[derive(Clone, Debug, Default)]
pub(crate) struct OcrState {
    pub(crate) loading: bool,
    pub(crate) lines: Vec<OcrLine>,
    pub(crate) selected: HashSet<(usize, usize)>,
    pub(crate) hover_action: Option<OcrAction>,
}

impl OcrState {
    pub(crate) fn is_selected(&self, line_idx: usize, word_idx: usize) -> bool {
        self.selected.contains(&(line_idx, word_idx))
    }

    pub(crate) fn has_selection(&self) -> bool {
        !self.selected.is_empty()
    }
}

/// Layout of the compact floating OCR action bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OcrBarLayout {
    pub(crate) bar: Rect,
    pub(crate) items: [(OcrAction, Rect); 3],
}

/// Centered "Recognizing text..." status chip inside `sel`, clamped to `bounds`.
pub(crate) fn chip_rect(sel: Rect, bounds: Rect, scale: f32) -> Rect {
    let w = px(168, scale).min(bounds.w());
    let h = px(32, scale).min(bounds.h());
    let cx = (sel.left + sel.right) / 2;
    let cy = (sel.top + sel.bottom) / 2;
    let left = (cx - w / 2).clamp(bounds.left, (bounds.right - w).max(bounds.left));
    let top = (cy - h / 2).clamp(bounds.top, (bounds.bottom - h).max(bounds.top));
    Rect { left, top, right: left + w, bottom: top + h }
}

/// Compact floating action bar with Copy all text, Copy, and Back.
/// Positioned below `sel`, flipping above when near the bottom edge of `bounds`.
pub(crate) fn action_bar_layout(sel: Rect, bounds: Rect, top_bar: Rect, scale: f32) -> OcrBarLayout {
    let pad = px(6, scale);
    let gap = px(4, scale);
    let btn_h = px(32, scale);
    let specs = [
        (OcrAction::CopyAll, px(126, scale)),
        (OcrAction::Copy, px(78, scale)),
        (OcrAction::Back, px(78, scale)),
    ];
    let total_w = pad * 2 + specs.iter().map(|s| s.1).sum::<i32>() + gap * 2;
    let total_h = pad * 2 + btn_h;
    let bar_gap = px(10, scale);

    let left = ((sel.left + sel.right - total_w) / 2)
        .clamp(bounds.left, (bounds.right - total_w).max(bounds.left));
    let below_top = sel.bottom + bar_gap;
    let above_top = sel.top - bar_gap - total_h;
    let top = if below_top + total_h <= bounds.bottom {
        below_top
    } else if above_top >= bounds.top {
        above_top
    } else {
        (bounds.bottom - total_h).max(bounds.top)
    };
    let mut bar = Rect { left, top, right: left + total_w, bottom: top + total_h };
    if bar.intersects(top_bar) {
        let shift = (top_bar.bottom + bar_gap).min(bounds.bottom - total_h).max(bounds.top);
        bar = Rect { left: bar.left, top: shift, right: bar.right, bottom: shift + total_h };
    }

    let mut x = bar.left + pad;
    let y = bar.top + pad;
    let mut items = [(OcrAction::Back, Rect::default()); 3];
    for (item, (act, w)) in items.iter_mut().zip(specs) {
        let r = Rect { left: x, top: y, right: x + w, bottom: y + btn_h };
        *item = (act, r);
        x = r.right + gap;
    }
    if winrust_common::lang().is_rtl() {
        for (_, r) in &mut items {
            *r = r.mirrored_in(bar);
        }
    }
    OcrBarLayout { bar, items }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect {
        Rect { left: l, top: t, right: r, bottom: b }
    }

    #[test]
    fn action_bar_positions_below_or_flips_above_and_clamps() {
        let bounds = rect(0, 0, 1000, 600);
        let top_bar = rect(300, 10, 700, 50);

        let mid = action_bar_layout(rect(200, 150, 600, 300), bounds, top_bar, 1.0);
        assert!(mid.bar.top >= 300);
        assert!(mid.bar.bottom <= bounds.bottom);
        assert_eq!(mid.items[0].0, OcrAction::CopyAll);
        assert_eq!(mid.items[1].0, OcrAction::Copy);
        assert_eq!(mid.items[2].0, OcrAction::Back);

        let near_bottom = action_bar_layout(rect(200, 450, 600, 590), bounds, top_bar, 1.0);
        assert!(near_bottom.bar.bottom <= 450);
        assert!(near_bottom.bar.top >= bounds.top);

        let near_edge = action_bar_layout(rect(920, 150, 995, 250), bounds, top_bar, 1.0);
        assert!(near_edge.bar.right <= bounds.right);
        assert!(near_edge.bar.left >= bounds.left);
    }

    #[test]
    fn chip_rect_centers_and_clamps_to_bounds() {
        let bounds = rect(0, 0, 400, 300);
        let chip = chip_rect(rect(100, 100, 300, 200), bounds, 1.0);
        assert_eq!((chip.left + chip.right) / 2, 200);
        assert_eq!((chip.top + chip.bottom) / 2, 150);

        let edge = chip_rect(rect(0, 0, 40, 40), bounds, 1.0);
        assert!(edge.left >= bounds.left);
        assert!(edge.top >= bounds.top);
    }

    #[test]
    fn state_tracks_selected_word_indices() {
        let mut s = OcrState {
            loading: false,
            lines: vec![OcrLine {
                words: vec![OcrWord { text: "hello".into(), rect: rect(0, 0, 40, 20) }],
            }],
            selected: HashSet::new(),
            hover_action: None,
        };
        assert!(!s.has_selection());
        assert!(!s.is_selected(0, 0));
        s.selected.insert((0, 0));
        assert!(s.has_selection());
        assert!(s.is_selected(0, 0));
    }
}
