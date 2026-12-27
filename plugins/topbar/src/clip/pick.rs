//! The text of the selection, read and laid over the picture: the mouse marks it from one word to another, as on a web
//! page, and only then it is copied. With Shift held at the end of a selection it is copied at once.
use super::*;
use super::text::{Fault, Word};

pub(super) const READ: u32 = WM_APP + 33;

pub(super) struct Pick {
    id: usize,
    words: Option<Result<Vec<Word>, Fault>>, // None: still being read; the places are the overlay's
    marked: Option<(usize, usize)>,          // from the word the mouse went down on to the one it is at
    press: Option<((i32, i32), usize)>,
    copy: bool, // as soon as it is read
}

/// The word nearest to `pt`: the line first, then the word in it.
fn nearest(words: &[Word], pt: (i32, i32)) -> Option<usize> {
    let away = |a: i32, b: i32, v: i32| (a - v).max(v - b + 1).max(0);
    (0..words.len()).min_by_key(|&i| (away(words[i].at.top, words[i].at.bottom, pt.1), words[i].line, away(words[i].at.left, words[i].at.right, pt.0)))
}

/// Chinese and Japanese have no spaces between words.
fn spaceless(c: char) -> bool { matches!(c, '\u{3000}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}') }

fn joined(words: &[Word]) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if let Some(last) = i.checked_sub(1).map(|p| &words[p]) {
            if last.line != w.line {
                out.push_str("\r\n");
            } else if !(last.text.chars().last().is_some_and(spaceless) && w.text.chars().next().is_some_and(spaceless)) {
                out.push(' ');
            }
        }
        out.push_str(&w.text);
    }
    out
}

/// The glyph and the label of the two buttons under the read text: mark all of it (`all`), copy it.
pub(super) fn button(all: bool) -> (&'static str, &'static str) {
    if all {
        ("\u{E8B3}", t!("Выделить всё", "Select all", ar: "تحديد الكل", ja: "すべて選択", pt: "Selecionar tudo", zh: "全选", cs: "Vybrat vše", es: "Seleccionar todo", de: "Alles auswählen", fr: "Tout sélectionner", tr: "Tümünü seç", tw: "全選", ko: "모두 선택", uk: "Виділити все", pl: "Zaznacz wszystko"))
    } else {
        ("\u{E8C8}", t!("Копировать", "Copy", ar: "نسخ", ja: "コピー", pt: "Copiar", zh: "复制", cs: "Kopírovat", es: "Copiar", de: "Kopieren", fr: "Copier", tr: "Kopyala", tw: "複製", ko: "복사", uk: "Копіювати", pl: "Kopiuj"))
    }
}

impl Pick {
    fn words(&self) -> &[Word] {
        match &self.words { Some(Ok(words)) => words, _ => &[] }
    }

    fn range(&self) -> Option<std::ops::RangeInclusive<usize>> {
        self.marked.map(|(a, b)| a.min(b)..=a.max(b))
    }

    /// What is marked, or everything.
    fn text(&self) -> String {
        joined(self.range().map_or(self.words(), |r| &self.words()[r]))
    }

    pub(super) fn pressed(&self) -> bool { self.press.is_some() }

    fn down(&mut self, pt: (i32, i32)) {
        self.press = nearest(self.words(), pt).map(|i| (pt, i));
        self.marked = None;
    }

    fn moved(&mut self, pt: (i32, i32)) {
        let Some((from, first)) = self.press else { return };
        if self.marked.is_some() || (pt.0 - from.0).abs().max((pt.1 - from.1).abs()) >= 4 {
            self.marked = nearest(self.words(), pt).map(|i| (first, i));
        }
    }

    /// A click marks the word under it.
    fn up(&mut self) {
        let Some((pt, i)) = self.press.take() else { return };
        if self.marked.is_none() && self.words()[i].at.contains(pt) { self.marked = Some((i, i)); }
    }

    /// Why there is nothing to mark.
    pub(super) fn message(&self) -> Option<String> {
        match &self.words {
            Some(Ok(words)) if words.is_empty() => Some(Fault::Empty.text()),
            Some(Err(fault)) => Some(fault.text()),
            _ => None,
        }
    }

    pub(super) fn reading(&self) -> bool { self.words.is_none() }
}

fn shift() -> bool { unsafe { GetAsyncKeyState(VK_SHIFT as i32) < 0 } }

/// Is the selection done with as soon as it is made?
pub(super) fn at_once(s: &St) -> bool {
    s.text || actions::auto_copy_on(s.video)
}

/// What is done with it then: its text is read, or its picture is copied.
pub(super) unsafe fn finish(hw: HWND) {
    if ST.with_borrow(|slot| slot.as_ref().is_some_and(|s| s.text)) {
        start(hw, shift());
    } else {
        actions::complete(hw, actions::CompleteKind::AutoCopy);
    }
}

/// Reads the text of the selection; `copy`: and copies it all.
pub(super) unsafe fn start(hw: HWND, copy: bool) {
    static ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    let id = ID.fetch_add(1, Relaxed);
    let pixels = ST.with_borrow_mut(|slot| {
        let s = slot.as_mut()?;
        text_tool::commit(s);
        let pixels = actions::selection_pixels(s)?;
        (s.text, s.tool, s.tool_anim) = (true, None, None);
        s.sel_bar_at = Some(Instant::now());
        s.pick = Some(Pick { id, words: None, marked: None, press: None, copy });
        Some(pixels)
    });
    if let Some((px, w, h)) = pixels {
        text::start(hw, id, w, h, px);
    }
    SetTimer(hw, ANIM_TIMER, ANIM_TICK_MS, None);
    InvalidateRect(hw, null(), 0);
}

/// The text of the selection `id` is read.
pub(super) unsafe fn read(hw: HWND, id: usize) {
    let Some(mut words) = text::take(id) else { return };
    let now = ST.with_borrow_mut(|slot| {
        let s = slot.as_mut()?;
        let (sel, pick) = (s.sel?, s.pick.as_mut().filter(|p| p.id == id)?);
        if let Ok(words) = &mut words {
            for w in words.iter_mut() { w.at = w.at.offset(sel.left, sel.top); }
        }
        pick.words = Some(words);
        Some(pick.copy)
    });
    if now == Some(true) { copy(hw); }
    InvalidateRect(hw, null(), 0);
}

/// Copies what is marked, or everything, and closes the overlay.
pub(super) unsafe fn copy(hw: HWND) {
    let text = ST.with_borrow_mut(|slot| {
        let pick = slot.as_mut()?.pick.as_mut()?;
        pick.copy = pick.reading(); // then as soon as it is
        Some(pick.text()).filter(|t| !t.is_empty())
    });
    let Some(text) = text else { return };
    let bar = crate::BAR.load(Relaxed) as HWND;
    let copied = crate::hist::set_text(bar, &text);
    DestroyWindow(hw);
    text::tell(bar, copied);
}

pub(super) unsafe fn all(hw: HWND) {
    ST.with_borrow_mut(|slot| if let Some(p) = slot.as_mut().and_then(|s| s.pick.as_mut()) {
        p.marked = p.words().len().checked_sub(1).map(|last| (0, last));
    });
    InvalidateRect(hw, null(), 0);
}

/// The mouse over the text; false: not there, so it is about the selection itself.
pub(super) unsafe fn mouse(hw: HWND, msg: u32, pt: (i32, i32)) -> bool {
    let done = ST.with_borrow_mut(|slot| {
        let s = slot.as_mut()?;
        let edge = s.sel.is_some_and(|sel| ui::hit_handle(sel, pt, (8.0 * s.scale).round() as i32).is_some());
        let over = s.sel.is_some_and(|sel| sel.contains(pt)) && !edge;
        let pick = s.pick.as_mut()?;
        match msg {
            WM_LBUTTONDOWN if over => pick.down(pt),
            WM_MOUSEMOVE if pick.pressed() => { pick.moved(pt); s.cursor = IDC_IBEAM; }
            WM_LBUTTONUP if pick.pressed() => { pick.up(); return Some(pick.marked.is_some()); }
            _ => return None,
        }
        Some(false)
    });
    let Some(marked) = done else { return false };
    match msg {
        WM_LBUTTONDOWN => { SetCapture(hw); }
        WM_LBUTTONUP => { ReleaseCapture(); if marked && shift() { copy(hw); return true; } }
        _ => set_pointer(IDC_IBEAM),
    }
    InvalidateRect(hw, null(), 0);
    true
}

/// A key while the text is there; false: not one of ours.
pub(super) unsafe fn key(hw: HWND, vk: u16, ctrl: bool) -> bool {
    if ST.with_borrow(|slot| slot.as_ref().is_none_or(|s| s.pick.is_none())) { return false; }
    match (ctrl, vk) {
        (true, 0x43 | VK_INSERT) | (false, VK_RETURN) => copy(hw),
        (true, 0x41) => all(hw),
        _ => {}
    }
    true
}

/// The lines that were found, lightly, and what is marked of them.
pub(super) unsafe fn paint(dc: HDC, pick: &Pick, accent: u32, scale: f32) {
    let words = pick.words();
    let mut g: *mut GpGraphics = null_mut();
    if words.is_empty() || GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    let pad = (2.0 * scale).round() as i32;
    let bands = |part: &[Word], alpha: u8| {
        let mut br: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(argb(accent, alpha), &mut br);
        for line in part.chunk_by(|a, b| a.line == b.line) {
            let (left, right) = (line.iter().map(|w| w.at.left).min().unwrap(), line.iter().map(|w| w.at.right).max().unwrap());
            let (top, bottom) = (line[0].at.top - pad, line[0].at.bottom + pad);
            GdipFillRectangle(g, br as *mut GpBrush, (left - pad) as f32, top as f32, (right - left + 2 * pad) as f32, (bottom - top) as f32);
        }
        GdipDeleteBrush(br as *mut GpBrush);
    };
    bands(words, 34);
    if let Some(r) = pick.range() { bands(&words[r], 110); }
    GdipDeleteGraphics(g);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick() -> Pick {
        let word = |line, text: &str, left, top| Word { line, text: text.into(), at: Rect { left, top, right: left + 40, bottom: top + 16 } };
        let words = vec![word(0, "one", 10, 10), word(0, "two", 60, 10), word(1, "three", 10, 40), word(1, "four", 60, 40)];
        Pick { id: 1, words: Some(Ok(words)), marked: None, press: None, copy: false }
    }

    #[test]
    fn the_mouse_marks_from_one_word_to_another() {
        let mut p = pick();
        assert_eq!(p.text(), "one two\r\nthree four", "nothing marked: everything");
        p.down((65, 15));
        p.moved((66, 15));
        assert!(p.marked.is_none(), "not moved yet");
        p.moved((20, 45));
        p.up();
        assert_eq!(p.text(), "two\r\nthree");
        p.down((20, 45)); // backwards
        p.moved((300, 0));
        p.up();
        assert_eq!(p.text(), "two\r\nthree");
        assert!(!p.pressed());
    }

    #[test]
    fn a_click_marks_the_word_under_it_or_nothing() {
        let mut p = pick();
        p.down((70, 50));
        p.up();
        assert_eq!(p.text(), "four");
        p.down((200, 200));
        p.up();
        assert!(p.marked.is_none());
        let mut none = Pick { words: Some(Ok(Vec::new())), ..pick() };
        none.down((1, 1));
        none.up();
        assert!(none.text().is_empty() && none.message().is_some());
    }

    #[test]
    fn chinese_words_are_joined_without_spaces() {
        let w = |t: &str| Word { line: 0, text: t.into(), at: Rect::default() };
        assert_eq!(joined(&[w("屏幕"), w("文字"), w("OCR"), w("ok")]), "屏幕文字 OCR ok");
    }
}
