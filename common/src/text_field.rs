//! Style-agnostic, headless single-line text editing core shared by owner-drawn inputs.
//!
//! Callers own font/layout measurement and rendering of selection, caret, and IME preedit spans.
//! All positions are UTF-8 byte boundaries inside `text`.

use std::{collections::VecDeque, ops::Range};

pub const UNDO_LIMIT: usize = 64;

/// Active IME composition state so subsequent composition steps or cancel restore the base text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preedit {
    base_text: String,
    base_caret: usize,
    base_anchor: usize,
    pub shown: Range<usize>,
}

/// Headless single-line text buffer, selection, undo stack, surrogate decoder, and scroll offset.
#[derive(Clone, Debug, Default)]
pub struct TextField {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    undo: VecDeque<(String, usize, usize)>,
    pub high: Option<u16>,
    pub offset: i32,
    preedit: Option<Preedit>,
}

impl TextField {
    pub fn selected(text: String) -> Self {
        let caret = text.len();
        Self { text, caret, anchor: 0, ..Self::default() }
    }

    pub fn from_parts(text: String, high: Option<u16>) -> Self {
        let caret = text.len();
        Self { text, caret, anchor: caret, high, ..Self::default() }
    }

    pub fn range(&self) -> Range<usize> { self.anchor.min(self.caret)..self.anchor.max(self.caret) }

    pub fn has_selection(&self) -> bool { self.anchor != self.caret }

    pub fn selected_text(&self) -> &str { &self.text[self.range()] }

    pub fn preedit_span(&self) -> Option<Range<usize>> { self.preedit.as_ref().map(|p| p.shown.clone()) }

    pub fn collapse(&mut self) { self.anchor = self.caret; }

    pub fn clear_pending_surrogate(&mut self) { self.high = None; }

    pub fn set_position(&mut self, to: usize, extend: bool) {
        self.caret = clamp_boundary(&self.text, to);
        if !extend {
            self.collapse();
        }
        self.preedit = None;
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.preedit = None;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.caret = 0;
        self.anchor = 0;
        self.high = None;
        self.offset = 0;
        self.preedit = None;
    }

    fn step(&self, right: bool, word: bool) -> usize {
        let mut i = if right {
            self.text[self.caret..].chars().next().map_or(self.caret, |c| self.caret + c.len_utf8())
        } else {
            self.text[..self.caret].char_indices().next_back().map_or(0, |(idx, _)| idx)
        };
        if !word {
            return i;
        }
        if right {
            while i < self.text.len() {
                let c = self.text[i..].chars().next().unwrap();
                if c.is_whitespace() {
                    break;
                }
                i += c.len_utf8();
            }
        } else {
            while i > 0 {
                let (idx, c) = self.text[..i].char_indices().next_back().unwrap();
                if c.is_whitespace() {
                    break;
                }
                i = idx;
            }
        }
        i
    }

    pub fn move_left(&mut self, word: bool, extend: bool) {
        let range = self.range();
        let to = if !extend && !range.is_empty() { range.start } else { self.step(false, word) };
        self.set_position(to, extend);
    }

    pub fn move_right(&mut self, word: bool, extend: bool) {
        let range = self.range();
        let to = if !extend && !range.is_empty() { range.end } else { self.step(true, word) };
        self.set_position(to, extend);
    }

    pub fn move_home(&mut self, extend: bool) { self.set_position(0, extend); }

    pub fn move_end(&mut self, extend: bool) { self.set_position(self.text.len(), extend); }

    /// Double-click selection: selects the word, punctuation run, or whitespace run at the caret.
    pub fn select_word(&mut self) {
        if self.text.is_empty() {
            return;
        }
        let kind = |c: char| {
            if c.is_whitespace() { 0 } else if !c.is_alphanumeric() && c != '_' { 1 } else { 2 }
        };
        let chars: Vec<(usize, char)> = self.text.char_indices().collect();
        let mut idx = chars.iter().position(|&(b, _)| b >= self.caret).unwrap_or(chars.len() - 1);
        if idx > 0 && kind(chars[idx].1) != 2 && kind(chars[idx - 1].1) == 2 {
            idx -= 1;
        }
        let k = kind(chars[idx].1);
        let start = (0..idx).rev().take_while(|&j| kind(chars[j].1) == k).last().unwrap_or(idx);
        let end = (idx..chars.len()).take_while(|&j| kind(chars[j].1) == k).last().unwrap_or(idx);
        self.anchor = chars[start].0;
        self.caret = chars[end].0 + chars[end].1.len_utf8();
        self.preedit = None;
    }

    pub fn replace(&mut self, range: Range<usize>, value: &str, limit: usize) -> bool {
        let start = clamp_boundary(&self.text, range.start);
        let end = clamp_boundary(&self.text, range.end).max(start);
        let used = self.text[..start].chars().count() + self.text[end..].chars().count();
        let add: String = value.chars().filter(|c| !c.is_control()).take(limit.saturating_sub(used)).collect();
        if start == end && add.is_empty() {
            return false;
        }
        if self.undo.len() == UNDO_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back((self.text.clone(), self.caret, self.anchor));
        self.text.replace_range(start..end, &add);
        self.set_position(start + add.len(), false);
        true
    }

    pub fn delete_back(&mut self, word: bool, limit: usize) -> bool {
        self.high = None;
        let mut range = self.range();
        if range.is_empty() {
            range.start = self.step(false, word);
        }
        self.replace(range, "", limit)
    }

    pub fn delete_forward(&mut self, word: bool, limit: usize) -> bool {
        self.high = None;
        let mut range = self.range();
        if range.is_empty() {
            range.end = self.step(true, word);
        }
        self.replace(range, "", limit)
    }

    pub fn undo(&mut self) -> bool {
        if let Some((text, caret, anchor)) = self.undo.pop_back() {
            self.text = text;
            self.caret = clamp_boundary(&self.text, caret);
            self.anchor = clamp_boundary(&self.text, anchor);
            self.high = None;
            self.preedit = None;
            true
        } else {
            false
        }
    }

    /// Decodes a UTF-16 code unit from WM_CHAR, pairing surrogate halves into one scalar.
    pub fn push_utf16(&mut self, unit: u16, limit: usize) -> bool {
        if (0xD800..=0xDBFF).contains(&unit) {
            self.high = Some(unit);
            return false;
        }
        let units = self.high.take().filter(|_| (0xDC00..=0xDFFF).contains(&unit)).into_iter().chain([unit]);
        let Some(Ok(c)) = char::decode_utf16(units).next() else { return false };
        if c.is_control() {
            return false;
        }
        self.replace(self.range(), c.encode_utf8(&mut [0; 4]), limit)
    }

    pub fn paste(&mut self, pasted: &str, strip_whitespace: bool, limit: usize) -> bool {
        let add = if strip_whitespace {
            pasted.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect()
        } else {
            pasted.replace(['\t', '\r', '\n'], " ")
        };
        if add.chars().any(|c| !c.is_control()) {
            self.replace(self.range(), &add, limit)
        } else {
            false
        }
    }

    /// Copies the selection using `write`; if `cut` is true, deletes only when `write` succeeds.
    pub fn copy_with(&mut self, cut: bool, write: impl FnOnce(&str) -> bool) -> bool {
        let range = self.range();
        if range.is_empty() || !write(&self.text[range.clone()]) {
            return false;
        }
        if cut {
            self.replace(range, "", 0);
        }
        true
    }

    /// Updates horizontal scroll offset so `caret_x` stays inside a viewport of `viewport_width`.
    pub fn update_scroll(&mut self, caret_x: i32, total_width: i32, viewport_width: i32) -> i32 {
        let room = viewport_width.max(1);
        self.offset = self.offset.min(caret_x).max(caret_x - room).min((total_width - room).max(0));
        self.offset
    }

    /// Applies an IME composition step. `result` is committed; `unfinished` becomes the active preedit span.
    pub fn compose(&mut self, result: &str, unfinished: &str, caret_utf16: usize, limit: usize) -> bool {
        let before = self.text.clone();
        self.cancel_preedit();
        if !result.is_empty() {
            self.replace(self.range(), result, limit);
        }
        if !unfinished.is_empty() {
            let base = Preedit { base_text: self.text.clone(), base_caret: self.caret, base_anchor: self.anchor, shown: 0..0 };
            let start = self.range().start;
            let end_range = self.range().end;
            let used = self.text[..start].chars().count() + self.text[end_range..].chars().count();
            let add: String = unfinished.chars().filter(|c| !c.is_control()).take(limit.saturating_sub(used)).collect();
            if !add.is_empty() {
                self.text.replace_range(start..end_range, &add);
                let end = start + add.len();
                let mut u16_seen = 0;
                let mut caret = end;
                for (b, c) in add.char_indices() {
                    if u16_seen >= caret_utf16 {
                        caret = start + b;
                        break;
                    }
                    u16_seen += c.len_utf16();
                }
                self.caret = caret;
                self.anchor = caret;
                self.preedit = Some(Preedit { shown: start..end, ..base });
            }
        }
        self.text != before
    }

    pub fn cancel_preedit(&mut self) -> bool {
        if let Some(p) = self.preedit.take() {
            self.text = p.base_text;
            self.caret = p.base_caret;
            self.anchor = p.base_anchor;
            true
        } else {
            false
        }
    }

    /// Returns the UTF-8 byte boundary from `stops` closest to pixel coordinate `x`.
    pub fn nearest_boundary(stops: &[(usize, i32)], x: i32) -> Option<usize> { stops.iter().min_by_key(|&&(_, px)| (px - x).abs()).map(|&(b, _)| b) }
}

fn clamp_boundary(s: &str, pos: usize) -> usize {
    let mut p = pos.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caret_selection_word_nav_and_double_click() {
        let mut f = TextField::selected("hi 中🙂 bye".into());
        f.set_position(0, false);
        f.move_right(true, true);
        assert_eq!(f.selected_text(), "hi");
        f.move_right(false, false);
        f.move_right(true, false);
        assert_eq!(f.caret, "hi 中🙂".len());
        f.move_left(true, true);
        assert_eq!(f.selected_text(), "中🙂");
        f.move_end(false);
        assert_eq!(f.caret, f.text.len());
        f.move_home(true);
        assert_eq!(f.selected_text(), "hi 中🙂 bye");

        let mut w = TextField::from_parts("one_two... three".into(), None);
        w.set_position(7, false);
        w.select_word();
        assert_eq!(w.selected_text(), "one_two");
        w.set_position(8, false);
        w.select_word();
        assert_eq!(w.selected_text(), "...");
    }

    #[test]
    fn ctrl_backspace_undo_copy_paste_surrogates_and_scroll() {
        let mut f = TextField::from_parts("alpha beta".into(), None);
        assert!(f.delete_back(true, 64));
        assert_eq!(f.text, "alpha ");
        assert!(f.undo());
        assert_eq!(f.text, "alpha beta");

        let mut u = TextField::default();
        for i in 0..70u32 {
            u.push_utf16(b'a' as u16 + (i % 26) as u16, 100);
        }
        let mut undone = 0;
        while u.undo() {
            undone += 1;
        }
        assert_eq!((undone, u.text.len()), (UNDO_LIMIT, 6));

        let mut s = TextField::default();
        for unit in "a𠀀😀x".encode_utf16() {
            s.push_utf16(unit, 3);
        }
        assert_eq!((s.text.as_str(), s.text.chars().count()), ("a𠀀😀", 3));
        s.select_all();
        let mut clip = String::new();
        assert!(s.copy_with(false, |t| { clip = t.into(); true }));
        assert_eq!(clip, "a𠀀😀");
        assert!(!s.copy_with(true, |_| false));
        assert!(s.copy_with(true, |_| true));
        assert!(s.paste(" A\tB\nC ", true, 10));
        assert_eq!(s.text, "ABC");

        assert!(!s.push_utf16(0xDC00, 10));
        assert!(!s.push_utf16(0xD840, 10));
        assert!(s.push_utf16(b'z' as u16, 10));
        assert!(!s.push_utf16(0xDC00, 10));
        assert_eq!(s.update_scroll(120, 200, 100), 20);
        assert_eq!(s.update_scroll(10, 200, 100), 10);
        assert_eq!(s.update_scroll(200, 200, 100), 100);
        assert_eq!(s.update_scroll(40, 50, 100), 0);

        assert!(s.compose("", "かん", 1, 20));
        assert_eq!(s.preedit_span(), Some(4..10));
        assert!(s.cancel_preedit());
        assert_eq!(s.text, "ABCz");
    }
}
