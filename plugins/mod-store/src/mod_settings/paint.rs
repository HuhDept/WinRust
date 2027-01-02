//! Drawing the settings window.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{CombineModeReplace, GdipSetClipRectI};

thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });

const F_TITLE: usize = 0;
const F_BODY: usize = 1;
const F_BOLD: usize = 2;
const MID: u32 = DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS;
const LEFT: u32 = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
const WHITE: Rgb = (255, 255, 255);

pub(super) unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let screen = BeginPaint(h, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let dc = FRAME.with(|f| f.get(screen, rc.right, rc.bottom));
    if !dc.is_null() {
        ws(|w| draw(dc, rc.right, rc.bottom, w));
        FRAME.with(|f| f.show(screen, &rc));
    }
    EndPaint(h, &ps);
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Logical px to px.
struct Canvas {
    dc: HDC,
    scale: f32,
}
impl Canvas {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    unsafe fn shapes(&self, draw: impl FnOnce(*mut GpGraphics)) {
        let mut g: *mut GpGraphics = null_mut();
        GdipCreateFromHDC(self.dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        draw(g);
        GdipDeleteGraphics(g);
    }
    unsafe fn round(&self, g: *mut GpGraphics, (l, t, r, b): Rect, radius: i32, c: Rgb) {
        let (l, t, r, b) = (self.px(l), self.px(t), self.px(r), self.px(b));
        round_rect(g, l as f32, t as f32, (r - l) as f32, (b - t) as f32, self.px(radius) as f32, c);
    }
    unsafe fn text(&self, font: isize, c: Rgb, (l, t, r, b): Rect, s: &str, flags: u32) {
        text(self.dc, font, c, RECT { left: self.px(l), top: self.px(t), right: self.px(r), bottom: self.px(b) }, s, flags);
    }
}

unsafe fn draw(dc: HDC, width: i32, height: i32, w: &Win) {
    if w.fonts.len() < 3 {
        return;
    }
    let c = Canvas { dc, scale: w.scale };
    let (bg, ink, dim, accent, line) = (c_bg(), c_text(), c_dim(), c_accent(), c_border());
    let card = mix(bg, line, 0.36);
    SetBkMode(dc, TRANSPARENT as i32);
    fill(dc, 0, 0, width, height, bg);

    // the list, cut off above and below; the shapes first, then the texts (GDI+ and GDI do not mix)
    let rows = w.visible();
    let shown: Vec<(&Row, usize, Rect)> = rows.iter().enumerate().map(|(slot, &k)| (&w.rows[k], k, row_rect(slot, w.scroll))).filter(|r| on_screen(r.2)).collect();
    let (top, bottom) = (c.px(LIST_TOP - 2), c.px(WH - FOOT_H));
    let saved = SaveDC(dc);
    IntersectClipRect(dc, 0, top, width, bottom);
    c.shapes(|g| {
        GdipSetClipRectI(g, 0, top, width, bottom - top, CombineModeReplace);
        for &(row, k, r) in &shown {
            if w.selected == Some(k) {
                c.round(g, (r.0 - 2, r.1 - 2, r.2 + 2, r.3 + 2), 11, mix(bg, accent, 0.55));
            }
            c.round(g, r, 10, card);
            for (p, part) in parts(&row.kind, r) {
                let button = mix(card, if w.hover == Some(Hit::Row(k, part)) { accent } else { ink }, if w.hover == Some(Hit::Row(k, part)) { 0.28 } else { 0.1 });
                match (&row.kind, part) {
                    (Kind::Bool, _) => {
                        c.round(g, p, 12, if row.on() { accent } else { mix(card, ink, 0.16) });
                        let x = if row.on() { p.2 - 21 } else { p.0 + 3 };
                        c.round(g, (x, p.1 + 3, x + 18, p.3 - 3), 9, WHITE);
                    }
                    (_, Part::Swatch) => c.round(g, p, 7, schema::rgb_of(&row.value).unwrap_or(dim)),
                    (Kind::Enum(_), _) => {
                        c.round(g, p, 8, button);
                        for (i, color) in w.swatch(row).iter().enumerate() {
                            let x = p.0 - 58 + i as i32 * 13;
                            c.round(g, (x, r.1 + 17, x + 10, r.1 + 27), 5, *color);
                        }
                    }
                    (_, Part::Minus | Part::Plus) => c.round(g, p, 8, button),
                    _ => {
                        if !row.valid() {
                            c.round(g, (p.0 - 2, p.1 - 2, p.2 + 2, p.3 + 2), 9, (220, 68, 68));
                        }
                        c.round(g, p, 8, if w.editing == Some(k) { mix(bg, accent, 0.22) } else { mix(bg, line, 0.4) });
                    }
                }
            }
        }
        let list = store_scroll::View { width: WW, side: 12, top: LIST_TOP, bottom: WH - FOOT_H - 6, max: max_scroll(rows.len()), step: 56, pos: w.scroll };
        if let Some((t, b)) = list.thumb() {
            c.round(g, (WW - 9, t, WW - 4, b), 3, mix(dim, ink, 0.3));
        }
    });
    for &(row, k, r) in &shown {
        let room = if w.swatch(row).is_empty() { 178 } else { 236 };
        c.text(w.fonts[F_BODY], ink, (r.0 + 14, r.1, r.2 - room, r.3), &row.label, LEFT);
        for (p, part) in parts(&row.kind, r) {
            let s = match (&row.kind, part) {
                (Kind::Bool, _) | (_, Part::Swatch) => continue,
                (_, Part::Minus) => "−".to_string(),
                (_, Part::Plus) => "+".to_string(),
                (Kind::Enum(_), _) => format!("‹  {}  ›", row.value),
                _ if w.editing == Some(k) => format!("{}|", row.value),
                _ => row.value.clone(),
            };
            c.text(w.fonts[F_BOLD], ink, p, &s, MID);
        }
    }
    RestoreDC(dc, saved);

    let close: Rect = (WW - 44, 0, WW, TITLE_H);
    let over = |h: Hit| w.hover == Some(h);
    if over(Hit::Close) {
        fill(dc, c.px(close.0), 0, width, c.px(TITLE_H), (0xC4, 0x2B, 0x1C));
    }
    fill(dc, 0, c.px(TITLE_H), width, c.px(TITLE_H) + 1, line);
    fill(dc, 0, bottom, width, bottom + 1, line);
    c.shapes(|g| {
        c.round(g, SEARCH, 8, if w.searching { mix(bg, accent, 0.22) } else { card });
        c.round(g, foot_button(Hit::OpenFile), 10, if over(Hit::OpenFile) { mix(card, ink, 0.14) } else { card });
        c.round(g, foot_button(Hit::Reset), 10, if over(Hit::Reset) { (0x9E, 0x2B, 0x25) } else { card });
        c.round(g, foot_button(Hit::Save), 10, if !w.dirty { card } else if over(Hit::Save) { mix(accent, ink, 0.18) } else { accent });
    });
    c.text(w.fonts[F_TITLE], ink, (SIDE, 0, close.0 - 8, TITLE_H), &w.title, LEFT);
    c.text(w.fonts[F_BODY], if over(Hit::Close) { WHITE } else { dim }, close, "✕", MID);
    let (search, color) = if w.searching {
        (format!("{}|", w.filter), ink)
    } else if w.filter.is_empty() {
        (tr!("rust_search.search_settings").to_string(), dim)
    } else {
        (w.filter.clone(), ink)
    };
    c.text(w.fonts[F_BODY], color, (SEARCH.0 + 12, SEARCH.1, SEARCH.2 - 12, SEARCH.3), &search, LEFT);
    c.text(w.fonts[F_BOLD], ink, foot_button(Hit::OpenFile), tr!("rust_search.open_the_file"), MID);
    c.text(w.fonts[F_BOLD], if over(Hit::Reset) { WHITE } else { ink }, foot_button(Hit::Reset), tr!("common.reset"), MID);
    let on_accent = if style().light() { bg } else { WHITE };
    c.text(w.fonts[F_BOLD], if w.dirty { on_accent } else { dim }, foot_button(Hit::Save), if w.dirty { tr!("common.save") } else { tr!("rust_search.saved") }, MID);
}
