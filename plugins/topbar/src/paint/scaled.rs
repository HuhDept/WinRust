//! Scaled copies of the bar fonts for the macOS-like hover growth (`text_scaled`).

use super::*;

thread_local! {
    // (base font and scaled height, HFONT). The font stays alive for the deferred DirectWrite pass (and its GDI
    // fallback); none is created while the pointer rests in place.
    static SCALED_FONTS: RefCell<[(u64, HFONT); 16]> = const { RefCell::new([(0, null_mut()); 16]) };
}

/// A cached copy of the font selected in `dc` with its height multiplied by `s`; `null_mut()` when the metric cannot
/// be read.
unsafe fn scaled_font(dc: HDC, s: f32) -> HFONT {
    let base = GetCurrentObject(dc, OBJ_FONT as u32) as HFONT;
    if base.is_null() { return null_mut(); }
    let mut lf: LOGFONTW = zeroed();
    if GetObjectW(base as HGDIOBJ, size_of::<LOGFONTW>() as i32, &mut lf as *mut _ as *mut std::ffi::c_void) == 0 { return null_mut(); }
    lf.lfHeight = (lf.lfHeight as f32 * s).round() as i32;
    let key = (base as usize as u64).wrapping_shl(20) ^ (lf.lfHeight as u32 as u64) ^ 1;
    if let Some(f) = SCALED_FONTS.with_borrow(|c| c.iter().find(|(k, _)| *k == key).map(|(_, f)| *f))
        && !f.is_null()
    {
        return f;
    }
    let f = CreateFontIndirectW(&lf);
    if f.is_null() { return null_mut(); }
    SCALED_FONTS.with_borrow_mut(|c| {
        let slot = c.iter().position(|(k, _)| *k == 0 || *k == key).unwrap_or(0);
        if c[slot].0 != 0 && !c[slot].1.is_null() { DeleteObject(c[slot].1); }
        c[slot] = (key, f);
    });
    f
}

/// `text` with the selected font enlarged (or shrunk) by `scale` about the rectangle's centre, restoring the font
/// after. Used for the macOS-like icon growth; no font is created while `scale` is 1.
pub(crate) unsafe fn text_scaled(dc: HDC, s: &str, r: RECT, c: u32, flags: u32, scale: f32) {
    let f = if (scale - 1.0).abs() < 0.01 { null_mut() } else { scaled_font(dc, scale) };
    if f.is_null() {
        text(dc, s, r, c, flags);
        return;
    }
    let old = SelectObject(dc, f);
    text(dc, s, r, c, flags);
    SelectObject(dc, old);
}
