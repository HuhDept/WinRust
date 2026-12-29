//! OCR overlay rendering: loading chip, dimmed selection, word outlines, highlights, and action bar.

use super::*;
use super::draw::{BtnStyle, draw_bar_frame, draw_btn, sel_bounds};
use super::ocr_ui::{OcrAction, OcrState, action_bar_layout, chip_rect};

fn ocr_action_meta(act: OcrAction) -> (&'static str, &'static str) {
    match act {
        OcrAction::CopyAll => ("\u{E8C8}", tr!("topbar.ocr_copy_all")),
        OcrAction::Copy => ("\u{E8C8}", tr!("topbar.copy")),
        // the back arrow points where the layout came from
        OcrAction::Back => (if winrust_common::lang().is_rtl() { "\u{E72A}" } else { "\u{E72B}" }, tr!("topbar.ocr_back")),
    }
}

unsafe fn stroke_rect(g: *mut GpGraphics, pen: *mut GpPen, r: Rect) {
    let (l, t, rr, bb) = (r.left as f32, r.top as f32, r.right as f32, r.bottom as f32);
    GdipDrawLine(g, pen, l, t, rr, t);
    GdipDrawLine(g, pen, rr, t, rr, bb);
    GdipDrawLine(g, pen, rr, bb, l, bb);
    GdipDrawLine(g, pen, l, bb, l, t);
}

unsafe fn paint_loading(hdc: HDC, s: &St, sel: Rect, paint_r: Rect, bounds: Rect) {
    let pal = pal();
    let chip = chip_rect(sel, bounds, s.scale);
    if !chip.intersects(paint_r) {
        return;
    }
    draw_bar_frame(hdc, chip, pal.bg, pal.line, (10.0 * s.scale).round() as i32);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, pal.text);
    let old_f = SelectObject(hdc, s.f_ui);
    let txt = crate::wide(tr!("topbar.ocr_recognizing"));
    let mut tr = to_win_rect(chip);
    DrawTextW(hdc, txt.as_ptr(), -1, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(hdc, old_f);
}

unsafe fn paint_words(hdc: HDC, sel: Rect, paint_r: Rect, ocr: &OcrState, scale: f32) {
    let pal = pal();
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(hdc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);

    // Softly dim the selection so recognized word boxes stand out clearly.
    let mut dim_br: *mut GpSolidFill = null_mut();
    if GdipCreateSolidFill(argb(0, 88), &mut dim_br) == 0 && !dim_br.is_null() {
        GdipFillRectangle(g, dim_br as *mut GpBrush, sel.left as f32, sel.top as f32, sel.w() as f32, sel.h() as f32);
        GdipDeleteBrush(dim_br as *mut GpBrush);
    }

    let mut word_pen: *mut GpPen = null_mut();
    let mut sel_pen: *mut GpPen = null_mut();
    let mut sel_br: *mut GpSolidFill = null_mut();
    let bw = (1.0 * scale).max(1.0);
    let _ = GdipCreatePen1(argb(rgb(255, 255, 255), 110), bw, UnitPixel, &mut word_pen);
    let _ = GdipCreatePen1(argb(pal.accent, 255), (1.5 * scale).max(1.5), UnitPixel, &mut sel_pen);
    let _ = GdipCreateSolidFill(argb(pal.accent, 96), &mut sel_br);

    for (li, line) in ocr.lines.iter().enumerate() {
        for (wi, word) in line.words.iter().enumerate() {
            let wr = word.rect.offset(sel.left, sel.top);
            if wr.w() <= 0 || wr.h() <= 0 || !wr.intersects(paint_r) {
                continue;
            }
            if ocr.is_selected(li, wi) {
                if !sel_br.is_null() {
                    GdipFillRectangle(g, sel_br as *mut GpBrush, wr.left as f32, wr.top as f32, wr.w() as f32, wr.h() as f32);
                }
                if !sel_pen.is_null() {
                    stroke_rect(g, sel_pen, wr);
                }
            } else if !word_pen.is_null() {
                stroke_rect(g, word_pen, wr);
            }
        }
    }

    if !word_pen.is_null() { GdipDeletePen(word_pen); }
    if !sel_pen.is_null() { GdipDeletePen(sel_pen); }
    if !sel_br.is_null() { GdipDeleteBrush(sel_br as *mut GpBrush); }
    GdipDeleteGraphics(g);
}

unsafe fn paint_action_bar(hdc: HDC, s: &St, sel: Rect, paint_r: Rect, ocr: &OcrState, bounds: Rect, keep: Rect) {
    let layout = action_bar_layout(sel, bounds, keep, s.scale);
    if !layout.bar.intersects(paint_r) {
        return;
    }
    let pal = pal();
    let has_sel = ocr.has_selection();
    draw_bar_frame(hdc, layout.bar, pal.bg, pal.line, (14.0 * s.scale).round() as i32);
    for (act, r) in layout.items {
        let (glyph, label) = ocr_action_meta(act);
        let is_hover = ocr.hover_action == Some(act);
        let st = match act {
            OcrAction::CopyAll if !has_sel => BtnStyle { fg: on_accent(), bg: Some(pal.accent) },
            OcrAction::Copy if has_sel => BtnStyle { fg: on_accent(), bg: Some(pal.accent) },
            OcrAction::Copy => BtnStyle { fg: pal.dim, bg: is_hover.then_some(pal.hover) },
            _ if is_hover => BtnStyle { fg: pal.text, bg: Some(pal.hover) },
            _ => BtnStyle { fg: pal.text, bg: None },
        };
        draw_btn(hdc, r, glyph, label, s.f_ico, s.f_ui, st, s.scale);
    }
}

pub(super) unsafe fn paint(hdc: HDC, s: &St, sel: Rect, paint_r: Rect, ocr: &OcrState) {
    let (bounds, keep) = sel_bounds(s, sel);
    if ocr.loading {
        paint_loading(hdc, s, sel, paint_r, bounds);
        return;
    }
    paint_words(hdc, sel, paint_r, ocr, s.scale);
    paint_action_bar(hdc, s, sel, paint_r, ocr, bounds, keep);
}
