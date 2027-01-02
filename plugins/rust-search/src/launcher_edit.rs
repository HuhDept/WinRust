//! Search card input backed by `winrust_common::text_field::TextField` with UTF-16 positions for Win32 rendering and IME.
use super::*;
use winrust_common::text_field::TextField;

pub(super) const HISTORY_H: i32 = 36;

#[derive(Clone, Default)]
pub(super) struct Edit {
    pub(super) field: TextField,
    synced: bool,
    pub(super) drag: bool,
    pub(super) offset: i32,
    pub(super) history: Vec<String>,
    pub(super) composing: Option<Composing>,
}

/// UTF-16 range of the active IME preedit text in `St::text`, mirrored from `TextField::preedit_span`.
#[derive(Clone, Default)]
pub(super) struct Composing {
    pub(super) shown: std::ops::Range<usize>,
}

pub(super) fn history_h(s: &St) -> i32 {
    if s.run || s.edit.history.is_empty() { 0 } else { HISTORY_H }
}

pub(super) fn chip(i: usize, n: usize, scale: f32) -> RECT {
    let p = |v: i32| (v as f32 * scale).round() as i32;
    let w = ((W - 28) / n as i32).min(192);
    RECT { left: p(14 + i as i32 * w), right: p(14 + (i as i32 + 1) * w - 5), top: p(9), bottom: p(35) }
}

fn utf16_to_byte(s: &str, u16_pos: usize) -> usize {
    let mut seen = 0;
    for (b, c) in s.char_indices() {
        if seen >= u16_pos {
            return b;
        }
        seen += c.len_utf16();
    }
    s.len()
}

fn byte_to_utf16(s: &str, byte_pos: usize) -> usize {
    let mut p = byte_pos.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    s[..p].encode_utf16().count()
}

fn truncate_utf16(s: &str, max_u16: usize) -> &str {
    let mut used = 0;
    for (b, c) in s.char_indices() {
        let n = c.len_utf16();
        if used + n > max_u16 {
            return &s[..b];
        }
        used += n;
    }
    s
}

impl St {
    fn field_in_sync(&self) -> bool {
        self.edit.synced && self.edit.field.text.encode_utf16().eq(self.text.iter().copied())
    }

    fn sync_to_field(&mut self) {
        if !self.field_in_sync() {
            let text = String::from_utf16_lossy(&self.text);
            let len = text.len();
            self.edit.field.text = text;
            self.edit.field.caret = len;
            self.edit.field.anchor = if self.all { 0 } else { len };
            self.edit.field.offset = self.edit.offset;
            self.edit.composing = None;
            self.edit.synced = true;
        } else if self.all && !self.edit.field.text.is_empty() {
            self.edit.field.anchor = 0;
            self.edit.field.caret = self.edit.field.text.len();
        }
    }

    fn sync_from_field(&mut self) {
        self.text = self.edit.field.text.encode_utf16().collect();
        self.edit.offset = self.edit.field.offset;
        self.edit.composing = self.edit.field.preedit_span().map(|r| Composing {
            shown: byte_to_utf16(&self.edit.field.text, r.start)..byte_to_utf16(&self.edit.field.text, r.end),
        });
        self.edit.synced = true;
    }

    pub(super) fn cursor(&self) -> usize {
        if !self.field_in_sync() {
            return self.text.len();
        }
        byte_to_utf16(&self.edit.field.text, self.edit.field.caret).min(self.text.len())
    }

    pub(super) fn range(&self) -> std::ops::Range<usize> {
        if self.all {
            return 0..self.text.len();
        }
        if !self.field_in_sync() {
            let end = self.text.len();
            return end..end;
        }
        let r = self.edit.field.range();
        byte_to_utf16(&self.edit.field.text, r.start)..byte_to_utf16(&self.edit.field.text, r.end)
    }

    pub(super) fn selected(&self) -> String {
        String::from_utf16_lossy(&self.text[self.range()])
    }

    pub(super) fn position(&mut self, i: usize, shift: bool) {
        self.sync_to_field();
        let byte_pos = utf16_to_byte(&self.edit.field.text, i);
        self.edit.field.set_position(byte_pos, shift);
        self.all = false;
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
    }

    pub(super) fn reset_edit(&mut self, all: bool) {
        self.sync_to_field();
        self.edit.drag = false;
        self.edit.field.offset = 0;
        if all && !self.edit.field.text.is_empty() {
            self.edit.field.select_all();
            self.all = true;
        } else {
            self.edit.field.move_end(false);
            self.all = false;
        }
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
    }

    fn max_units(&self) -> usize {
        if self.run { 2048 } else { 200 }
    }

    /// How many UTF-16 code units may take the place of the selection.
    fn room(&self) -> usize {
        self.max_units().saturating_sub(self.text.len() - self.range().len())
    }

    /// The first line with something on it, cut to what the field takes; control chars (including tabs) become spaces.
    pub(super) fn paste(&mut self, text: &str) -> bool {
        self.sync_to_field();
        let Some(line) = text.lines().find(|l| !l.trim().is_empty()) else { return false };
        let clean: String = line.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }).collect();
        let fit = truncate_utf16(&clean, self.room());
        if fit.is_empty() {
            return false;
        }
        let r = self.edit.field.range();
        let changed = self.edit.field.replace(r, fit, usize::MAX);
        self.all = false;
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
        changed
    }

    /// A step of the input method: `result` is confirmed, `unfinished` with its caret takes the place of the unfinished text
    /// before it. True when the text in the field changed.
    pub(super) fn compose_str(&mut self, result: &str, unfinished: &str, caret: usize) -> bool {
        self.sync_to_field();
        let before = self.edit.field.text.clone();
        self.edit.field.cancel_preedit();
        let base_u16 = self.edit.field.text.encode_utf16().count();
        let sel_u16 = self.edit.field.selected_text().encode_utf16().count();
        let room_res = self.max_units().saturating_sub(base_u16 - sel_u16);
        let res_clean: String = result.chars().filter(|c| !c.is_control()).collect();
        let res_fit = truncate_utf16(&res_clean, room_res);
        let after_res_u16 = base_u16 - sel_u16 + res_fit.encode_utf16().count();
        let room_pre = self.max_units().saturating_sub(after_res_u16);
        let pre_clean: String = unfinished.chars().filter(|c| !c.is_control()).collect();
        let pre_fit = truncate_utf16(&pre_clean, room_pre);
        let _ = self.edit.field.compose(res_fit, pre_fit, caret, usize::MAX);
        self.all = self.edit.field.has_selection() && self.edit.field.range() == (0..self.edit.field.text.len());
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
        self.edit.field.text != before
    }

    #[cfg(test)]
    pub(super) fn compose(&mut self, result: &[u16], unfinished: &[u16], caret: usize) -> bool {
        self.compose_str(&String::from_utf16_lossy(result), &String::from_utf16_lossy(unfinished), caret)
    }

    pub(super) fn replace_edit(&mut self, v: &[u16]) -> bool {
        self.sync_to_field();
        if v.len() > self.room() && !v.is_empty() {
            return false;
        }
        let s = String::from_utf16_lossy(v);
        let r = self.edit.field.range();
        let changed = self.edit.field.replace(r, &s, usize::MAX);
        self.all = false;
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
        changed || v.is_empty()
    }

    pub(super) fn navigate(&mut self, key: u16, shift: bool, ctrl: bool) {
        self.sync_to_field();
        match key {
            VK_HOME => self.edit.field.move_home(shift),
            VK_END => self.edit.field.move_end(shift),
            VK_LEFT => self.edit.field.move_left(ctrl, shift),
            VK_RIGHT => self.edit.field.move_right(ctrl, shift),
            _ => return,
        }
        self.all = false;
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
    }

    /// A double click: the word at the caret, or the run of spaces or signs there.
    pub(super) fn select_word(&mut self) {
        self.sync_to_field();
        self.edit.field.select_word();
        self.all = false;
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
    }

    pub(super) fn erase(&mut self, forward: bool, word: bool) {
        self.sync_to_field();
        if forward {
            self.edit.field.delete_forward(word, usize::MAX);
        } else {
            self.edit.field.delete_back(word, usize::MAX);
        }
        self.all = false;
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
    }

    pub(super) fn undo(&mut self) -> bool {
        self.sync_to_field();
        if !self.edit.field.undo() {
            return false;
        }
        self.all = false;
        self.caret = true;
        self.pending_input = None;
        self.sync_from_field();
        true
    }

    pub(super) fn update_scroll(&mut self, caret: i32, total: i32, width: i32) -> i32 {
        self.edit.field.offset = self.edit.offset;
        let next = self.edit.field.update_scroll(caret, total, width);
        self.edit.offset = next;
        next
    }

    pub(super) fn remember(&mut self) {
        if self.run {
            return;
        }
        let v = String::from_utf16_lossy(if self.rename.is_some() { &self.saved } else { &self.text });
        if v.trim().is_empty() {
            return;
        }
        self.edit.history.retain(|item| item != &v);
        self.edit.history.insert(0, v);
        self.edit.history.truncate(6);
    }

    pub(super) fn restore_query(&mut self) {
        self.text = if self.run { vec![] } else { self.edit.history.first().map(|q| q.encode_utf16().collect()).unwrap_or_default() };
        self.reset_edit(true);
    }
}

pub(super) unsafe fn positions(dc: HDC, font: isize, text: &[u16]) -> Vec<i32> {
    let old = SelectObject(dc, font as _);
    let mut widths = vec![0; text.len() + 1];
    let mut size = SIZE::default();
    if !text.is_empty() {
        GetTextExtentExPointW(dc, text.as_ptr(), text.len() as i32, i32::MAX, null_mut(), widths[1..].as_mut_ptr(), &mut size);
    }
    SelectObject(dc, old);
    widths
}

pub(super) unsafe fn press(h: HWND, x: i32, y: i32, drag: bool) -> bool {
    if st(|s| s.menu.is_some() || s.purge.is_some()) {
        return false;
    }
    if !drag {
        finish_ime(h);
    }
    let dc = GetDC(h);
    let mut changed = false;
    let ok = st(|s| {
        let p = |v: i32| (v as f32 * s.scale).round() as i32;
        let top = p(history_h(s));
        if !drag && y < top {
            if s.rename.is_none() {
                for (i, query) in s.edit.history.iter().enumerate() {
                    if PtInRect(&chip(i, s.edit.history.len(), s.scale), POINT { x, y }) != 0 {
                        s.text = query.encode_utf16().collect();
                        s.reset_edit(true);
                        changed = true;
                        break;
                    }
                }
            }
            return true;
        }
        if !drag && y >= top + p(INPUT_H) {
            return false;
        }
        let widths = positions(dc, s.fonts[F_INPUT], &s.text);
        let x = x - p(58) + s.edit.offset;
        let stops: Vec<(usize, i32)> = (0..widths.len())
            .filter(|&j| j == s.text.len() || !(0xdc00..0xe000).contains(&s.text[j]))
            .map(|j| (j, widths[j]))
            .collect();
        let i = TextField::nearest_boundary(&stops, x).unwrap_or(0);
        s.position(i, drag || GetKeyState(VK_SHIFT as i32) < 0);
        s.edit.drag = true;
        true
    });
    ReleaseDC(h, dc);
    if changed {
        text_changed(h);
    }
    if ok {
        if !drag && st(|s| s.edit.drag) {
            SetCapture(h);
        }
        ime_follow(h);
        InvalidateRect(h, null(), 0);
    }
    ok
}

/// The second press of a double click. Outside the text it is one more press.
pub(super) unsafe fn press_word(h: HWND, x: i32, y: i32) {
    if press(h, x, y, false) && st(|s| s.edit.drag) {
        ReleaseCapture(); // a hand that shakes must not drag the selection away from the word
        st(|s| s.select_word());
        ime_follow(h);
        InvalidateRect(h, null(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_takes_the_first_line_and_what_fits() {
        let pasted = |s: &mut St, text: &str| (s.paste(text), String::from_utf16_lossy(&s.text));
        let mut s = St::default();
        assert_eq!(pasted(&mut s, "\r\n  \r\nreport\t2024\r\nmore"), (true, "report 2024".into()));
        assert_eq!(pasted(&mut s, " \n"), (false, "report 2024".into()));
        s.reset_edit(true);
        assert_eq!(pasted(&mut s, &"x".repeat(300)), (true, "x".repeat(200)));
        assert!(!s.paste("y"), "full");
        s.reset_edit(true);
        assert_eq!(pasted(&mut s, &format!("{}😀", "x".repeat(199))), (true, "x".repeat(199)));
        s.run = true;
        assert_eq!(pasted(&mut s, &"y".repeat(300)).1.len(), 499);
    }

    #[test]
    fn an_unfinished_word_stands_in_the_field_until_confirmed_or_cancelled() {
        let u = |t: &str| t.encode_utf16().collect::<Vec<_>>();
        let text = |s: &St| String::from_utf16_lossy(&s.text);
        let mut s = St { text: u("a old b"), ..St::default() };
        s.position(2, false);
        s.position(5, true); // "old" is selected
        assert!(s.compose(&[], &u("tie"), 3) && s.compose(&[], &u("tiếng"), 5));
        assert_eq!((text(&s).as_str(), s.cursor(), s.edit.composing.as_ref().unwrap().shown.clone()), ("a tiếng b", 7, 2..7));
        assert!(!s.compose(&[], &u("tiếng"), 1), "only the caret moved");
        assert_eq!(s.cursor(), 3);
        assert!(s.compose(&[], &[], 0)); // cancelled
        assert_eq!((text(&s).as_str(), s.selected().as_str()), ("a old b", "old"));
        assert!(!s.compose(&[], &[], 0), "the end of a composition that is over");

        s.compose(&[], &u("한"), 1);
        assert!(s.compose(&u("한"), &u("그"), 1)); // Korean: one syllable confirmed, the next begun
        assert!(s.compose(&u("글"), &[], 0));
        assert_eq!((text(&s).as_str(), s.cursor(), s.edit.composing.is_none()), ("a 한글 b", 4, true));

        s.compose(&[], &u("x"), 1);
        s.position(0, false); // a click elsewhere keeps the text
        assert!(!s.compose(&[], &[], 0));
        assert_eq!(text(&s), "a 한글x b");
        s.reset_edit(true);
        s.compose(&[], &u(&"y".repeat(300)), 300);
        assert_eq!((s.text.len(), s.cursor()), (200, 200));
    }

    #[test]
    fn a_double_click_selects_the_word_under_it() {
        let mut s = St { text: "my report_2.pdf 𠀀中 😀 ".encode_utf16().collect(), ..St::default() };
        for (caret, word) in [(0, "my"), (1, "my"), (2, "my"), (3, "report_2"), (11, "report_2"), (12, "pdf"), (16, "𠀀中"), (19, "𠀀中"), (20, "😀")] {
            s.position(caret, false);
            s.select_word();
            assert_eq!(s.selected(), word, "{caret}");
        }
        s.text.clear();
        s.select_word();
        assert!(s.range().is_empty());
    }

    #[test]
    fn selected_text_and_reopened_history_use_utf16_boundaries() {
        let mut s = St::default();
        for q in ["100", "20", "100"] {
            s.text = q.encode_utf16().collect();
            s.remember();
        }
        assert_eq!(s.edit.history, ["100", "20"]);
        s.restore_query();
        assert_eq!(s.selected(), "100");
        s.replace_edit(&"中😀文".encode_utf16().collect::<Vec<_>>());
        s.navigate(VK_LEFT, false, false);
        s.navigate(VK_LEFT, true, false);
        assert_eq!(s.selected(), "😀");
        s.erase(false, false);
        assert_eq!(String::from_utf16_lossy(&s.text), "中文");
        s.run = true;
        s.restore_query();
        assert!(s.text.is_empty());
        s.text = "private run command".encode_utf16().collect();
        s.remember();
        assert_eq!(s.edit.history, ["100", "20"]);
    }

    #[test]
    fn ctrl_z_undo_restores_previous_edits_and_selection() {
        let mut s = St::default();
        assert!(!s.undo());
        assert!(s.paste("alpha beta"));
        s.erase(false, true);
        assert_eq!(String::from_utf16_lossy(&s.text), "alpha ");
        assert!(s.undo());
        assert_eq!(String::from_utf16_lossy(&s.text), "alpha beta");
        assert!(s.undo());
        assert!(s.text.is_empty());
        assert!(!s.undo());
    }
}
