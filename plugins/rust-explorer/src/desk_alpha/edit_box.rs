//! The desktop rename box: how its text is laid out and drawn.

use super::*;
use super::font::{desktop_logfont, wrap_lines_ranges, WrapLine};
use std::{mem::size_of, ptr};

pub(super) struct EditLayout { pub lines: Vec<WrapLine>, pub widths: Vec<i32>, pub line_h: i32 }

pub(super) fn padding() -> (i32, i32) { (crate::ui::sc(8).max(6), crate::ui::sc(4).max(2)) }

fn utf16_len(s: &str) -> usize { s.encode_utf16().count() }

/// Byte offset in `s` after `units` UTF-16 code units (clamped to the string).
fn byte_at_utf16(s: &str, units: usize) -> usize {
    let mut n = 0usize;
    for (b, c) in s.char_indices() {
        if n >= units { return b; }
        n += c.len_utf16();
    }
    s.len()
}

unsafe fn layout_edit_text_dc(hdc: HDC, text: &str, max_w: i32) -> EditLayout {
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    GetTextMetricsW(hdc, &mut tm);
    let line_h = (tm.tmHeight + tm.tmExternalLeading).max(1);
    let measure = |s: &str| advance(hdc, s);
    let max_w = max_w.max(24);
    let lines = wrap_lines_ranges(text, max_w, &measure);
    let widths: Vec<i32> = lines.iter().map(|l| measure(&l.text)).collect();
    EditLayout { lines, widths, line_h }
}

/// Wraps and measures the rename text with the same GDI font and the same label wrapper the desktop
/// labels use, so the box wraps exactly like the label and its caret/selection sit on the glyph edges.
unsafe fn with_edit_dc<T>(draw: impl FnOnce(HDC) -> T) -> Option<T> {
    let hdc = CreateCompatibleDC(ptr::null_mut());
    if hdc.is_null() { return None; }
    let hfont = CreateFontIndirectW(&desktop_logfont());
    if hfont.is_null() { DeleteDC(hdc); return None; }
    let old_font = SelectObject(hdc, hfont as HGDIOBJ);
    let result = draw(hdc);
    SelectObject(hdc, old_font);
    DeleteObject(hfont as HGDIOBJ);
    DeleteDC(hdc);
    Some(result)
}

pub(super) unsafe fn layout_edit_text(text: &str, max_w: i32) -> Option<EditLayout> {
    with_edit_dc(|dc| layout_edit_text_dc(dc, text, max_w))
}

/// (Nearest caret stop, grapheme under the pointer), in UTF-16 units of the whole name.
fn line_hit(line: &WrapLine, x: i32, measure: impl Fn(&str) -> i32) -> (usize, Option<usize>) {
    if x < 0 { return (line.start, None); }
    let mut previous_width = 0;
    let mut previous_units = line.start;
    for (offset, unit) in winrust_common::edits::words::grapheme_indices(&line.text) {
        let next_width = measure(&line.text[..offset + unit.len()]);
        let next_units = previous_units + utf16_len(unit);
        if x < next_width {
            let caret = if x - previous_width < next_width - x { previous_units } else { next_units };
            return (caret, Some(previous_units));
        }
        previous_width = next_width;
        previous_units = next_units;
    }
    (line.end, None)
}

pub(super) unsafe fn hit_text(text: &str, width: i32, pt: POINT) -> Option<(usize, Option<usize>)> {
    let (pad_x, pad_y) = padding();
    let wrap_w = (width - 2 * pad_x).max(24);
    with_edit_dc(|dc| {
        let layout = layout_edit_text_dc(dc, text, wrap_w);
        if pt.y < pad_y { return (0, None); }
        let row = ((pt.y - pad_y) / layout.line_h) as usize;
        let Some(line) = layout.lines.get(row) else { return (utf16_len(text), None); };
        let x = pt.x - pad_x - (wrap_w - layout.widths[row]) / 2;
        line_hit(line, x, |s| advance(dc, s))
    })
}

/// Which line and UTF-16 column `idx` falls on. For the caret (active end) a position exactly at a
/// soft wrap moves to the start of the next line; for a selection end it stays at the end of the line.
fn locate_in_lines(lines: &[WrapLine], idx: usize, prefer_next: bool) -> (usize, usize) {
    for (i, l) in lines.iter().enumerate() {
        if idx < l.start {
            return (i, 0);
        }
        if idx <= l.end {
            let col = idx.saturating_sub(l.start).min(utf16_len(&l.text));
            if prefer_next && idx == l.end && i + 1 < lines.len() && lines[i + 1].start <= idx {
                return (i + 1, 0);
            }
            return (i, col);
        }
    }
    let last = lines.len().saturating_sub(1);
    (last, lines.get(last).map_or(0, |l| utf16_len(&l.text)))
}

/// The desktop rename box's text: the labels' own GDI layout (same font, wrapping and centring), a
/// selection tint, and a caret placed from the same measurements as the glyphs. The native EDIT child
/// cannot paint on the layered desktop surface, so the compositor draws all of this from its text and
/// EM_GETSEL selection.
pub(super) unsafe fn draw_edit_text(g: *mut GpGraphics, s: &str, r: RECT, sel_start: usize, sel_end: usize, accent: u32, caret_on: bool) {
    let (pad_x, pad_y) = padding();
    let max_w = (r.right - r.left - pad_x * 2).max(24);
    let hdc = CreateCompatibleDC(ptr::null_mut());
    if hdc.is_null() { return; }
    let hfont = CreateFontIndirectW(&super::font::desktop_logfont());
    if hfont.is_null() { DeleteDC(hdc); return; }
    let old_font = SelectObject(hdc, hfont as HGDIOBJ);
    let layout = layout_edit_text_dc(hdc, s, max_w);
    let n = utf16_len(s);
    let (a, b) = (sel_start.min(n), sel_end.min(n));
    let (lo, hi) = (a.min(b), a.max(b));
    let text_top = r.top + pad_y;
    // Selection tint behind the glyphs, one rectangle per wrapped line segment.
    if hi > lo {
        let mut sel_br: *mut GpSolidFill = ptr::null_mut();
        if GdipCreateSolidFill(crate::desk_icons::argb(130, accent), &mut sel_br) == 0 && !sel_br.is_null() {
            for (i, line) in layout.lines.iter().enumerate() {
                if hi <= line.start || lo >= line.end { continue; }
                let x_line = r.left + pad_x + (max_w - layout.widths[i]) / 2;
                let y = text_top + i as i32 * layout.line_h;
                let line_len = utf16_len(&line.text);
                let s0 = lo.saturating_sub(line.start).min(line_len);
                let s1 = hi.saturating_sub(line.start).min(line_len);
                if s1 <= s0 { continue; }
                // widths are measured with the same GDI font as the drawn text
                let (x0, x1) = edit_span_dc(hdc, &line.text, s0, s1);
                GdipFillRectangleI(g, sel_br as *mut GpBrush, x_line + x0, y + 1, (x1 - x0).max(1), (layout.line_h - 2).max(1));
            }
            GdipDeleteBrush(sel_br as *mut GpBrush);
        }
    }
    // GDI text as a white alpha mask (hinted grayscale AA, same as the desktop labels).
    let bw = max_w.max(1);
    let bh = (layout.line_h * layout.lines.len() as i32).max(1);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, 0x00FF_FFFF);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut bits: *mut std::ffi::c_void = ptr::null_mut();
    let bmp = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if !bmp.is_null() && !bits.is_null() {
        let old_bmp = SelectObject(hdc, bmp as HGDIOBJ);
        std::ptr::write_bytes(bits as *mut u8, 0, (bw * bh) as usize * 4);
        for (i, line) in layout.lines.iter().enumerate() {
            let u: Vec<u16> = line.text.encode_utf16().collect();
            if u.is_empty() { continue; }
            let top = i as i32 * layout.line_h;
            let mut dr = RECT { left: 0, top, right: bw, bottom: top + layout.line_h };
            DrawTextW(hdc, u.as_ptr(), u.len() as i32, &mut dr, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        let src = std::slice::from_raw_parts(bits as *const u32, (bw * bh) as usize);
        let mut px: Vec<u32> = src.iter().map(|&p| {
            let a = ((p & 0xFF) + ((p >> 8) & 0xFF) + ((p >> 16) & 0xFF) + 1) / 3;
            (a << 24) | (a << 16) | (a << 8) | a // premultiplied white
        }).collect();
        let mut gp: *mut GpBitmap = ptr::null_mut();
        if GdipCreateBitmapFromScan0(bw, bh, bw * 4, PX_PARGB, px.as_mut_ptr() as *mut u8, &mut gp) == 0 && !gp.is_null() {
            GdipDrawImageRectI(g, gp as *mut GpImage, r.left + pad_x, text_top, bw, bh);
            GdipDisposeImage(gp as *mut GpImage);
        }
        SelectObject(hdc, old_bmp);
        DeleteObject(bmp as HGDIOBJ);
    }
    // Blinking caret at the active end, measured from the same wrapped lines.
    if caret_on {
        let (li, col) = locate_in_lines(&layout.lines, b, true);
        if let Some(line) = layout.lines.get(li) {
            let x_line = r.left + pad_x + (max_w - layout.widths[li]) / 2;
            let (_, pref) = edit_span_dc(hdc, &line.text, 0, col);
            let caret_x = (x_line + pref).min(x_line + layout.widths[li]);
            let bar_w = ((layout.line_h as f32 * 0.09).round() as i32).max(2);
            let y = text_top + li as i32 * layout.line_h;
            let mut caret_br: *mut GpSolidFill = ptr::null_mut();
            if GdipCreateSolidFill(0xFFFF_FFFF, &mut caret_br) == 0 && !caret_br.is_null() {
                GdipFillRectangleI(g, caret_br as *mut GpBrush, caret_x, y + 2, bar_w, (layout.line_h - 4).max(1));
                GdipDeleteBrush(caret_br as *mut GpBrush);
            }
        }
    }
    SelectObject(hdc, old_font);
    DeleteObject(hfont as HGDIOBJ);
    DeleteDC(hdc);
}

/// GDI advance (pixels) of `s[..utf16 ranges]` using an already-prepared DC + desktop label font.
unsafe fn edit_span_dc(hdc: HDC, s: &str, from: usize, to: usize) -> (i32, i32) {
    (advance(hdc, &s[..byte_at_utf16(s, from)]), advance(hdc, &s[..byte_at_utf16(s, to)]))
}

unsafe fn advance(hdc: HDC, text: &str) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    GetTextExtentPoint32W(hdc, units.as_ptr(), units.len() as i32, &mut size);
    size.cx
}

#[test]
fn drawn_lines_and_pointer_offsets_keep_spaces_and_graphemes_whole() {
    let text = "  cats  👩‍💻 tail ";
    let width = |s: &str| s.chars().count() as i32 * 4;
    let lines = wrap_lines_ranges(text, 24, &width);
    assert_eq!(lines.iter().map(|line| line.text.as_str()).collect::<String>(), text);
    for (first, second) in lines.iter().zip(lines.iter().skip(1)) {
        assert_eq!(first.end, second.start);
    }
    let emoji = "👩‍💻";
    let line = lines.iter().find(|line| line.text.contains(emoji)).unwrap();
    let prefix = &line.text[..line.text.find(emoji).unwrap()];
    let left = width(prefix);
    let offset = line.start + utf16_len(prefix);
    assert_eq!(line_hit(line, left + 1, width), (offset, Some(offset)));
    assert_eq!(line_hit(line, left + 11, width), (offset + utf16_len(emoji), Some(offset)));
}

// ---------- Public Control API ----------
