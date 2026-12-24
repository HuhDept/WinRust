//! GDI+ rendering helpers for the borderless LAN QR popup card.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, ptr, sync::Once};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute}, Gdi::*, GdiPlus::*},
    UI::Controls::MARGINS,
};
use winrust_common::{style::rgb, t, tf};
use crate::{desk_icons::{PX_PARGB, argb, draw_rounded_rect}, ui, w};
use super::ui_layout::{Btn, Layout, QrState, sc_dpi};

static GDIP_INIT: Once = Once::new();

pub(super) fn ensure_gdip() {
    GDIP_INIT.call_once(|| unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
        GdiplusStartup(&mut token, &input, ptr::null_mut());
    });
}

fn mix_color(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |sh: u32| -> u32 {
        let (ca, cb) = (((a >> sh) & 0xFF) as f32, ((b >> sh) & 0xFF) as f32);
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    ch(0) | (ch(8) << 8) | (ch(16) << 16)
}

pub(super) unsafe fn apply_frame(h: HWND) {
    let dark = i32::from(!winrust_common::style::style().light());
    let round = if winrust_common::style::style().square() { 1 } else { 2 };
    let border = ui::pal().line as i32;
    DwmSetWindowAttribute(h, 20, &dark as *const _ as _, 4);
    DwmSetWindowAttribute(h, 33, &round as *const _ as _, 4);
    DwmSetWindowAttribute(h, 34, &border as *const _ as _, 4);
    let m = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
    DwmExtendFrameIntoClientArea(h, &m);
}

unsafe fn draw_stroke_icon(g: *mut GpGraphics, r: RECT, close: bool, color: u32, stroke: f32) {
    let mut pen: *mut GpPen = ptr::null_mut();
    if GdipCreatePen1(color, stroke, UnitPixel, &mut pen) != 0 || pen.is_null() { return; }
    let cx = (r.left + r.right) as f32 * 0.5;
    let cy = (r.top + r.bottom) as f32 * 0.5;
    let half = ((r.bottom - r.top) as f32 * 0.20).max(3.5);
    if close {
        GdipDrawLine(g, pen, cx - half, cy - half, cx + half, cy + half);
        GdipDrawLine(g, pen, cx + half, cy - half, cx - half, cy + half);
    } else {
        GdipDrawLine(g, pen, cx - half, cy, cx + half, cy);
    }
    GdipDeletePen(pen);
}

unsafe fn draw_text_gdip(g: *mut GpGraphics, s: &str, r: RECT, px: f32, bold: bool, face: &str, color_argb: u32, align: StringAlignment, ellipsis: bool) {
    if (color_argb >> 24) == 0 || r.right <= r.left || r.bottom <= r.top { return; }
    let (mut fam, mut font, mut fmt, mut br) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
    if GdipCreateFontFamilyFromName(w(face).as_ptr(), ptr::null_mut(), &mut fam) != 0 || fam.is_null() { return; }
    let fstyle = if bold { FontStyleBold } else { FontStyleRegular };
    if GdipCreateFont(fam, px.max(8.0), fstyle, UnitPixel, &mut font) == 0 && !font.is_null() {
        if GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut fmt) == 0 && !fmt.is_null() {
            GdipSetStringFormatAlign(fmt, align);
            GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
            if ellipsis { GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter); }
            if GdipCreateSolidFill(color_argb, &mut br) == 0 && !br.is_null() {
                let wide = w(s);
                let rf = RectF { X: r.left as f32, Y: r.top as f32, Width: (r.right - r.left) as f32, Height: (r.bottom - r.top) as f32 };
                GdipDrawString(g, wide.as_ptr(), wide.len() as i32 - 1, font, &rf, fmt, br as *mut GpBrush);
                GdipDeleteBrush(br as *mut GpBrush);
            }
            GdipDeleteStringFormat(fmt);
        }
        GdipDeleteFont(font);
    }
    GdipDeleteFontFamily(fam);
}

unsafe fn paint_header(g: *mut GpGraphics, st: &QrState, l: &Layout, face: &str, light: bool) {
    let pal = ui::pal();
    let s = |v: i32| sc_dpi(v, st.dpi);
    let badge_bg = argb(if light { 28 } else { 42 }, pal.accent);
    draw_rounded_rect(g, l.badge, (l.badge.bottom - l.badge.top) as f32 * 0.5, badge_bg, None);
    let badge_inner = RECT { left: l.badge.left + s(10), top: l.badge.top, right: l.badge.right - s(10), bottom: l.badge.bottom };
    draw_text_gdip(g, &st.payload.badge, badge_inner, s(11) as f32, true, face, argb(255, pal.accent), StringAlignmentNear, true);

    let stroke = (st.dpi as f32 / 96.0 * 1.4).max(1.2);
    let min_fill = if st.hot == Btn::Min { argb(255, pal.active) } else { argb(170, pal.hover) };
    let min_fg = if st.hot == Btn::Min { argb(255, pal.text) } else { argb(215, pal.dim) };
    draw_rounded_rect(g, l.min_btn, s(7) as f32, min_fill, Some((argb(140, pal.line), 1.0)));
    draw_stroke_icon(g, l.min_btn, false, min_fg, stroke);

    let (close_fill, close_fg, close_border) = if st.hot == Btn::Close {
        (argb(255, rgb(232, 17, 35)), 0xFFFF_FFFF, None)
    } else {
        (argb(170, pal.hover), argb(225, pal.dim), Some((argb(140, pal.line), 1.0)))
    };
    draw_rounded_rect(g, l.close_btn, s(7) as f32, close_fill, close_border);
    draw_stroke_icon(g, l.close_btn, true, close_fg, stroke);

    draw_text_gdip(g, &st.payload.title, l.title, s(15) as f32, true, face, argb(255, pal.text), StringAlignmentNear, true);
    draw_text_gdip(g, &st.payload.summary, l.summary, s(12) as f32, false, face, argb(225, pal.dim), StringAlignmentNear, true);
}

unsafe fn paint_qr_card(g: *mut GpGraphics, st: &QrState, l: &Layout, px_buf: &mut [u32], cw: i32, ch: i32, light: bool) {
    let pal = ui::pal();
    let s = |v: i32| sc_dpi(v, st.dpi);
    let card_border = if light { Some((argb(255, pal.line), 1.0)) } else { Some((argb(40, 0x00FF_FFFF), 1.0)) };
    draw_rounded_rect(g, l.qr_card, s(14) as f32, 0xFFFF_FFFF, card_border);
    let Some(nic) = st.current_nic() else { return };
    if nic.qr_size == 0 || nic.qr_bits.len() != nic.qr_size * nic.qr_size { return; }
    let card_side = (l.qr_card.right - l.qr_card.left).min(l.qr_card.bottom - l.qr_card.top);
    let quiet = s(12).max(card_side / 14);
    let inner = (card_side - quiet * 2).max(nic.qr_size as i32);
    let cell = (inner / nic.qr_size as i32).max(1);
    let total = cell * nic.qr_size as i32;
    let (ox, oy) = (l.qr_card.left + (card_side - total) / 2, l.qr_card.top + (card_side - total) / 2);
    for r in 0..nic.qr_size {
        let row_off = r * nic.qr_size;
        for c in 0..nic.qr_size {
            if nic.qr_bits[row_off + c] != 0 {
                let (x0, y0) = ((ox + c as i32 * cell).clamp(0, cw), (oy + r as i32 * cell).clamp(0, ch));
                let (x1, y1) = ((x0 + cell).clamp(0, cw), (y0 + cell).clamp(0, ch));
                for py in y0..y1 {
                    let dst = (py * cw) as usize;
                    for px in x0..x1 { px_buf[dst + px as usize] = 0xFF11_1318; }
                }
            }
        }
    }
}

unsafe fn paint_pending_banner(g: *mut GpGraphics, st: &QrState, l: &Layout, face: &str, light: bool) {
    let (Some(pc), Some(pend)) = (l.pending_card, &st.pending) else { return };
    let pal = ui::pal();
    let s = |v: i32| sc_dpi(v, st.dpi);
    let ok_col = rgb(40, 175, 96);
    let card_bg = argb(if light { 22 } else { 36 }, ok_col);
    draw_rounded_rect(g, pc, s(10) as f32, card_bg, Some((argb(140, ok_col), 1.0)));
    let line = format!("↓ {} ({})", pend.headline, pend.total_size);
    draw_text_gdip(g, &line, l.pending_text, s(12) as f32, true, face, argb(255, pal.text), StringAlignmentNear, true);

    let acc_col = if st.saving {
        mix_color(ok_col, pal.bg, 0.35)
    } else if st.hot == Btn::Accept {
        mix_color(ok_col, 0x00FF_FFFF, 0.14)
    } else {
        ok_col
    };
    draw_rounded_rect(g, l.accept_btn, s(7) as f32, argb(255, acc_col), None);
    let acc_lbl = if st.saving {
        t!("Сохранение…", "Saving…", ja: "保存中…", pt: "Salvando…", zh: "保存中…", es: "Guardando…", de: "Speichern…", fr: "Enregistrement…", tr: "Kaydediliyor…", tw: "儲存中…", ko: "저장 중…").into()
    } else if pend.count > 1 {
        tf!("Сохранить ({})", "Save ({})", ja: "保存 ({})", pt: "Salvar ({})", zh: "保存 ({})", es: "Guardar ({})", de: "Speichern ({})", fr: "Enregistrer ({})", tr: "Kaydet ({})", tw: "儲存 ({})", ko: "저장 ({})", pend.count)
    } else {
        t!("Сохранить", "Save", ja: "保存", pt: "Salvar", zh: "保存", es: "Guardar", de: "Speichern", fr: "Enregistrer", tr: "Kaydet", tw: "儲存", ko: "저장").into()
    };
    draw_text_gdip(g, &acc_lbl, l.accept_btn, s(11) as f32, true, face, 0xFFFF_FFFF, StringAlignmentCenter, true);

    let rej_bg = if !st.saving && st.hot == Btn::Reject { argb(255, rgb(210, 48, 64)) } else { argb(255, pal.hover) };
    let rej_fg = if !st.saving && st.hot == Btn::Reject { 0xFFFF_FFFF } else { argb(235, pal.text) };
    draw_rounded_rect(g, l.reject_btn, s(7) as f32, rej_bg, Some((argb(180, pal.line), 1.0)));
    let rej_lbl = t!("Отклонить", "Reject", ja: "拒否", pt: "Recusar", zh: "拒绝", es: "Rechazar", de: "Ablehnen", fr: "Refuser", tr: "Reddet", tw: "拒絕", ko: "거절");
    draw_text_gdip(g, rej_lbl, l.reject_btn, s(11) as f32, false, face, rej_fg, StringAlignmentCenter, true);
}

unsafe fn paint_footer(g: *mut GpGraphics, st: &QrState, l: &Layout, face: &str, light: bool) {
    let pal = ui::pal();
    let s = |v: i32| sc_dpi(v, st.dpi);
    if let Some(nic) = st.current_nic() {
        let multi = st.payload.nics.len() > 1;
        let nic_bg = if multi && st.hot == Btn::Nic { pal.active } else { mix_color(pal.bg, pal.text, if light { 0.05 } else { 0.06 }) };
        draw_rounded_rect(g, l.nic_pill, s(8) as f32, argb(255, nic_bg), Some((argb(180, pal.line), 1.0)));
        let lbl = if multi { format!("⇄  {} ({}/{})", nic.label, st.nic_idx + 1, st.payload.nics.len()) } else { nic.label.clone() };
        let nic_r = RECT { left: l.nic_pill.left + s(10), top: l.nic_pill.top, right: l.nic_pill.right - s(10), bottom: l.nic_pill.bottom };
        draw_text_gdip(g, &lbl, nic_r, s(11) as f32, false, face, argb(235, pal.text), StringAlignmentCenter, true);
        draw_text_gdip(g, &nic.url, l.url_row, s(11) as f32, false, face, argb(210, pal.dim), StringAlignmentCenter, true);
    }

    let copy_col = if st.toast.is_some() {
        rgb(40, 175, 96)
    } else if st.hot == Btn::Copy {
        mix_color(pal.accent, 0x00FF_FFFF, 0.14)
    } else {
        pal.accent
    };
    draw_rounded_rect(g, l.copy_btn, s(9) as f32, argb(255, copy_col), None);
    let copy_default = t!("Копировать", "Copy", ja: "コピー", pt: "Copiar", zh: "复制", es: "Copiar", de: "Kopieren", fr: "Copier", tr: "Kopyala", tw: "複製", ko: "복사");
    draw_text_gdip(g, st.toast.as_deref().unwrap_or(copy_default), l.copy_btn, s(12) as f32, true, face, 0xFFFF_FFFF, StringAlignmentCenter, true);

    let open_bg = if st.hot == Btn::Open { pal.active } else { pal.hover };
    draw_rounded_rect(g, l.open_btn, s(9) as f32, argb(255, open_bg), Some((argb(220, pal.line), 1.0)));
    let open_lbl = t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开", es: "Abrir", de: "Öffnen", fr: "Ouvrir", tr: "Aç", tw: "開啟", ko: "열기");
    draw_text_gdip(g, open_lbl, l.open_btn, s(12) as f32, false, face, argb(245, pal.text), StringAlignmentCenter, true);
}

pub(super) unsafe fn paint(h: HWND, st: &QrState) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(h, &mut ps);
    let (cw, ch) = (st.w.max(1), st.h.max(1));
    let mem = CreateCompatibleDC(hdc);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: cw, biHeight: -ch, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB,
        ..std::mem::zeroed()
    };
    let mut bits: *mut std::ffi::c_void = ptr::null_mut();
    let bmp = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if !bmp.is_null() && !bits.is_null() {
        let old = SelectObject(mem, bmp as HGDIOBJ);
        let pal = ui::pal();
        let light = winrust_common::style::style().light();
        let l = st.layout();
        let px_buf = std::slice::from_raw_parts_mut(bits as *mut u32, (cw * ch) as usize);
        px_buf.fill(argb(255, pal.bg));

        let mut gpbmp: *mut GpBitmap = ptr::null_mut();
        if GdipCreateBitmapFromScan0(cw, ch, cw * 4, PX_PARGB, bits as *mut u8, &mut gpbmp) == 0 && !gpbmp.is_null() {
            let mut g: *mut GpGraphics = ptr::null_mut();
            if GdipGetImageGraphicsContext(gpbmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
                let face = ui::ui_face();
                paint_header(g, st, &l, face, light);
                paint_qr_card(g, st, &l, px_buf, cw, ch, light);
                paint_pending_banner(g, st, &l, face, light);
                paint_footer(g, st, &l, face, light);
                draw_rounded_rect(g, RECT { left: 0, top: 0, right: cw - 1, bottom: ch - 1 }, sc_dpi(8, st.dpi) as f32, 0, Some((argb(180, pal.line), 1.0)));
                GdipDeleteGraphics(g);
            }
            GdipDisposeImage(gpbmp as *mut GpImage);
        }

        BitBlt(hdc, 0, 0, cw, ch, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp as HGDIOBJ);
    }
    DeleteDC(mem);
    EndPaint(h, &ps);
}
