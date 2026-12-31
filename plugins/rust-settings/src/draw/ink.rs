//! The texts of a frame, collected while it is painted.

use super::*;

/// The texts of a frame, drawn together at its end: Direct2D copies the whole picture in and out for every pass, which costs
/// far more than the text in it.
pub(crate) struct Ink {
    items: Vec<Word>,
    /// Set while `rtl::upright` paints: the texts added are already where a reflected frame shows them.
    pub(super) upright: bool,
    /// What the texts added next are cut at, and their opacity.
    pub(crate) clip: RECT,
    pub(crate) alpha: f32,
}

#[cfg(test)]
mod rtl_tests {
    use super::*;

    #[test]
    fn reflected_navigation_glyphs_follow_the_layout() {
        let r = RECT { left: 10, top: 0, right: 30, bottom: 20 };
        let mut ink = Ink::new(r, 1.0);
        ink.icon(12.0, "\u{E76C}", r, 0, DT_CENTER);
        ink.icon(12.0, "\u{E72B}", r, 0, DT_CENTER);
        ink.body(12.0, "Bluetooth", r, 0, DT_LEFT);
        ink.reflect(100);
        assert_eq!(ink.items[0].s, "\u{E76B}");
        assert_eq!(ink.items[1].s, "\u{E72A}");
        assert_eq!(ink.items[2].s, "Bluetooth");
        assert_eq!((ink.items[0].r.left, ink.items[0].r.right), (70, 90));
    }

    #[test]
    fn upright_text_stays_where_it_was_put_and_keeps_its_side() {
        let all = RECT { left: 0, top: 0, right: 100, bottom: 50 };
        let mut ink = Ink::new(RECT { left: 10, ..all }, 1.0);
        ink.upright = true;
        ink.body(12.0, "1", RECT { left: 62, top: 0, right: 70, bottom: 20 }, 0, DT_LEFT);
        ink.reflect(100);
        let w = &ink.items[0];
        assert_eq!((w.r.left, w.r.right, w.flags, w.clip.left, w.clip.right), (62, 70, DT_LEFT, 0, 90));
    }
}

struct Word {
    face: Face,
    px: f32,
    s: String,
    r: RECT,
    color: u32,
    flags: u32,
    clip: RECT,
    alpha: f32,
    upright: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Body,
    Bold,
    Icon,
}

impl Ink {
    pub(crate) fn new(clip: RECT, alpha: f32) -> Ink {
        Ink { items: Vec::new(), upright: false, clip, alpha }
    }
    fn add(&mut self, face: Face, px: f32, s: &str, r: RECT, color: u32, flags: u32) {
        let (clip, alpha) = (self.clip, self.alpha);
        if r.right > r.left && r.bottom > clip.top && r.top < clip.bottom && alpha > 0.0 {
            self.items.push(Word { face, px, s: s.into(), r, color, flags, clip, alpha, upright: self.upright });
        }
    }
    /// `px`: the height at 100 %; `flags`: DT_LEFT, DT_CENTER or DT_RIGHT.
    pub(crate) fn body(&mut self, px: f32, s: &str, r: RECT, color: u32, flags: u32) {
        self.add(Face::Body, px, s, r, color, flags);
    }
    pub(crate) fn bold(&mut self, px: f32, s: &str, r: RECT, color: u32, flags: u32) {
        self.add(Face::Bold, px, s, r, color, flags);
    }
    pub(crate) fn icon(&mut self, px: f32, s: &str, r: RECT, color: u32, flags: u32) {
        self.add(Face::Icon, px, s, r, color, flags);
    }
    pub(super) fn reflect(&mut self, width: i32) {
        for word in &mut self.items {
            word.clip = super::rtl::reflect(word.clip, width);
            if word.upright {
                continue;
            }
            word.r = super::rtl::reflect(word.r, width);
            if word.face == Face::Icon {
                word.s = match word.s.as_str() {
                    "\u{E76B}" => "\u{E76C}".into(),
                    "\u{E76C}" => "\u{E76B}".into(),
                    "\u{E72B}" => "\u{E72A}".into(),
                    "\u{E72A}" => "\u{E72B}".into(),
                    _ => std::mem::take(&mut word.s),
                };
            }
            if word.flags & DT_CENTER == 0 {
                word.flags ^= DT_RIGHT;
            }
        }
    }

    /// Draws what was collected.
    pub(crate) unsafe fn flush(&mut self, dc: HDC, bounds: RECT, a: &App) {
        use winrust_common::{dwrite, style};
        let px = |v: f32| (v * a.dpi as f32 / 96.0).round() as i32;
        let words = std::mem::take(&mut self.items);
        let how = |w: &Word| {
            if w.flags & DT_WORDBREAK != 0 {
                w.flags | DT_NOPREFIX | DT_END_ELLIPSIS
            } else {
                w.flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS
            }
        };
        let runs: Vec<dwrite::Run> = words.iter().map(|w| {
            let (face, weight) = match w.face {
                Face::Body => (style::ui_face(), 400),
                Face::Bold => (style::ui_face(), 600),
                Face::Icon => (style::icon_face(), 400),
            };
            dwrite::Run { text: &w.s, face, weight, px: px(w.px), flags: how(w), rect: w.r, clip: w.clip, color: w.color, alpha: w.alpha }
        }).collect();
        let alpha = super::wheel::transparent(dc);
        if unsafe { dwrite::draw_layer(dc, bounds, &runs, alpha) } {
            return;
        }
        if alpha {
            super::wheel::failed();
            return;
        }
        for w in &words {
            // without Direct2D: the nearest of the window's fonts
            let font = match w.face {
                Face::Body => if w.px < 13.0 { 3 } else { 0 },
                Face::Bold => if w.px > 20.0 { 1 } else { 4 },
                Face::Icon => if w.px < 12.0 { 6 } else if w.px < 15.0 { 5 } else { 2 },
            };
            unsafe {
                let saved = SaveDC(dc);
                IntersectClipRect(dc, w.clip.left, w.clip.top, w.clip.right, w.clip.bottom);
                if w.flags & DT_WORDBREAK != 0 {
                    SelectObject(dc, a.fonts[font] as _);
                    SetBkMode(dc, TRANSPARENT as _);
                    SetTextColor(dc, w.color);
                    let mut wr = w.r;
                    DrawTextW(dc, wide(&w.s).as_ptr(), -1, &mut wr, w.flags | DT_NOPREFIX | DT_END_ELLIPSIS | winrust_common::reading_order(dc, &w.s));
                } else {
                    text(dc, a.fonts[font], &w.s, w.r, w.color, w.flags);
                }
                RestoreDC(dc, saved);
            }
        }
    }
}
