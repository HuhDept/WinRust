//! The texts of a frame, collected while it is painted.

use super::*;

/// The texts of a frame, drawn together at its end: Direct2D copies the whole picture in and out for every pass, which costs
/// far more than the text in it.
pub struct Ink {
    items: Vec<Word>,
    /// What the texts added next are cut at, and their opacity.
    pub clip: RECT,
    pub alpha: f32,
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
}

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Body,
    Bold,
    Icon,
}

impl Ink {
    pub fn new(clip: RECT, alpha: f32) -> Ink {
        Ink { items: Vec::new(), clip, alpha }
    }
    fn add(&mut self, face: Face, px: f32, s: &str, r: RECT, color: u32, flags: u32) {
        let (clip, alpha) = (self.clip, self.alpha);
        if r.right > r.left && r.bottom > clip.top && r.top < clip.bottom && alpha > 0.0 {
            self.items.push(Word { face, px, s: s.into(), r, color, flags, clip, alpha });
        }
    }
    /// Size is the logical type or glyph size; `flags`: DT_LEFT, DT_CENTER or DT_RIGHT.
    pub fn body(&mut self, size: type_scale::Size, s: &str, r: RECT, color: u32, flags: u32) {
        self.add(Face::Body, size.px(), s, r, color, flags);
    }
    pub fn bold(&mut self, size: type_scale::Size, s: &str, r: RECT, color: u32, flags: u32) {
        self.add(Face::Bold, size.px(), s, r, color, flags);
    }
    pub fn icon(&mut self, size: glyph_size::Size, s: &str, r: RECT, color: u32, flags: u32) {
        self.add(Face::Icon, size.px(), s, r, color, flags);
    }
    /// Draws what was collected.
    /// # Safety
    /// The DC and fallback font handles must be valid throughout this call.
    pub unsafe fn flush(&mut self, dc: HDC, bounds: RECT, dpi: i32, fonts: &[isize; 7]) {
        unsafe { self.flush_layer(dc, bounds, dpi, fonts, false); }
    }

    /// A transparent layer must fall back to repainting the frame if Direct2D fails.
    /// # Safety
    /// The DC and fallback font handles must be valid throughout this call.
    pub unsafe fn flush_layer(&mut self, dc: HDC, bounds: RECT, dpi: i32, fonts: &[isize; 7], alpha: bool) -> bool {
        use crate::{dwrite, style};
        let px = |v: f32| (v * dpi as f32 / 96.0).round() as i32;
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
                Face::Body => (style::ui_face(), type_scale::REGULAR as _),
                Face::Bold => (style::ui_face(), type_scale::SEMIBOLD as _),
                Face::Icon => (style::icon_face(), type_scale::REGULAR as _),
            };
            dwrite::Run { text: &w.s, face, weight, px: px(w.px), flags: how(w), rect: w.r, clip: w.clip, color: w.color, alpha: w.alpha }
        }).collect();
        if unsafe { dwrite::draw_layer(dc, bounds, &runs, alpha) } {
            return true;
        }
        if alpha {
            return false;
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
                SelectObject(dc, fonts[font] as _);
                SetBkMode(dc, TRANSPARENT as _);
                SetTextColor(dc, w.color);
                let mut wr = w.r;
                let wide: Vec<u16> = crate::bidi::display(&w.s).encode_utf16().collect();
                DrawTextW(dc, wide.as_ptr(), wide.len() as i32, &mut wr, how(w));
                RestoreDC(dc, saved);
            }
        }
        true
    }
}
