//! Single-line text input over a `Vec<u16>`: surrogate-safe editing, selection with
//! Ctrl+A/C/V/X (`CF_UNICODETEXT`), horizontal scrolling and Tab completion.
//!
//! Editing logic is pure (unit tested on any host); only `paste_from_clipboard` /
//! `copy_to_clipboard` touch the real clipboard, behind `#[cfg(windows)]`.

/// Maximum stored code units (a path or search query never needs more; guards pastes).
pub const MAX_UNITS: usize = 4096;

#[derive(Clone, Debug)]
pub struct TextInput {
    units: Vec<u16>, // UTF-16 code units, no trailing NUL
    caret: usize,    // unit index; always on a pair boundary
    anchor: usize,   // unit index of the selection anchor (== caret when nothing selected)
    scroll_px: i32,
    placeholder: String,
    completions: Vec<String>,
    tab_base: Option<(String, usize)>, // (original query, cycle position)
}

/// What a key press asks the host to do (clipboard work happens outside the pure core).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EditAction {
    /// Nothing to do.
    Idle,
    /// Consumed internally.
    Handled,
    /// Copy the selection (Ctrl+C).
    Copy(String),
    /// Cut the selection (Ctrl+X) — already removed from the buffer.
    Cut(String),
    /// Paste (Ctrl+V) — the host reads the clipboard and calls `paste_str`.
    Paste,
    /// Enter was pressed.
    Submit,
    /// Tab/Shift+Tab: navigation, not completion.
    Tab,
}

#[inline]
fn is_lead(u: u16) -> bool {
    (0xD800..=0xDBFF).contains(&u)
}

#[inline]
fn is_trail(u: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&u)
}

impl Default for TextInput {
    fn default() -> Self {
        Self::new()
    }
}

impl TextInput {
    pub fn new() -> TextInput {
        TextInput {
            units: Vec::new(),
            caret: 0,
            anchor: 0,
            scroll_px: 0,
            placeholder: String::new(),
            completions: Vec::new(),
            tab_base: None,
        }
    }

    pub fn set_placeholder(&mut self, p: &str) {
        self.placeholder = p.to_string();
    }
    pub fn placeholder(&self) -> &str {
        &self.placeholder
    }
    pub fn set_completions(&mut self, completions: Vec<String>) {
        self.completions = completions;
        self.tab_base = None;
    }

    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.units)
    }
    pub fn set_text(&mut self, s: &str) {
        self.units.clear();
        self.units.extend(s.encode_utf16().take(MAX_UNITS));
        self.caret = self.units.len();
        self.anchor = self.caret;
        self.tab_base = None;
    }
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }
    /// Code units of the current text (for `DrawTextW`-family calls, no `&str` round-trip).
    pub fn units(&self) -> &[u16] {
        &self.units
    }

    // ---- selection ----
    fn sel(&self) -> (usize, usize) {
        if self.anchor <= self.caret {
            (self.anchor, self.caret)
        } else {
            (self.caret, self.anchor)
        }
    }
    pub fn has_selection(&self) -> bool {
        self.anchor != self.caret
    }
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.units.len();
    }
    pub fn clear_selection(&mut self) {
        self.anchor = self.caret;
    }
    /// The selected units, if any.
    pub fn selected_units(&self) -> Option<&[u16]> {
        if !self.has_selection() {
            return None;
        }
        let (a, b) = self.sel();
        self.units.get(a..b)
    }
    /// The selected text as UTF-16 -> String.
    pub fn selected_text(&self) -> Option<String> {
        self.selected_units().map(String::from_utf16_lossy)
    }

    // ---- pure editing core ----
    fn delete_selection(&mut self) {
        if !self.has_selection() {
            return;
        }
        let (a, b) = self.sel();
        self.units.drain(a..b);
        self.caret = a;
        self.anchor = a;
        self.tab_base = None;
    }

    fn insert_units(&mut self, units: &[u16]) {
        self.delete_selection();
        let budget = MAX_UNITS - self.units.len();
        if budget == 0 {
            return;
        }
        let mut take = units.len().min(budget);
        // never split a surrogate pair at the budget edge
        while take > 0
            && units.get(take - 1).copied().is_some_and(is_lead)
            && !units.get(take).copied().is_none_or(is_trail)
        {
            take -= 1;
        }
        for (offset, unit) in units.iter().take(take).enumerate() {
            self.units.insert(self.caret + offset, *unit);
        }
        self.caret += take;
        self.anchor = self.caret;
        self.tab_base = None;
    }

    /// One `WM_CHAR` unit. Control characters are editing commands, surrogates arrive one unit
    /// at a time and must land next to their partner, never merged or split.
    pub fn handle_char(&mut self, unit: u16) -> EditAction {
        match unit {
            0x08 => self.backspace(),
            0x0D | 0x0A => return EditAction::Submit,
            0x16 /* ^V */ => return EditAction::Paste,
            0x03 /* ^C */ => {
                return match self.selected_text() {
                    Some(t) => EditAction::Copy(t),
                    None => EditAction::Handled,
                }
            }
            0x18 /* ^X */ => {
                return match self.cut_selected() {
                    Some(t) => EditAction::Cut(t),
                    None => EditAction::Handled,
                }
            }
            u if u < 0x20 => {} // other control chars: not text
            u => self.insert_units(&[u]),
        }
        EditAction::Handled
    }

    fn backspace(&mut self) {
        if self.has_selection() {
            self.delete_selection();
            return;
        }
        if self.caret == 0 {
            return;
        }
        let mut step = 1;
        if self
            .units
            .get(self.caret - 1)
            .copied()
            .is_some_and(is_trail)
            && self.caret >= 2
            && self.units.get(self.caret - 2).copied().is_some_and(is_lead)
        {
            // deleting a trail takes its lead with it (a pair is one character)
            step = 2;
        }
        self.units.drain(self.caret - step..self.caret);
        self.caret -= step;
        self.anchor = self.caret;
        self.tab_base = None;
    }

    fn delete_forward(&mut self) {
        if self.has_selection() {
            self.delete_selection();
            return;
        }
        if self.caret >= self.units.len() {
            return;
        }
        let mut step = 1;
        if self.units.get(self.caret).copied().is_some_and(is_lead)
            && self
                .units
                .get(self.caret + 1)
                .copied()
                .is_some_and(is_trail)
        {
            step = 2;
        }
        self.units.drain(self.caret..self.caret + step);
        self.tab_base = None;
    }

    fn move_caret(&mut self, units: isize, select: bool) {
        let mut target = self.caret as isize;
        // step over whole pairs, never into the middle of one
        let dir = units.signum();
        let mut remaining = units.abs();
        while remaining > 0 {
            let next = target + dir;
            if next < 0 || next > self.units.len() as isize {
                break;
            }
            // entering a trail from its lead in the same step: pairs move as one
            let skip_pair = match dir {
                -1 => {
                    self.units.get(next as usize).copied().is_some_and(is_trail)
                        && next >= 1
                        && self
                            .units
                            .get(next as usize - 1)
                            .copied()
                            .is_some_and(is_lead)
                }
                _ => {
                    self.units
                        .get(target as usize)
                        .copied()
                        .is_some_and(is_lead)
                        && self
                            .units
                            .get(target as usize + 1)
                            .copied()
                            .is_some_and(is_trail)
                }
            };
            target = if skip_pair { next + dir } else { next };
            remaining -= 1;
        }
        self.caret = target.clamp(0, self.units.len() as isize) as usize;
        if !select {
            self.anchor = self.caret;
        }
        self.tab_base = None;
    }

    /// `vk` is the `WM_KEYDOWN` virtual key; `ctrl`/`shift` their modifier state.
    pub fn handle_key(&mut self, vk: u16, ctrl: bool, shift: bool) -> EditAction {
        match (vk, ctrl) {
            (0x25 /* LEFT */, _) => {
                self.move_caret(-1, !shift);
                EditAction::Handled
            }
            (0x27 /* RIGHT */, _) => {
                self.move_caret(1, !shift);
                EditAction::Handled
            }
            (0x24 /* HOME */, _) => {
                self.caret = 0;
                if !shift {
                    self.anchor = 0;
                }
                self.tab_base = None;
                EditAction::Handled
            }
            (0x23 /* END */, _) => {
                self.caret = self.units.len();
                if !shift {
                    self.anchor = self.caret;
                }
                self.tab_base = None;
                EditAction::Handled
            }
            (0x2E /* DELETE */, _) => {
                self.delete_forward();
                EditAction::Handled
            }
            (0x08 /* BACK */, _) => {
                self.backspace();
                EditAction::Handled
            }
            (0x41 /* A */, true) => {
                self.select_all();
                EditAction::Handled
            }
            (0x43 /* C */, true) => match self.selected_text() {
                Some(t) => EditAction::Copy(t),
                None => EditAction::Handled,
            },
            (0x58 /* X */, true) => match self.cut_selected() {
                Some(t) => EditAction::Cut(t),
                None => EditAction::Handled,
            },
            (0x56 /* V */, true) => EditAction::Paste,
            (0x09 /* TAB */, _) => EditAction::Tab,
            _ => EditAction::Idle,
        }
    }

    fn cut_selected(&mut self) -> Option<String> {
        let text = self.selected_text()?;
        self.delete_selection();
        Some(text)
    }

    /// Host-side paste: call with the `CF_UNICODETEXT` contents.
    pub fn paste_str(&mut self, s: &str) {
        let units: Vec<u16> = s.encode_utf16().take(MAX_UNITS).collect();
        self.insert_units(&units);
    }

    // ---- Tab completion ----
    /// Cycle through completions of the query where the cycle started; `back` for Shift+Tab.
    /// Returns `true` when a completion was applied.
    pub fn tab_complete(&mut self, back: bool) -> bool {
        if self.completions.is_empty() {
            return false;
        }
        let (base, start) = match &self.tab_base {
            Some((b, prev)) => (b.clone(), Some(*prev)),
            None => (self.text(), None),
        };
        let prefix_chars = base.chars().count();
        let matches: Vec<&String> = self
            .completions
            .iter()
            .filter(|c| {
                c.chars().count() >= prefix_chars
                    && c.to_lowercase().starts_with(&base.to_lowercase())
            })
            .collect();
        if matches.is_empty() {
            self.tab_base = None;
            return false;
        }
        let len = matches.len();
        let idx = match (start, back) {
            (Some(prev), false) => (prev + 1) % len,
            (Some(prev), true) => (prev + len - 1) % len,
            (None, false) => 0,
            (None, true) => len - 1,
        };
        let chosen = matches.get(idx).map(|c| (*c).clone()).unwrap_or_default();
        self.set_text(&chosen);
        self.tab_base = Some((base, idx));
        true
    }

    // ---- horizontal scrolling ----
    pub fn scroll_px(&self) -> i32 {
        self.scroll_px
    }

    /// Device-pixel caret offset from the text origin, measured with the font selected in
    /// `hdc` (so it matches what will be painted).
    #[cfg(windows)]
    pub fn caret_x_px(&self, hdc: windows_sys::Win32::Graphics::Gdi::HDC) -> i32 {
        use windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W;
        let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
        let prefix = self.units.get(..self.caret).unwrap_or(&[]);
        if !prefix.is_empty() {
            unsafe {
                GetTextExtentPoint32W(hdc, prefix.as_ptr(), prefix.len() as i32, &mut size);
            }
        }
        size.cx
    }

    /// Keep the caret visible inside a `width`-device-pixel field; returns the new scroll.
    pub fn ensure_caret_visible(&mut self, caret_x: i32, width: i32) -> i32 {
        let margin = 2;
        if caret_x - self.scroll_px > width - margin {
            self.scroll_px = caret_x - width + margin;
        }
        if caret_x - self.scroll_px < margin {
            self.scroll_px = (caret_x - margin).max(0);
        }
        if self.scroll_px < 0 {
            self.scroll_px = 0;
        }
        self.scroll_px
    }

    /// Caret index (UTF-16 units) — used by tests and paint glue.
    pub fn caret_units(&self) -> usize {
        self.caret
    }
}

#[cfg(windows)]
impl TextInput {
    /// Read `CF_UNICODETEXT` from the clipboard; `None` when it holds no text.
    pub fn paste_from_clipboard(&mut self) -> bool {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            let handle = GetClipboardData(13) as HANDLE; // CF_UNICODETEXT
            let mut text: Option<String> = None;
            if !handle.is_null() {
                let ptr = GlobalLock(handle) as *const u16;
                if !ptr.is_null() {
                    // Walk to the NUL: no byte slices, pure unit iteration with a bound.
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 && len < MAX_UNITS {
                        len += 1;
                    }
                    let units = std::slice::from_raw_parts(ptr, len);
                    text = Some(String::from_utf16_lossy(units));
                    GlobalUnlock(handle);
                }
            }
            CloseClipboard();
            if let Some(t) = text {
                self.paste_str(&t);
                return true;
            }
            false
        }
    }

    /// Put text on the clipboard as `CF_UNICODETEXT`.
    pub fn copy_to_clipboard(text: &str) -> bool {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{
            GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
        };
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            EmptyClipboard();
            let units: Vec<u16> = text.encode_utf16().collect();
            let bytes = (units.len() + 1) * 2;
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes) as HANDLE;
            let mut ok = false;
            if !handle.is_null() {
                let ptr = GlobalLock(handle) as *mut u16;
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
                    *ptr.add(units.len()) = 0;
                    GlobalUnlock(handle);
                    ok = !SetClipboardData(13, handle).is_null();
                }
            }
            CloseClipboard();
            if !ok && !handle.is_null() {
                // SetClipboardData took ownership only on success; free on failure.
                windows_sys::Win32::Foundation::GlobalFree(handle);
            }
            ok
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_typing_and_text() {
        let mut t = TextInput::new();
        for u in "win".encode_utf16() {
            t.handle_char(u);
        }
        assert_eq!(t.text(), "win");
        t.set_text("rust");
        assert_eq!(t.text(), "rust");
        assert_eq!(t.caret_units(), t.units().len());
    }

    #[test]
    fn surrogates_stay_paired() {
        let mut t = TextInput::new();
        t.set_text("a\u{1F980}b"); // astral crab
        assert_eq!(t.text(), "a\u{1F980}b");
        // one backspace drops 'b', the next takes the whole surrogate pair
        t.handle_key(0x08, false, false);
        assert_eq!(t.text(), "a\u{1F980}");
        t.handle_key(0x08, false, false);
        assert_eq!(t.text(), "a");
        // typing the two units separately still yields one character
        let mut t2 = TextInput::new();
        t2.handle_char(0xD83E); // lead
        t2.handle_char(0xDD80); // trail
        assert_eq!(t2.text(), "\u{1F980}");
        // left arrow jumps over the pair in one step
        t2.handle_key(0x25, false, false);
        assert_eq!(t2.caret_units(), 0);
    }

    #[test]
    fn selection_copy_cut_paste() {
        let mut t = TextInput::new();
        t.set_text("hello world");
        t.select_all();
        assert_eq!(t.selected_text().as_deref(), Some("hello world"));
        assert_eq!(
            t.handle_key(0x43, true, false),
            EditAction::Copy("hello world".into())
        );
        let cut = t.handle_key(0x58, true, false);
        assert_eq!(cut, EditAction::Cut("hello world".into()));
        assert!(t.is_empty());
        t.paste_str("reborn");
        assert_eq!(t.text(), "reborn");
        // Ctrl+A then type replaces
        t.handle_key(0x41, true, false);
        t.handle_char('x' as u16);
        assert_eq!(t.text(), "x");
    }

    #[test]
    fn arrows_home_end_delete() {
        let mut t = TextInput::new();
        t.set_text("abc");
        t.handle_key(0x24, false, false); // HOME
        assert_eq!(t.caret_units(), 0);
        t.handle_key(0x27, false, false); // RIGHT
        assert_eq!(t.caret_units(), 1);
        t.handle_key(0x2E, false, false); // DELETE forward
        assert_eq!(t.text(), "bc");
        t.handle_key(0x23, false, false); // END
        assert_eq!(t.caret_units(), t.units().len());
        t.handle_key(0x08, false, false); // BACK
        assert_eq!(t.text(), "b");
    }

    #[test]
    fn max_units_never_exceeded() {
        let mut t = TextInput::new();
        t.set_text("a".repeat(MAX_UNITS + 500).as_str());
        assert_eq!(t.units().len(), MAX_UNITS);
        t.paste_str("b".repeat(MAX_UNITS).as_str());
        assert!(t.units().len() <= MAX_UNITS);
    }

    #[test]
    fn tab_complete_cycles() {
        let mut t = TextInput::new();
        t.set_completions(vec!["explorer.exe".into(), "Expedite".into()]);
        t.set_text("ex");
        assert!(t.tab_complete(false));
        assert_eq!(t.text(), "explorer.exe");
        let after_first = t.text();
        assert!(t.tab_complete(false));
        assert_ne!(t.text(), after_first);
        assert!(t.tab_complete(true)); // Shift+Tab goes back
        assert_eq!(t.text(), after_first);
        t.set_text("zz");
        assert!(!t.tab_complete(false));
    }

    #[test]
    fn scroll_follows_caret() {
        let mut t = TextInput::new();
        t.set_text("0123456789");
        // caret at the end, field too narrow -> caret pulled back into view
        let scroll = t.ensure_caret_visible(200, 100);
        assert!(200 - scroll <= 98);
        let scroll2 = t.ensure_caret_visible(5, 100);
        assert_eq!(scroll2, 3); // caret pulled back to the left margin (5 - 2)
    }

    #[test]
    fn enter_is_submit_control_chars_ignored() {
        let mut t = TextInput::new();
        assert_eq!(t.handle_char(0x0D), EditAction::Submit);
        assert_eq!(t.handle_char(0x07), EditAction::Handled); // BEL: not text
        assert!(t.is_empty());
    }
}
