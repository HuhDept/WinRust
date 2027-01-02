//! Single-line editing shared by settings search, look names, import codes and screenshot prefixes.
use super::*;
use std::{ops::{Deref, DerefMut}, time::{Duration, Instant}};
use winrust_common::text_field::TextField;

#[derive(Default)]
pub(super) struct Line {
    field: TextField,
    stops: Vec<(usize, i32)>, // UTF-8 boundary and client x at the last paint
    last_click: Option<(Instant, i32)>,
}

impl Deref for Line {
    type Target = TextField;
    fn deref(&self) -> &Self::Target { &self.field }
}

impl DerefMut for Line {
    fn deref_mut(&mut self) -> &mut Self::Target { &mut self.field }
}

impl Line {
    pub(super) fn selected(text: String) -> Self {
        Self { field: TextField::from_parts(text, None), ..Self::default() }
    }

    pub(super) fn character(&mut self, unit: u16, limit: usize) {
        if self.field.push_utf16(unit, limit) {
            self.stops.clear();
        }
    }

    fn paste(&mut self, pasted: &str, mode: Option<FieldMode>, limit: usize) {
        if self.field.paste(pasted, matches!(mode, Some(FieldMode::Import)), limit) {
            self.stops.clear();
        }
    }

    fn copy(&mut self, cut: bool, write: impl FnOnce(&str) -> bool) {
        if self.field.copy_with(cut, write) && cut {
            self.stops.clear();
        }
    }

    pub(super) unsafe fn key(&mut self, h: HWND, vk: u16, mode: Option<FieldMode>, limit: usize) -> bool {
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0;
        let shift = GetKeyState(VK_SHIFT as i32) < 0;
        match vk {
            VK_LEFT => self.field.move_left(ctrl, shift),
            VK_RIGHT => self.field.move_right(ctrl, shift),
            VK_HOME => self.field.move_home(shift),
            VK_END => self.field.move_end(shift),
            VK_BACK => {
                if self.field.delete_back(ctrl, limit) {
                    self.stops.clear();
                }
            }
            VK_DELETE => {
                if self.field.delete_forward(ctrl, limit) {
                    self.stops.clear();
                }
            }
            VK_A if ctrl => self.field.select_all(),
            VK_C | VK_X if ctrl => self.copy(vk == VK_X, |s| hist::set_text(h, s)),
            VK_V if ctrl => {
                if let Some(pasted) = hist::get_text_capped(h, 2048) {
                    self.paste(&pasted, mode, limit);
                }
            }
            VK_Z if ctrl => {
                if self.field.undo() {
                    self.stops.clear();
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn point(&mut self, x: i32, extend: bool) {
        if let Some(to) = TextField::nearest_boundary(&self.stops, x) {
            self.field.set_position(to, extend);
            if !extend {
                let (dbl_ms, slop) = unsafe {
                    (
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() as u64,
                        (GetSystemMetrics(SM_CXDOUBLECLK) / 2).max(2),
                    )
                };
                let now = Instant::now();
                if self.last_click.is_some_and(|(t, lx)| now.duration_since(t) <= Duration::from_millis(dbl_ms) && (x - lx).abs() <= slop) {
                    self.field.select_word();
                    self.last_click = None;
                } else {
                    self.last_click = Some((now, x));
                }
            }
        }
    }

    // Measure and draw with the same selected GDI font. Advances are per UTF-16 code unit,
    // but a mouse press must land on a whole character, including a surrogate pair.
    pub(super) unsafe fn draw(&mut self, dc: HDC, rect: RECT) {
        let p = pal();
        let units: Vec<u16> = self.field.text.encode_utf16().collect();
        let mut dx = vec![0; units.len() + 1];
        if !units.is_empty() {
            GetTextExtentExPointW(dc, units.as_ptr(), units.len() as i32, i32::MAX, null_mut(), dx[1..].as_mut_ptr(), &mut SIZE::default());
        }
        self.stops.clear();
        let mut n = 0;
        for (i, c) in self.field.text.char_indices() {
            self.stops.push((i, dx[n]));
            n += c.len_utf16();
        }
        self.stops.push((self.field.text.len(), dx[n]));
        let at = |i| self.stops.iter().find(|(b, _)| *b == i).map_or(0, |&(_, x)| x);
        let (a, b) = (at(self.field.anchor), at(self.field.caret));
        let room = (rect.right - rect.left - sc(2)).max(1);
        let offset = self.field.update_scroll(b, dx[n], room);
        let x = rect.left - offset;
        for (_, px) in &mut self.stops {
            *px += x;
        }
        let saved = SaveDC(dc);
        IntersectClipRect(dc, rect.left, rect.top, rect.right, rect.bottom);
        let mid = (rect.top + rect.bottom) / 2;
        if a != b {
            fill(dc, RECT { left: x + a.min(b), right: x + a.max(b), top: mid - sc(11), bottom: mid + sc(11) }, mix(p.bg, p.accent, 0.45), sc(4));
        }
        if n > 0 {
            SetTextColor(dc, p.text);
            DrawTextW(dc, units.as_ptr(), n as i32, &mut RECT { left: x, right: x + dx[n] + sc(5), ..rect }, DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        fill(dc, RECT { left: x + b, right: x + b + sc(2), top: mid - sc(9), bottom: mid + sc(9) }, p.accent, 0);
        RestoreDC(dc, saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversed_drag_copy_cut_and_undo_preserve_utf8_boundaries() {
        let mut line = Line::selected("A中🙂B".into());
        line.stops = vec![(0, 10), (1, 20), (4, 35), (8, 50), (9, 60)];
        line.point(51, false);
        line.point(19, true);
        assert_eq!(&line.text[line.range()], "中🙂");
        let mut copied = String::new();
        line.copy(false, |s| { copied = s.into(); true });
        assert_eq!(copied, "中🙂");
        line.copy(true, |_| false);
        assert_eq!(line.text, "A中🙂B"); // clipboard busy
        line.copy(true, |_| true);
        assert_eq!(line.text, "AB");
        line.undo();
        assert_eq!((line.anchor, line.caret), (8, 1));
        line.character('文' as u16, 60);
        assert_eq!(line.text, "A文B");
    }

    #[test]
    fn pastes_keep_field_rules_and_count_characters_after_replacement() {
        let mut line = Line::selected("old".into());
        line.paste(" 外\t观\n名 ", Some(FieldMode::Rename(0)), 60);
        assert_eq!(line.text, " 外 观 名 ");
        line.undo();
        line.paste("雨\t100%\n", Some(FieldMode::ShotPrefix), 60);
        assert_eq!(line.text, "雨 100% ");
        line.undo();
        line.paste(" A\tB\r\nC ", Some(FieldMode::Import), 1024);
        assert_eq!(line.text, "ABC");
        line.paste(&"ü".repeat(1024), Some(FieldMode::Import), 1024);
        assert_eq!(line.text.chars().count(), 1024);
        let mut name = Line::selected("中".repeat(60));
        name.set_position(3, false);
        name.set_position(6, true);
        name.paste("XY", Some(FieldMode::Rename(0)), 60);
        assert_eq!(name.text, format!("中X{}", "中".repeat(58)));
    }

    #[test]
    fn search_accepts_surrogate_pairs_and_clears_undo_with_the_query() {
        let mut line = Line::default();
        for unit in format!("{}🙂X", "中".repeat(63)).encode_utf16() {
            line.character(unit, 64);
        }
        assert!(line.text.ends_with('🙂'));
        assert_eq!(line.text.chars().count(), 64);
        line.undo();
        assert_eq!(line.text, "中".repeat(63));
        Q.set(line);
        Q.take();
        Q.with_borrow_mut(|q| {
            q.undo();
            assert!(q.text.is_empty());
        });
    }

    #[test]
    fn double_click_and_word_navigation_use_shared_core() {
        let mut line = Line::selected("alpha beta".into());
        line.stops = vec![(0, 0), (5, 30), (6, 36), (10, 60)];
        line.point(10, false);
        line.point(10, false);
        assert_eq!(line.selected_text(), "alpha");
        line.delete_back(true, 64);
        assert_eq!(line.text, " beta");
        line.undo();
        assert_eq!(line.text, "alpha beta");
    }
}
