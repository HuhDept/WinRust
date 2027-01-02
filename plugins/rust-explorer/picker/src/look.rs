//! What the window is drawn with, at one scale: the colours of the style, or of Windows' contrast theme, and the fonts.
use super::*;
use winrust_common::style::{self, icon_face, mix, pal, style, ui_face};

/// COLORREFs. Nothing in the picker takes a colour from anywhere else, so a contrast theme reaches all of it.
#[derive(Clone, Copy)]
pub(crate) struct Colors {
    pub(crate) bg: u32,
    pub(crate) list: u32, // behind the rows
    pub(crate) pill: u32, // inside a field
    pub(crate) line: u32,
    pub(crate) hover: u32,
    pub(crate) accent: u32,
    pub(crate) on_accent: u32,
    pub(crate) text: u32,
    pub(crate) dim: u32,
    pub(crate) off: u32, // a disabled control
    pub(crate) bad: u32,
    pub(crate) light: bool,
    pub(crate) contrast: bool,
}

impl Colors {
    fn now() -> Self {
        if style::high_contrast() {
            let [bg, text, sel, on_sel, gray] = [COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_GRAYTEXT].map(|i| unsafe { GetSysColor(i) });
            return Self { bg, list: bg, pill: bg, line: text, hover: sel, accent: sel, on_accent: on_sel, text, dim: text, off: gray, bad: text, light: luma(bg) > luma(text), contrast: true };
        }
        // the sunken surfaces of the explorer (its ui/mod.rs): a background the user picked is used as is
        let (p, light) = (pal(), style().light());
        let own = style::custom_colors().is_some_and(|c| c[0] != u32::MAX);
        Self {
            bg: p.bg, line: p.line, hover: p.hover, accent: p.accent, on_accent: style::on_accent(), text: p.text, dim: p.dim, light, contrast: false,
            list: if own { p.bg } else if light { style::card() } else { mix(p.bg, 0, 0.22) },
            pill: if own || light { mix(p.bg, p.text, 0.06) } else { mix(p.bg, 0, 0.35) },
            off: mix(p.dim, p.bg, 0.45),
            bad: mix(style::rgb(224, 48, 48), p.text, 0.25),
        }
    }

    /// The card of a list or pane row: its colour (`base` = none is drawn), its text and its dimmed text.
    pub(crate) fn row(&self, base: u32, sel: bool, hot: bool, focus: bool) -> (u32, u32, u32) {
        if self.contrast {
            return if sel || hot { (self.accent, self.on_accent, self.on_accent) } else { (base, self.text, self.text) };
        }
        match (sel, focus) {
            (true, true) => (mix(base, self.accent, if hot { 0.26 } else { 0.20 }), self.text, mix(self.dim, self.text, 0.45)),
            (true, false) => (mix(base, self.text, 0.10), self.text, mix(self.dim, self.text, 0.45)),
            _ if hot => (mix(base, self.text, 0.055), self.text, self.dim),
            _ => (base, self.text, self.dim),
        }
    }
}

pub(crate) fn luma(c: u32) -> u32 { (c & 255) * 2 + (c >> 8 & 255) * 5 + (c >> 16 & 255) }

pub(crate) struct Look {
    pub(crate) dpi: i32,
    pub(crate) c: Colors,
    pub(crate) text: HFONT,    // 14: names, fields, buttons
    pub(crate) small: HFONT,   // 13: details, crumbs, the pane
    pub(crate) sorted: HFONT,  // 13 semibold: the sorted column
    pub(crate) status: HFONT,  // 12
    pub(crate) heading: HFONT, // 12 semibold
    pub(crate) tiny: HFONT,    // 11: free space of a drive
    pub(crate) glyph: HFONT,   // 16 icon font
    pub(crate) chevron: HFONT, // 12 icon font
    pub(crate) big: HFONT,     // 40 icon font: an empty folder
    pub(crate) bg: HBRUSH,
    pub(crate) pill: HBRUSH,
}

impl Look {
    pub(crate) fn new(dpi: i32) -> Self {
        let c = Colors::now();
        let font = |px: i32, weight: i32, face: &str| unsafe { CreateFontW(-px*dpi/96, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, w(face).as_ptr()) };
        let (ui, icon) = (ui_face(), icon_face());
        Self {
            dpi, c,
            text: font(14, 400, ui), small: font(13, 400, ui), sorted: font(13, 600, ui), status: font(12, 400, ui), heading: font(12, 600, ui), tiny: font(11, 400, ui),
            glyph: font(16, 400, icon), chevron: font(12, 400, icon), big: font(40, 400, icon),
            bg: unsafe { CreateSolidBrush(c.bg) }, pill: unsafe { CreateSolidBrush(c.pill) },
        }
    }

    /// DIP to pixels.
    pub(crate) fn px(&self, x: i32) -> i32 { (x*self.dpi+48)/96 }

    /// Pixels `s` is wide in `font`.
    pub(crate) fn width(&self, font: HFONT, s: &str) -> i32 {
        let (t, mut size) = (w(s), SIZE::default());
        unsafe {
            let dc = GetDC(null_mut());
            let old = SelectObject(dc, font);
            GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32-1, &mut size);
            SelectObject(dc, old);
            ReleaseDC(null_mut(), dc);
        }
        size.cx
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        for o in [self.text, self.small, self.sorted, self.status, self.heading, self.tiny, self.glyph, self.chevron, self.big, self.bg, self.pill] { unsafe { DeleteObject(o); } }
    }
}

/// `text` in `font`: `winrust_common::paint::text` with the font selected.
pub(crate) unsafe fn put(dc: HDC, font: HFONT, s: &str, r: RECT, c: u32, flags: u32) {
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    winrust_common::paint::text(dc, s, r, c, flags);
    SelectObject(dc, old);
}

/// Icon `i` of the system's small ones, 16 DIP large, from `x` on around the height `y`. The system has them at the scale of the main monitor.
pub(crate) unsafe fn icon(dc: HDC, l: &Look, i: i32, x: i32, y: i32) {
    let (list, want, (mut w, mut h)) = (winrust_common::drives::small_icons() as HIMAGELIST, l.px(16), (0, 0));
    ImageList_GetIconSize(list, &mut w, &mut h);
    if w == want { ImageList_Draw(list, i, dc, x, y-h/2, ILD_TRANSPARENT); return; }
    let icon = ImageList_GetIcon(list, i, ILD_TRANSPARENT);
    let old = SetStretchBltMode(dc, HALFTONE);
    DrawIconEx(dc, x, y-want/2, icon, want, want, 0, null_mut(), DI_NORMAL);
    SetStretchBltMode(dc, old);
    DestroyIcon(icon);
}

/// Where the keyboard is: an outline of 2 px in the accent colour inside `r`, filled with `inside`.
pub(crate) unsafe fn focus_card(dc: HDC, l: &Look, r: RECT, inside: u32, rad: i32) {
    let b = l.px(2).max(2);
    fill(dc, r, if l.c.contrast { l.c.text } else { l.c.accent }, rad);
    fill(dc, RECT { left: r.left+b, top: r.top+b, right: r.right-b, bottom: r.bottom-b }, inside, (rad-b).max(0));
}
