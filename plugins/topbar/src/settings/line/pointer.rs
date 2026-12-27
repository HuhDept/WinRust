//! Positioning and painting for the bar's single-line editor.
use super::*;

#[derive(Clone, Copy)]
enum Drag { Characters, Words(usize, usize), Line }

#[derive(Clone, Default)]
pub(super) struct View {
    rect: RECT,
    offset: i32,
    origin: i32,
    drag: Option<Drag>,
    pub(super) stops: Vec<(usize, i32)>, // UTF-8 grapheme boundary and client x at the last paint
    pub(super) double: Option<(u32, i32)>,
}

fn hit(stops: &[(usize, i32)], x: i32) -> Option<(usize, Option<usize>)> {
    let &(first, left) = stops.first()?;
    if x < left { return Some((first, None)) }
    let i = stops.partition_point(|&(_, px)| px <= x);
    if i == stops.len() { return stops.last().map(|&(end, _)| (end, None)) }
    let (a, pa) = stops[i - 1];
    let (b, pb) = stops[i];
    Some((if x - pa < pb - x { a } else { b }, Some(a)))
}

impl Line {
    fn select_range(&mut self, start: usize, end: usize) {
        self.anchor = start;
        self.caret = end;
    }

    pub(crate) fn press(&mut self, x: i32, shift: bool, double: bool) {
        // The window proc passes the system's double-click message. Only the third click
        // needs a timer and a distance check of its own.
        let time = unsafe { GetMessageTime() as u32 };
        let window = unsafe { (GetDoubleClickTime(), GetSystemMetrics(SM_CXDOUBLECLK)) };
        self.press_at(x, shift, double, time, window);
    }

    fn press_at(&mut self, x: i32, shift: bool, double: bool, time: u32, window: (u32, i32)) {
        let last = self.pointer.double.take();
        let Some((caret, under)) = hit(&self.pointer.stops, x) else { return };
        self.group = None;
        self.pointer.drag = Some(if !shift && double {
            if let Some((a, b)) = under.and_then(|i| words::at(&self.text, i)) {
                self.select_range(a, b);
                self.pointer.double = Some((time, x));
                Drag::Words(a, b)
            } else {
                self.position(caret, false);
                Drag::Characters
            }
        } else if !shift && last.is_some_and(|(then, px)| time.wrapping_sub(then) <= window.0 && 2 * (px - x).abs() <= window.1) {
            self.select_range(0, self.text.len());
            Drag::Line
        } else {
            self.position(caret, shift);
            Drag::Characters
        });
    }

    pub(crate) fn point(&mut self, x: i32, extend: bool) {
        let Some((caret, under)) = hit(&self.pointer.stops, x) else { return };
        self.group = None;
        match self.pointer.drag.filter(|_| extend) {
            Some(Drag::Words(a, b)) => {
                let (left, right) = under.and_then(|i| words::at(&self.text, i)).unwrap_or((caret, caret));
                if left < a || right > b { self.pointer.double = None; }
                if left < a { self.select_range(b, left); } else { self.select_range(a, b.max(right)); }
            }
            Some(Drag::Line) => {}
            _ => self.position(caret, extend),
        }
    }

    pub(crate) fn release(&mut self) {
        self.pointer.drag = None;
    }

    pub(crate) fn context_point(&mut self, x: i32) {
        let Some((caret, under)) = hit(&self.pointer.stops, x) else { return };
        self.group = None;
        self.pointer.double = None;
        self.release();
        if !under.is_some_and(|i| self.range().contains(&i)) {
            self.position(caret, false);
        }
    }

    pub(crate) fn caret_point(&self) -> Option<POINT> {
        let r = self.pointer.rect;
        self.pointer.stops.iter().find(|&&(i, _)| i == self.caret).map(|&(_, x)| {
            POINT { x: x.max(r.left).min(r.right), y: r.bottom }
        })
    }

    pub(crate) unsafe fn draw(&mut self, dc: HDC, rect: RECT) {
        self.draw_focus(dc, rect, true);
    }

    /// Measure and draw with the same GDI font, using UTF-16 advances and grapheme stops.
    pub(crate) unsafe fn draw_focus(&mut self, dc: HDC, rect: RECT, focused: bool) {
        self.render(dc, rect, focused, false);
    }

    pub(crate) unsafe fn draw_centered(&mut self, dc: HDC, rect: RECT, focused: bool) {
        self.render(dc, rect, focused, true);
    }

    pub(crate) unsafe fn place(&mut self, dc: HDC, rect: RECT, centered: bool) {
        let units = self.draw_units();
        self.layout(dc, rect, centered, &units);
    }

    fn draw_units(&self) -> Vec<u16> {
        if self.password { vec!['•' as u16; self.text.graphemes(true).count()] } else { self.text.encode_utf16().collect() }
    }

    unsafe fn layout(&mut self, dc: HDC, rect: RECT, centered: bool, units: &[u16]) {
        let mut dx = vec![0; units.len() + 1];
        if !units.is_empty() {
            GetTextExtentExPointW(dc, units.as_ptr(), units.len() as i32, i32::MAX, null_mut(), dx[1..].as_mut_ptr(), &mut SIZE::default());
        }
        let v = &mut self.pointer;
        v.rect = rect;
        v.stops.clear();
        let mut n = 0;
        for (i, glyph) in self.text.grapheme_indices(true) {
            v.stops.push((i, dx[n]));
            n += if self.password { 1 } else { glyph.encode_utf16().count() };
        }
        v.stops.push((self.text.len(), dx[n]));
        let at = |i| v.stops.iter().rev().find(|(b, _)| *b <= i).map_or(0, |&(_, x)| x);
        let b = at(self.caret);
        let room = (rect.right - rect.left - sc(2)).max(1);
        v.offset = v.offset.min(b).max(b - room).min((dx[n] - room).max(0));
        let indent = if centered { (room - dx[n]).max(0) / 2 } else { 0 };
        v.origin = rect.left + indent - v.offset;
        for (_, px) in &mut v.stops { *px += v.origin; }
    }

    unsafe fn render(&mut self, dc: HDC, rect: RECT, focused: bool, centered: bool) {
        let p = pal();
        let units = self.draw_units();
        self.layout(dc, rect, centered, &units);
        let v = &self.pointer;
        let x = v.origin;
        let end = v.stops.last().map_or(x, |&(_, px)| px);
        let at = |i| v.stops.iter().rev().find(|(b, _)| *b <= i).map_or(x, |&(_, px)| px);
        let (a, b) = (at(self.anchor), at(self.caret));
        let saved = SaveDC(dc);
        IntersectClipRect(dc, rect.left, rect.top, rect.right, rect.bottom);
        let mid = (rect.top + rect.bottom) / 2;
        if focused && a != b {
            fill(dc, RECT { left: a.min(b), right: a.max(b), top: mid - sc(11), bottom: mid + sc(11) }, mix(p.bg, p.accent, 0.40), sc(4));
        }
        if !units.is_empty() {
            SetTextColor(dc, p.text);
            DrawTextW(dc, units.as_ptr(), units.len() as i32, &mut RECT { left: x, right: end + sc(5), ..rect }, DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        if focused {
            fill(dc, RECT { left: b, right: b + sc(2), top: mid - sc(9), bottom: mid + sc(9) }, p.accent, 0);
        }
        RestoreDC(dc, saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_selects_the_rightmost_letter_and_drag_selects_whole_words() {
        let mut line = Line::selected("one two".into());
        line.pointer.stops = (0..=7).map(|i| (i, i as i32 * 10)).collect();
        line.press_at(29, false, true, 50, (500, 4));
        assert_eq!(&line.text[line.range()], "one");
        line.point(52, true);
        assert_eq!(&line.text[line.range()], "one two");
        assert!(line.pointer.double.is_none());
        line.release();
        line.press_at(29, false, true, 60, (500, 4));
        line.release();
        line.press_at(29, false, false, 70, (500, 4));
        assert_eq!(&line.text[line.range()], "one two");
    }
}
