//! Cache the solid Settings surface for scroll repaints and page fades.
use super::*;

type Key = (i32, i32, i32, u32, u32, bool, Option<(u32, u16)>, u32);

fn back_key(cw: i32, ch: i32, dpi: i32, t: &Theme, grain: u16) -> Key {
    (cw, ch, dpi, t.bg, t.fg, t.light, t.themed.then_some((t.card, grain)), t.nav_tint())
}

struct Back {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    key: Key,
}

impl Drop for Back {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp as _);
            DeleteDC(self.dc);
        }
    }
}

thread_local! { static BACK: RefCell<Option<Back>> = const { RefCell::new(None) } }

/// Copies the picture behind everything (background, sidebar, header line) to `mem`, drawing it first when the window's
/// size, palette or grain changed.
pub(crate) unsafe fn backdrop(mem: HDC, cw: i32, ch: i32, t: &Theme, dpi: i32) {
    let key = back_key(cw, ch, dpi, t, style::atmos::config().grain);
    BACK.with_borrow_mut(|b| unsafe {
        if b.as_ref().is_none_or(|b| b.key != key) {
            *b = None;
            *b = draw_back(mem, key, t);
        }
        match b {
            Some(b) => _ = BitBlt(mem, 0, 0, cw, ch, b.dc, 0, 0, SRCCOPY),
            None => shape(mem, RECT { left: 0, top: 0, right: cw, bottom: ch }, t.bg, 0),
        }
    });
}

unsafe fn draw_back(like: HDC, key: Key, t: &Theme) -> Option<Back> {
    let (cw, ch, dpi, _, _, _, matte, tint) = key;
    if cw <= 0 || ch <= 0 {
        return None;
    }
    let p = |v: i32| v * dpi / 96;
    unsafe {
        let (bmp, bits) = dib(like, cw, ch)?;
        let dc = CreateCompatibleDC(like);
        let back = Back { dc, bmp, old: SelectObject(dc, bmp as _), key };
        let all = RECT { left: 0, top: 0, right: cw, bottom: ch };
        let side = p(SIDE);
        if let Some((surface, _)) = matte {
            style::atmos::fill(dc, 0, 0, side.min(cw), ch, t.bg);
            if cw > side { style::atmos::fill(dc, side, 0, cw - side, ch, surface); }
        } else {
            let dst = std::slice::from_raw_parts_mut(bits, cw as usize * ch as usize);
            dst.fill(style::colorref_to_rgb(t.bg));
        }
        with_canvas(dc, |g| {
            let line = if t.light { 0.10 } else { 0.13 };
            if matte.is_none() {
                fill_rounded_on(g, RECT { right: side, ..all }, tint, if t.light { 0.025 } else { 0.035 }, 0);
            }
            fill_rounded_on(g, RECT { left: side, right: side + 1, ..all }, t.fg, line, 0);
            fill_rounded_on(g, RECT { left: side + 1, top: p(HEAD) - 1, right: cw, bottom: p(HEAD) }, t.fg, line, 0);
        });
        GdiFlush(); // the pixels are read back by the copies below
        Some(back)
    }
}

/// Fades what is drawn in `r` back into the picture behind it: `a` 0 leaves it alone, 1 hides it.
pub(crate) unsafe fn fade(mem: HDC, r: RECT, a: f32) {
    let alpha = (a.clamp(0.0, 1.0) * 255.0) as u8;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if alpha == 0 || w <= 0 || h <= 0 {
        return;
    }
    BACK.with_borrow(|b| {
        if let Some(b) = b {
            let f = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: 0 };
            unsafe { GdiAlphaBlend(mem, r.left, r.top, w, h, b.dc, r.left, r.top, w, h, f) };
        }
    });
}

/// A 32-bit picture in memory (top row first) and its pixels.
pub(crate) unsafe fn dib(like: HDC, w: i32, h: i32) -> Option<(HBITMAP, *mut u32)> {
    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(like, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        (!bmp.is_null()).then_some((bmp, bits as *mut u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_cache_tracks_colors_and_only_active_grain() {
        let t = Theme { themed: false, ..theme() };
        let key = |t: Theme, grain| back_key(1010, 740, 96, &t, grain);
        assert_eq!(key(t, 0), key(t, 25));
        assert_ne!(key(t, 0), key(Theme { bg: t.bg ^ 1, ..t }, 0));
        let matte = Theme { themed: true, ..t };
        assert_ne!(key(t, 0), key(matte, 0));
        assert_ne!(key(matte, 0), key(matte, 25));
    }
}
