//! Native child edits inside the painted settings rows.
use super::*;
use windows::Win32::UI::Controls::{EM_EMPTYUNDOBUFFER, EM_GETSEL, EM_LIMITTEXT, EM_REPLACESEL, EM_SCROLLCARET, EM_SETSEL, EM_UNDO};

#[derive(Default)]
pub(super) struct Editor {
    hwnd: HWND,
    bounds: Option<(i32, i32, i32, i32)>,
}

impl Win {
    pub(super) unsafe fn resize_client(&mut self) {
        unsafe {
            let mut rect = RECT::default();
            if GetClientRect(self.hwnd, &mut rect).is_ok() {
                self.w = rect.right as f64 / self.scale;
                self.h = rect.bottom as f64 / self.scale;
                if self.w > 0.0 { self.layout(); }
            }
        }
    }

    pub(super) unsafe fn create_editors(&mut self, inst: HINSTANCE) {
        unsafe {
            for i in 0..self.items.len() {
                let Kind::Write(key, limit) = self.items[i].kind else { continue };
                let text = HSTRING::from(display_text(key, &self.text(key)));
                let style = WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
                let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), &text, style, 0, 0, 0, 0,
                    Some(self.hwnd), None, Some(inst), None) else { continue };
                let units = if key == "anel_texto" { limit * 2 } else { limit };
                SendMessageW(hwnd, EM_LIMITTEXT, Some(WPARAM(units)), None);
                let _ = SetWindowSubclass(hwnd, Some(proc), 1, 0);
                winrust_common::edits::attach(hwnd.0 as _);
                self.items[i].edit.hwnd = hwnd;
            }
            self.update_edit_font();
        }
    }

    pub(super) unsafe fn update_edit_font(&mut self) {
        unsafe {
            let face = HSTRING::from(self.font.as_str());
            let font = CreateFontW(-(14.0 * self.scale).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, &face);
            if font.0.is_null() { return }
            for it in &self.items {
                if !it.edit.hwnd.0.is_null() {
                    SendMessageW(it.edit.hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
                }
            }
            let old = std::mem::replace(&mut self.edit_font, font);
            if !old.0.is_null() { let _ = DeleteObject(old.into()); }
        }
    }

    pub(super) unsafe fn position_editors(&mut self) {
        unsafe {
            for i in 0..self.items.len() {
                let hwnd = self.items[i].edit.hwnd;
                if hwnd.0.is_null() { continue }
                let rect = self.control(i);
                let bounds = if self.drop.is_none() { visible_bounds(rect, self.h, self.scale) } else { None };
                if bounds == self.items[i].edit.bounds { continue }
                self.items[i].edit.bounds = bounds;
                if let Some((x, y, w, h)) = bounds {
                    let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                } else {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    if GetFocus() == hwnd { let _ = SetFocus(Some(self.hwnd)); }
                }
            }
        }
    }

    pub(super) unsafe fn focus_editor(&self) {
        unsafe {
            let editor = self.focus.map(|i| &self.items[i].edit);
            let target = editor.filter(|ed| ed.visible()).map_or(self.hwnd, |ed| ed.hwnd);
            if GetFocus() != target { let _ = SetFocus(Some(target)); }
        }
    }

    pub(super) unsafe fn sync_editors(&self) {
        unsafe {
            for it in &self.items {
                if let Kind::Write(key, _) = it.kind && !it.edit.hwnd.0.is_null() {
                    let text = display_text(key, &self.text(key));
                    if read(it.edit.hwnd) != text {
                        let _ = SetWindowTextW(it.edit.hwnd, &HSTRING::from(text));
                    }
                }
            }
        }
    }

    pub(super) unsafe fn edit_command(&mut self, wp: WPARAM, lp: LPARAM) -> bool {
        unsafe {
            let hwnd = HWND(lp.0 as _);
            if hwnd.0.is_null() { return false }
            let Some(i) = self.items.iter().position(|it| it.edit.hwnd == hwnd) else { return false };
            match (wp.0 >> 16) as u32 {
                EN_SETFOCUS => {
                    self.focus = Some(i);
                    self.keys = false;
                }
                EN_KILLFOCUS => {}
                EN_CHANGE => {
                    if !winrust_common::edits::is_composing(hwnd.0 as _) {
                        let value = match self.items[i].kind {
                            Kind::Write("anel_texto", limit) => ring_value(hwnd, limit),
                            _ => read(hwnd),
                        };
                        self.write(i, value);
                    }
                }
                _ => return false,
            }
            true
        }
    }

    pub(super) unsafe fn edit_colors(&self, dc: HDC) -> LRESULT {
        unsafe {
            let (bg, text) = if self.dark { (0x002d2d2d, 0x00ffffff) } else { (0x00fdfdfd, 0x001b1b1b) };
            SetBkColor(dc, COLORREF(bg));
            SetTextColor(dc, COLORREF(text));
            SetDCBrushColor(dc, COLORREF(bg));
            LRESULT(GetStockObject(DC_BRUSH).0 as isize)
        }
    }
}

pub(super) unsafe fn destroy(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if super::hwnd() == Some(hwnd) && let Some(w) = WIN.take() {
            w.flush_all();
            if !w.edit_font.0.is_null() { let _ = DeleteObject(w.edit_font.into()); }
        }
        DefWindowProcW(hwnd, WM_NCDESTROY, wp, lp)
    }
}

impl Editor {
    pub(super) fn visible(&self) -> bool { self.bounds.is_some() }
}

pub(super) fn display_text(key: &str, s: &str) -> String {
    if key == "fundo_cor" && s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!("#{s}")
    } else {
        s.to_owned()
    }
}

fn visible_bounds((x, y, w, h): (f64, f64, f64, f64), view_h: f64, scale: f64) -> Option<(i32, i32, i32, i32)> {
    let px = |n: f64| (n * scale).round() as i32;
    let top = y + (h - 20.0) / 2.0;
    (top >= 0.0 && top + 20.0 <= view_h && w > 22.0).then(|| (px(x + 11.0), px(top), px(w - 22.0), px(20.0)))
}

fn scalar_overflow(value: &str, limit: usize, caret: usize) -> Option<std::ops::Range<usize>> {
    let excess = value.chars().count().saturating_sub(limit);
    if excess == 0 { return None }
    // Drop the excess at the end of the insertion, keeping any existing suffix.
    let mut units = 0;
    let before_caret = value.chars().take_while(|ch| {
        units += ch.len_utf16();
        units <= caret
    }).count();
    let start = before_caret.saturating_sub(excess);
    let offset = |index| value.char_indices().nth(index).map_or(value.len(), |(i, _)| i);
    Some(offset(start)..offset(start + excess))
}

unsafe fn ring_value(hwnd: HWND, limit: usize) -> String {
    unsafe {
        let mut value = read(hwnd);
        let mut caret = 0u32;
        SendMessageW(hwnd, EM_GETSEL, None, Some(LPARAM(&mut caret as *mut u32 as isize)));
        let Some(excess) = scalar_overflow(&value, limit, caret as usize) else { return value };
        let start = value[..excess.start].encode_utf16().count();
        let end = start + value[excess.clone()].encode_utf16().count();
        value.replace_range(excess, "");
        // Keep the accepted portion as a single undoable edit.
        if SendMessageW(hwnd, EM_UNDO, None, None).0 != 0 {
            if read(hwnd) != value {
                let text = HSTRING::from(&value);
                SendMessageW(hwnd, EM_SETSEL, None, Some(LPARAM(-1)));
                SendMessageW(hwnd, EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(text.as_ptr() as isize)));
            } else {
                SendMessageW(hwnd, EM_EMPTYUNDOBUFFER, None, None);
            }
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(start)), Some(LPARAM(start as isize)));
            SendMessageW(hwnd, EM_SCROLLCARET, None, None);
        } else {
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(start)), Some(LPARAM(end as isize)));
            SendMessageW(hwnd, EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(w!("").0 as isize)));
        }
        value
    }
}

unsafe fn read(hwnd: HWND) -> String {
    unsafe {
        let mut buffer = vec![0u16; GetWindowTextLengthW(hwnd).max(0) as usize + 1];
        let n = GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..n])
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    unsafe {
        // Let the parent's list handle navigation and scrolling; leave editing to the child control.
        match (msg, VIRTUAL_KEY(wp.0 as u16)) {
            (WM_KEYDOWN, VK_TAB | VK_PRIOR | VK_NEXT) | (WM_MOUSEWHEEL, _)
                if !winrust_common::edits::is_composing(hwnd.0 as _) =>
            {
                if let Ok(parent) = GetParent(hwnd) {
                    return SendMessageW(parent, msg, Some(wp), Some(lp));
                }
            }
            (WM_CHAR, _) if matches!(wp.0, 9 | 13 | 27) && !winrust_common::edits::is_composing(hwnd.0 as _) => return LRESULT(0),
            (WM_IME_ENDCOMPOSITION, _) => {
                let result = DefSubclassProc(hwnd, msg, wp, lp);
                if let Ok(parent) = GetParent(hwnd) {
                    SendMessageW(parent, WM_COMMAND, Some(WPARAM((EN_CHANGE as usize) << 16)), Some(LPARAM(hwnd.0 as isize)));
                }
                return result;
            }
            (WM_NCDESTROY, _) => { let _ = RemoveWindowSubclass(hwnd, Some(proc), id); }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_color_formats_and_partial_edits_keep_their_text() {
        assert_eq!(display_text("fundo_cor", "3B82F6"), "#3B82F6");
        assert_eq!(display_text("fundo_cor", "#3B82F6"), "#3B82F6");
        assert_eq!(display_text("fundo_cor", "3B82"), "3B82");
        assert_eq!(display_text("anel_texto", "3B82F6"), "3B82F6");
    }

    #[test]
    fn ring_text_limit_counts_scalars_and_preserves_surrogate_pairs() {
        let value = format!("{}💿extra", "🎵".repeat(59));
        let overflow = scalar_overflow(&value, 60, 125).unwrap();
        let kept = &value[..overflow.start];
        assert_eq!(kept.chars().count(), 60);
        assert_eq!(kept.encode_utf16().count(), 120);
        assert!(kept.ends_with('💿'));
        assert_eq!(scalar_overflow(kept, 60, 120), None);
        assert_eq!(scalar_overflow("a🎵💿z", 3, 5), Some(5..9));
    }

    #[test]
    fn editor_follows_the_scrolled_row_and_hides_off_screen() {
        assert_eq!(visible_bounds((170.0, -7.0, 160.0, 32.0), 400.0, 1.0), None);
        assert_eq!(visible_bounds((170.0, 294.0, 160.0, 32.0), 320.0, 1.0), Some((181, 300, 138, 20)));
        assert_eq!(visible_bounds((170.0, 295.0, 160.0, 32.0), 320.0, 1.0), None);
    }
}
