//! Editing state for the single-line fields drawn by topbar.
use super::*;
use std::{collections::VecDeque, ops::Range, time::{Duration, Instant}};
use unicode_segmentation::UnicodeSegmentation;
use windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable;
use winrust_common::edits::{menu::{Command, popup}, words};

mod pointer;

const HISTORY_LIMIT: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group { Typing, Backspace, Delete, Single }

#[derive(Clone)]
struct Snapshot {
    text: String,
    caret: usize,
    anchor: usize,
}

#[derive(Clone, Default)]
pub(crate) struct Line {
    pub(crate) text: String,
    caret: usize,
    anchor: usize,
    undo: VecDeque<Snapshot>,
    redo: VecDeque<Snapshot>,
    group: Option<(Group, Instant)>,
    high: Option<u16>,
    compact_paste: bool,
    skip_brackets: bool,
    password: bool,
    pointer: pointer::View,
}

impl Line {
    pub(crate) fn selected(text: String) -> Self {
        Self { caret: text.len(), text, ..Self::default() }
    }

    pub(crate) fn password() -> Self {
        Self { password: true, ..Self::default() }
    }

    pub(super) fn compact_paste(&mut self, compact: bool) {
        self.compact_paste = compact;
    }

    pub(crate) fn skip_brackets(&mut self) {
        self.skip_brackets = true;
    }

    fn allow_char(&self, c: char) -> bool {
        !c.is_control() && !(self.skip_brackets && matches!(c, '[' | ']'))
    }

    fn range(&self) -> Range<usize> {
        let (anchor, caret) = self.selection();
        anchor.min(caret)..anchor.max(caret)
    }

    pub(crate) fn selection(&self) -> (usize, usize) {
        (self.text.floor_char_boundary(self.anchor), self.text.floor_char_boundary(self.caret))
    }

    pub(crate) fn has_selection(&self) -> bool {
        !self.range().is_empty()
    }

    pub(crate) fn insert(&mut self, text: &str, limit: usize) {
        if text.chars().any(|c| self.allow_char(c)) {
            self.replace(self.range(), text, limit, Group::Single);
        }
    }

    pub(crate) fn collapse(&mut self) {
        self.anchor = self.caret;
    }

    fn position(&mut self, to: usize, extend: bool) {
        self.caret = to;
        if !extend { self.collapse(); }
    }

    fn step(&self, right: bool, ctrl: bool) -> usize {
        let at = self.text.floor_char_boundary(self.caret);
        match (right, ctrl) {
            (true, true) => words::next(&self.text, at),
            (false, true) => words::previous(&self.text, at),
            (true, false) => self.text.grapheme_indices(true).find(|&(i, _)| i > at).map_or(self.text.len(), |(i, _)| i),
            (false, false) => self.text.grapheme_indices(true).take_while(|&(i, _)| i < at).last().map_or(0, |(i, _)| i),
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.text.clone(), caret: self.caret, anchor: self.anchor }
    }

    fn remember(stack: &mut VecDeque<Snapshot>, value: Snapshot) {
        if stack.len() == HISTORY_LIMIT { stack.pop_front(); }
        stack.push_back(value);
    }

    fn track_edit(&mut self, group: Group, extend: bool) {
        if self.password { return }
        let now = Instant::now();
        let coalesce = extend && matches!(self.group, Some((g, prev)) if g == group && now.duration_since(prev) < Duration::from_secs(1));
        if !coalesce {
            let before = self.snapshot();
            Self::remember(&mut self.undo, before);
        }
        self.group = (group != Group::Single).then_some((group, now));
        self.redo.clear();
    }

    fn replace(&mut self, range: Range<usize>, value: &str, limit: usize, group: Group) {
        let used = self.text[..range.start].chars().count() + self.text[range.end..].chars().count();
        let clean: String = value.chars().filter(|&c| self.allow_char(c)).collect();
        let mut room = limit.saturating_sub(used);
        let add = clean.graphemes(true).take_while(|g| {
            let n = g.chars().count();
            if n > room { return false }
            room -= n;
            true
        }).map(str::len).sum::<usize>();
        if add == 0 && !clean.is_empty() { return }
        let stop = range.start + add;
        if self.text[range.clone()] != clean[..add] {
            self.track_edit(group, self.range().is_empty());
            self.text.replace_range(range, &clean[..add]);
            self.pointer.stops.clear();
        } else {
            self.group = None;
        }
        // A newly inserted combining mark or ZWJ can join the clusters on either side.
        let next = if stop == 0 { 0 } else {
            self.text.grapheme_indices(true).find(|&(i, _)| i >= stop).map_or(self.text.len(), |(i, _)| i)
        };
        self.position(next, false);
    }

    fn restore(&mut self, redo: bool) {
        self.group = None;
        let saved = if redo { self.redo.pop_back() } else { self.undo.pop_back() };
        if let Some(Snapshot { text, caret, anchor }) = saved {
            let before = self.snapshot();
            Self::remember(if redo { &mut self.undo } else { &mut self.redo }, before);
            (self.text, self.caret, self.anchor) = (text, caret, anchor);
            self.pointer.stops.clear();
        }
    }

    pub(crate) fn character(&mut self, unit: u16, limit: usize) {
        self.pointer.double = None;
        if (0xd800..=0xdbff).contains(&unit) {
            self.high = Some(unit);
            return;
        }
        let units = self.high.take().filter(|_| (0xdc00..=0xdfff).contains(&unit)).into_iter().chain([unit]);
        let Some(Ok(c)) = char::decode_utf16(units).next() else { return };
        if self.allow_char(c) {
            self.replace(self.range(), c.encode_utf8(&mut [0; 4]), limit, Group::Typing);
        }
    }

    fn paste(&mut self, pasted: &str, limit: usize) {
        let add = if self.compact_paste {
            pasted.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect()
        } else if self.password {
            pasted.chars().filter(|c| !c.is_control()).collect()
        } else {
            pasted.replace("\r\n", " ").replace(['\t', '\r', '\n'], " ")
        };
        if add.chars().any(|c| self.allow_char(c)) {
            self.replace(self.range(), &add, limit, Group::Single);
        }
    }

    fn copy(&mut self, cut: bool, write: impl FnOnce(&str) -> bool) {
        if self.password { return }
        let range = self.range();
        if !range.is_empty() && write(&self.text[range.clone()]) && cut {
            self.replace(range, "", 0, Group::Single);
        }
    }

    fn clipboard_key(vk: u16, ctrl: bool, shift: bool) -> Option<Command> {
        match (vk, ctrl, shift) {
            (VK_C, true, _) | (VK_INSERT, true, false) => Some(Command::Copy),
            (VK_X, true, _) | (VK_DELETE, false, true) => Some(Command::Cut),
            (VK_V, true, _) | (VK_INSERT, false, true) => Some(Command::Paste),
            _ => None,
        }
    }

    pub(crate) fn uses_clipboard(vk: u16, ctrl: bool, shift: bool) -> bool {
        Self::clipboard_key(vk, ctrl, shift).is_some()
    }

    pub(crate) unsafe fn command(&mut self, h: HWND, command: Command, limit: usize) {
        self.high = None;
        self.pointer.double = None;
        self.group = None;
        match command {
            Command::Undo => self.restore(false),
            Command::Redo => self.restore(true),
            Command::Cut | Command::Copy => self.copy(matches!(command, Command::Cut), |s| hist::set_text(h, s)),
            Command::Paste => {
                if let Some(pasted) = hist::get_text_capped(h, limit.saturating_mul(2)) {
                    self.paste(&pasted, limit);
                }
            }
            Command::Delete => self.replace(self.range(), "", limit, Group::Single),
            Command::SelectAll => {
                self.anchor = 0;
                self.caret = self.text.len();
            }
        }
    }

    /// Only keep flags while Windows tracks the menu. A password must never leave the field.
    pub(crate) fn menu_options(&self) -> impl Fn(Command) -> bool + use<> {
        let has_selection = !self.range().is_empty();
        let (undo, redo) = (!self.undo.is_empty(), !self.redo.is_empty());
        let (password, any) = (self.password, !self.text.is_empty());
        move |command| match command {
            Command::Undo => undo,
            Command::Redo => redo,
            Command::Cut | Command::Copy => has_selection && !password,
            Command::Delete => has_selection,
            Command::Paste => unsafe { IsClipboardFormatAvailable(hist::CF_UNICODETEXT) != 0 },
            Command::SelectAll => any,
        }
    }

    /// Call outside a borrow of UI state because native popup menus and the clipboard can re-enter Win32.
    pub(crate) unsafe fn context(&mut self, h: HWND, pt: POINT, limit: usize) {
        if let Some(command) = popup(h, pt, self.menu_options()) {
            self.command(h, command, limit);
        }
    }

    pub(crate) unsafe fn input(&mut self, h: HWND, vk: u16, ctrl: bool, shift: bool, limit: usize) -> bool {
        self.pointer.double = None;
        let command = Self::clipboard_key(vk, ctrl, shift).or(match (vk, ctrl, shift) {
            (VK_A, true, _) => Some(Command::SelectAll),
            (VK_Z, true, false) => Some(Command::Undo),
            (VK_Y, true, _) | (VK_Z, true, true) => Some(Command::Redo),
            _ => None,
        });
        if let Some(command) = command {
            self.command(h, command, limit);
            return true;
        }
        let mut range = self.range();
        match vk {
            VK_LEFT | VK_RIGHT | VK_HOME | VK_END => {
                self.group = None;
                let to = match vk {
                    VK_HOME => 0,
                    VK_END => self.text.len(),
                    VK_LEFT if !ctrl && !shift && !range.is_empty() => range.start,
                    VK_RIGHT if !ctrl && !shift && !range.is_empty() => range.end,
                    _ => self.step(vk == VK_RIGHT, ctrl),
                };
                self.position(to, shift);
            }
            VK_BACK | VK_DELETE => {
                let group = if ctrl || !range.is_empty() { Group::Single } else if vk == VK_BACK { Group::Backspace } else { Group::Delete };
                if range.is_empty() {
                    if vk == VK_BACK { range.start = self.step(false, ctrl); } else { range.end = self.step(true, ctrl); }
                }
                self.replace(range, "", limit, group);
            }
            _ => return false,
        }
        self.high = None;
        true
    }
}

#[cfg(test)]
mod tests;
