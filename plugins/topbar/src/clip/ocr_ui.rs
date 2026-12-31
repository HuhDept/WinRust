//! Pure OCR overlay state, word hit-testing, reading-order selection, and action bar layout.

use super::ui::Rect;

fn px(v: i32, scale: f32) -> i32 {
    ((v as f32) * scale.max(1.0)).round() as i32
}

/// One recognized word in selection-local coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OcrWord {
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

/// Lifecycle state of an overlay OCR run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OcrStatus {
    Loading,
    Ready,
    Empty,
    #[allow(dead_code)]
    Failed(String),
}

/// Active OCR overlay state inside a screenshot selection.
#[derive(Clone, Debug)]
pub(crate) struct OcrState {
    pub(crate) status: OcrStatus,
    pub(crate) lines: Vec<OcrLine>,
    anchor: Option<(usize, usize)>,
    focus: Option<(usize, usize)>,
    pub(crate) hover_action: Option<OcrAction>,
}

impl Default for OcrState {
    fn default() -> Self { Self::loading() }
}

impl OcrState {
    pub(crate) fn loading() -> Self {
        Self { status: OcrStatus::Loading, lines: Vec::new(), anchor: None, focus: None, hover_action: None }
    }

    #[allow(dead_code)] // wired up when overlay OCR result posting lands
    pub(crate) fn ready(lines: Vec<OcrLine>) -> Self {
        let has_words = lines.iter().any(|l| l.words.iter().any(|w| !w.text.trim().is_empty()));
        let status = if has_words { OcrStatus::Ready } else { OcrStatus::Empty };
        Self { status, lines, anchor: None, focus: None, hover_action: None }
    }

    #[allow(dead_code)] // wired up when overlay OCR result posting lands
    pub(crate) fn failed(err: impl Into<String>) -> Self {
        Self { status: OcrStatus::Failed(err.into()), lines: Vec::new(), anchor: None, focus: None, hover_action: None }
    }

    pub(crate) fn is_loading(&self) -> bool { matches!(self.status, OcrStatus::Loading) }

    fn valid_word(&self, pos: (usize, usize)) -> bool { self.lines.get(pos.0).and_then(|l| l.words.get(pos.1)).is_some() }

    /// Normalized `(start, end)` reading-order word range, inclusive.
    pub(crate) fn selection_range(&self) -> Option<((usize, usize), (usize, usize))> {
        let (a, b) = (self.anchor?, self.focus?);
        if !self.valid_word(a) || !self.valid_word(b) {
            return None;
        }
        Some(if a <= b { (a, b) } else { (b, a) })
    }

    pub(crate) fn is_selected(&self, line_idx: usize, word_idx: usize) -> bool {
        self.selection_range().is_some_and(|(lo, hi)| (line_idx, word_idx) >= lo && (line_idx, word_idx) <= hi)
    }

    pub(crate) fn has_selection(&self) -> bool { self.selection_range().is_some() }

    /// Hit-tests `pt` (overlay coordinates) against words translated by `(sel.left, sel.top)`.
    pub(crate) fn hit_word(&self, sel: Rect, pt: (i32, i32)) -> Option<(usize, usize)> {
        let local = (pt.0 - sel.left, pt.1 - sel.top);
        for (li, line) in self.lines.iter().enumerate() {
            for (wi, word) in line.words.iter().enumerate() {
                if word.rect.contains(local) {
                    return Some((li, wi));
                }
            }
        }
        None
    }

    #[allow(dead_code)] // wired up by OCR mouse/keyboard input
    pub(crate) fn select_word(&mut self, pos: (usize, usize)) {
        if self.valid_word(pos) {
            self.anchor = Some(pos);
            self.focus = Some(pos);
        }
    }

    /// Handles a click in overlay coordinates; clears selection when clicking outside any word.
    #[allow(dead_code)] // wired up by OCR mouse input
    pub(crate) fn click_at(&mut self, sel: Rect, pt: (i32, i32)) -> bool {
        match self.hit_word(sel, pt) {
            Some(pos) => { self.select_word(pos); true }
            None => { self.clear_selection(); false }
        }
    }

    /// Extends the active drag selection in reading order to the word under `pt`.
    #[allow(dead_code)] // wired up by OCR mouse input
    pub(crate) fn drag_to(&mut self, sel: Rect, pt: (i32, i32)) -> bool {
        let Some(pos) = self.hit_word(sel, pt) else { return false };
        if self.anchor.is_none() {
            self.anchor = Some(pos);
        }
        self.focus = Some(pos);
        true
    }

    #[allow(dead_code)] // wired up by Ctrl+A in OCR mode
    pub(crate) fn select_all(&mut self) {
        let first = self.lines.iter().enumerate().find_map(|(li, l)| (!l.words.is_empty()).then_some((li, 0)));
        let last = self.lines.iter().enumerate().rev().find_map(|(li, l)| l.words.len().checked_sub(1).map(|wi| (li, wi)));
        self.anchor = first;
        self.focus = last;
    }

    #[allow(dead_code)] // wired up by Esc/background click in OCR mode
    pub(crate) fn clear_selection(&mut self) { self.anchor = None; self.focus = None; }

    fn join_words(&self, mut keep: impl FnMut(usize, usize) -> bool) -> Option<String> {
        let out: Vec<String> = self.lines.iter().enumerate().filter_map(|(li, line)| {
            let words: Vec<&str> = line.words.iter().enumerate()
                .filter(|(wi, w)| keep(li, *wi) && !w.text.trim().is_empty())
                .map(|(_, w)| w.text.as_str()).collect();
            (!words.is_empty()).then(|| words.join(" "))
        }).collect();
        (!out.is_empty()).then(|| out.join("\r\n"))
    }

    #[allow(dead_code)] // wired up by OCR Copy action
    pub(crate) fn selected_text(&self) -> Option<String> {
        let (lo, hi) = self.selection_range()?;
        self.join_words(|li, wi| (li, wi) >= lo && (li, wi) <= hi)
    }

    #[allow(dead_code)] // wired up by OCR Copy All action
    pub(crate) fn all_text(&self) -> Option<String> { self.join_words(|_, _| true) }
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
    let specs = [(OcrAction::CopyAll, px(126, scale)), (OcrAction::Copy, px(78, scale)), (OcrAction::Back, px(78, scale))];
    let total_w = pad * 2 + specs.iter().map(|s| s.1).sum::<i32>() + gap * 2;
    let total_h = pad * 2 + btn_h;
    let bar_gap = px(10, scale);
    let left = ((sel.left + sel.right - total_w) / 2).clamp(bounds.left, (bounds.right - total_w).max(bounds.left));
    let (below_top, above_top) = (sel.bottom + bar_gap, sel.top - bar_gap - total_h);
    let top = if below_top + total_h <= bounds.bottom { below_top } else if above_top >= bounds.top { above_top } else { (bounds.bottom - total_h).max(bounds.top) };
    let mut bar = Rect { left, top, right: left + total_w, bottom: top + total_h };
    if bar.intersects(top_bar) {
        let shift = (top_bar.bottom + bar_gap).min(bounds.bottom - total_h).max(bounds.top);
        bar = Rect { left: bar.left, top: shift, right: bar.right, bottom: shift + total_h };
    }
    let (mut x, y) = (bar.left + pad, bar.top + pad);
    let mut items = [(OcrAction::Back, Rect::default()); 3];
    for (item, (act, w)) in items.iter_mut().zip(specs) {
        let r = Rect { left: x, top: y, right: x + w, bottom: y + btn_h };
        *item = (act, r);
        x = r.right + gap;
    }
    OcrBarLayout { bar, items }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect { Rect { left: l, top: t, right: r, bottom: b } }

    fn sample_state() -> OcrState {
        OcrState::ready(vec![
            OcrLine { words: vec![OcrWord { text: "Hello".into(), rect: rect(10, 10, 50, 30) }, OcrWord { text: "world".into(), rect: rect(60, 10, 100, 30) }] },
            OcrLine { words: vec![OcrWord { text: "foo".into(), rect: rect(10, 40, 40, 60) }, OcrWord { text: "bar".into(), rect: rect(50, 40, 80, 60) }] },
        ])
    }

    #[test]
    fn action_bar_positions_below_or_flips_above_and_clamps() {
        let (bounds, top_bar) = (rect(0, 0, 1000, 600), rect(300, 10, 700, 50));
        let mid = action_bar_layout(rect(200, 150, 600, 300), bounds, top_bar, 1.0);
        assert!(mid.bar.top >= 300 && mid.bar.bottom <= bounds.bottom);
        assert_eq!(mid.items.map(|i| i.0), [OcrAction::CopyAll, OcrAction::Copy, OcrAction::Back]);
        let near_bottom = action_bar_layout(rect(200, 450, 600, 590), bounds, top_bar, 1.0);
        assert!(near_bottom.bar.bottom <= 450 && near_bottom.bar.top >= bounds.top);
        let near_edge = action_bar_layout(rect(920, 150, 995, 250), bounds, top_bar, 1.0);
        assert!(near_edge.bar.right <= bounds.right && near_edge.bar.left >= bounds.left);
    }

    #[test]
    fn chip_rect_centers_and_clamps_to_bounds() {
        let chip = chip_rect(rect(100, 100, 300, 200), rect(0, 0, 400, 300), 1.0);
        assert_eq!(((chip.left + chip.right) / 2, (chip.top + chip.bottom) / 2), (200, 150));
        let edge = chip_rect(rect(0, 0, 40, 40), rect(0, 0, 400, 300), 1.0);
        assert!(edge.left >= 0 && edge.top >= 0);
    }

    #[test]
    fn single_word_click_uses_overlay_coordinates_and_clears_on_miss() {
        let (sel, mut s) = (rect(100, 200, 300, 400), sample_state());
        assert_eq!(s.status, OcrStatus::Ready);
        assert_eq!(s.selected_text(), None);
        assert!(s.click_at(sel, (120, 220)));
        assert!(s.is_selected(0, 0) && !s.is_selected(0, 1));
        assert_eq!(s.selected_text().as_deref(), Some("Hello"));
        assert!(!s.click_at(sel, (10, 10)));
        assert!(!s.has_selection() && s.selected_text().is_none());
    }

    #[test]
    fn backwards_drag_and_cross_line_ranges_join_in_reading_order() {
        let (sel, mut s) = (rect(100, 200, 300, 400), sample_state());
        assert!(s.click_at(sel, (165, 250))); // (1, 1) "bar"
        assert!(s.drag_to(sel, (170, 220)));  // (0, 1) "world"
        assert_eq!(s.selection_range(), Some(((0, 1), (1, 1))));
        assert!(s.is_selected(0, 1) && s.is_selected(1, 0) && s.is_selected(1, 1) && !s.is_selected(0, 0));
        assert_eq!(s.selected_text().as_deref(), Some("world\r\nfoo bar"));
    }

    #[test]
    fn select_all_clear_and_empty_or_failed_states() {
        let mut s = sample_state();
        s.select_all();
        assert_eq!(s.selected_text().as_deref(), Some("Hello world\r\nfoo bar"));
        assert_eq!(s.all_text(), s.selected_text());
        s.clear_selection();
        assert!(!s.has_selection() && s.selected_text().is_none());
        let empty = OcrState::ready(Vec::new());
        assert_eq!(empty.status, OcrStatus::Empty);
        assert_eq!(empty.all_text(), None);
        assert!(OcrState::loading().is_loading());
        assert_eq!(OcrState::failed("boom").status, OcrStatus::Failed("boom".into()));
    }
}
