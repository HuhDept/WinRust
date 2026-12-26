//! Text layouts, with optional OpenType features such as tabular figures.
use super::*;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_TEXT_RANGE,
    IDWriteFactory, IDWriteTextLayout, IDWriteTypography,
};

/// Applies `tnum` (tabular numerals) to the whole layout when asked.
unsafe fn tabular(dw: &IDWriteFactory, layout: &IDWriteTextLayout, len: u32) -> Option<()> {
    let typing: IDWriteTypography = unsafe { dw.CreateTypography() }.ok()?;
    let feat = DWRITE_FONT_FEATURE {
        nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
        parameter: 1,
    };
    unsafe { typing.AddFontFeature(feat) }.ok()?;
    let range = DWRITE_TEXT_RANGE { startPosition: 0, length: len };
    unsafe { layout.SetTypography(&typing, range) }.ok()?;
    Some(())
}

/// Builds a layout for `utf16` that fills `(w, h)`; with `tnum` its digits keep one width.
pub(super) unsafe fn make(
    dw: &IDWriteFactory,
    fmt: &IDWriteTextFormat,
    utf16: &[u16],
    w: f32,
    h: f32,
    tnum: bool,
) -> Option<IDWriteTextLayout> {
    let layout = unsafe { dw.CreateTextLayout(utf16, fmt, w, h) }.ok()?;
    if tnum {
        unsafe { tabular(dw, &layout, utf16.len() as u32) }?;
    }
    Some(layout)
}

/// Where a layout's box starts (Direct2D wants a `windows_numerics::Vector2`).
pub(super) fn origin(left: f32, top: f32) -> windows_numerics::Vector2 {
    windows_numerics::Vector2 { X: left, Y: top }
}
