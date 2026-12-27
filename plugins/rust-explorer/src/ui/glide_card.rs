#![allow(unsafe_op_in_unsafe_fn)]
//! The card of the gliding highlight (`glide`): its rounded shape, drawn once and blended in, or blended into a line of pixels.
use super::*;
use winrust_common::style::style;

/// A picture whose pixels are at hand, top row first; kept until another size is asked for.
#[derive(Clone, Copy)]
pub(crate) struct Raw { pub dc: HDC, bmp: HBITMAP, pub bits: *mut u32, pub w: i32, pub h: i32 }

pub(crate) struct Dib(pub Cell<Raw>);
impl Dib {
    const NONE: Raw = Raw { dc: ptr::null_mut(), bmp: ptr::null_mut(), bits: ptr::null_mut(), w: 0, h: 0 };
    pub(crate) const fn new() -> Self { Self(Cell::new(Self::NONE)) }

    /// The picture at this size, and whether it is a new, empty one. None: Windows has no memory for it.
    pub(crate) unsafe fn sized(&self, like: HDC, w: i32, h: i32) -> Option<(Raw, bool)> {
        let mut raw = self.0.get();
        if (w, h) == (raw.w, raw.h) { return Some((raw, false)); }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits: *mut std::ffi::c_void = ptr::null_mut();
        let new = CreateDIBSection(like, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if new.is_null() { return None; }
        if raw.dc.is_null() { raw.dc = CreateCompatibleDC(like); }
        if raw.dc.is_null() { DeleteObject(new); return None; }
        SelectObject(raw.dc, new);
        if !raw.bmp.is_null() { DeleteObject(raw.bmp); }
        raw = Raw { bmp: new, bits: bits as *mut u32, w, h, ..raw };
        self.0.set(raw);
        Some((raw, true))
    }
}
impl Dib {
    /// Gives the memory back; `sized` makes a new picture.
    pub(crate) fn clear(&self) {
        let raw = self.0.replace(Self::NONE);
        unsafe {
            if !raw.dc.is_null() { DeleteDC(raw.dc); }
            if !raw.bmp.is_null() { DeleteObject(raw.bmp); }
        }
    }
}
impl Drop for Dib {
    fn drop(&mut self) { self.clear(); }
}

/// The rounded card drawn once and blended in: GDI+ needs more time for its smooth corners than all the rest.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Look { pub w: i32, pub h: i32, pub rad: i32, pub color: u32 }

thread_local! {
    pub(crate) static NAV_SHAPE: (Dib, Cell<Option<Look>>) = const { (Dib::new(), Cell::new(None)) };
    pub(crate) static LIST_SHAPE: (Dib, Cell<Option<Look>>) = const { (Dib::new(), Cell::new(None)) };
}

/// How much of pixel (`x`, `y`) of the card is inside its rounded corners (0..1).
fn cover(look: Look, x: i32, y: i32) -> f32 {
    let rad = (look.rad.min(look.w).min(look.h)) as f32 / 2.0;
    let off = |v: i32, len: i32| (rad - (v.min(len - 1 - v) as f32 + 0.5)).max(0.0);
    let (dx, dy) = (off(x, look.w), off(y, look.h));
    if dx == 0.0 || dy == 0.0 { 1.0 } else { (rad + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0) }
}

pub(crate) fn radius() -> i32 { if style().square() { 0 } else { sc(10) } }

pub(crate) unsafe fn shape(dc: HDC, kept: &'static std::thread::LocalKey<(Dib, Cell<Option<Look>>)>, r: RECT, color: u32, alpha: f32) {
    let look = Look { w: r.right - r.left, h: r.bottom - r.top, rad: radius(), color };
    if look.w <= 0 || look.h <= 0 { return; }
    let Some((pic, new)) = kept.with(|k| k.0.sized(dc, look.w, look.h)) else { return };
    if new || kept.with(|k| k.1.replace(Some(look))) != Some(look) {
        GdiFlush();
        for (i, px) in std::slice::from_raw_parts_mut(pic.bits, (look.w * look.h) as usize).iter_mut().enumerate() {
            let c = cover(look, i as i32 % look.w, i as i32 / look.w);
            let part = |shift: u32| ((color >> shift & 255) as f32 * c).round() as u32;
            *px = ((255.0 * c).round() as u32) << 24 | part(0) << 16 | part(8) << 8 | part(16);
        }
        kept.with(|k| k.1.set(Some(look)));
    }
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (alpha * 255.0).round() as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
    AlphaBlend(dc, r.left, r.top, look.w, look.h, pic.dc, 0, 0, look.w, look.h, blend);
    winrust_common::style::finish(dc, r, pal().hover, look.rad); // the bevel or the glass of the classic styles
}

/// Row `y` of a card in `look`, `alpha` strong, blended over the pixels `line`, where the card starts at `left`.
pub(crate) fn tint(line: &mut [u32], left: usize, look: Look, y: i32, alpha: f32) {
    let c = (look.color & 255) << 16 | look.color & 0xFF00 | look.color >> 16 & 255;
    let blend = |px: &mut u32, a: u32| {
        let two = |v: u32, c: u32| (v * (256 - a) + c * a + 0x80_0080) >> 8 & 0xFF_00FF;
        *px = two(*px & 0xFF_00FF, c & 0xFF_00FF) | two(*px >> 8 & 0xFF, c >> 8 & 0xFF) << 8;
    };
    let (w, edge) = (look.w as usize, (look.rad as usize).min(look.w as usize / 2));
    let card = &mut line[left..left + w];
    for x in (0..edge).chain(w - edge..w) { blend(&mut card[x], (alpha * cover(look, x as i32, y) * 256.0).round() as u32); }
    let a = (alpha * 256.0).round() as u32;
    for px in &mut card[edge..w - edge] { blend(px, a); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_gives_its_memory_back() {
        use windows_sys::Win32::System::Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources};
        unsafe {
            let screen = GetDC(ptr::null_mut());
            let dib = Dib::new();
            let before = GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS);
            for i in 0..2000 {
                assert!(dib.sized(screen, 40 + i % 7, 20).is_some_and(|p| p.1 && !p.0.bits.is_null()));
                if i % 3 == 0 { dib.clear(); }
            }
            let (kept, _) = dib.sized(screen, 40, 20).unwrap();
            assert!(dib.sized(screen, 40, -(1 << 30)).is_none(), "no memory for it");
            assert_eq!(dib.0.get().bits, kept.bits, "the picture it had is still whole");
            dib.clear();
            dib.clear();
            assert!(dib.0.get().bits.is_null());
            let after = GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS);
            assert!(after < before + 100, "{before} -> {after}: other tests run beside this one, 2000 pictures do not");
            ReleaseDC(ptr::null_mut(), screen);
        }
    }

    #[test]
    fn only_the_corners_of_the_card_are_cut() {
        let look = Look { w: 40, h: 22, rad: 10, color: 0 };
        for (x, y) in [(0, 0), (39, 0), (0, 21), (39, 21)] { assert!(cover(look, x, y) < 0.1); }
        for (x, y) in [(5, 0), (0, 5), (20, 11), (34, 21), (39, 16)] { assert_eq!(cover(look, x, y), 1.0); }
        assert_eq!(cover(Look { rad: 0, ..look }, 0, 0), 1.0, "square styles");
    }

    #[test]
    fn a_blended_line_is_the_colour_of_the_card_and_leaves_the_rest() {
        let look = Look { w: 20, h: 22, rad: 10, color: 0x00FF_FFFF };
        let mut line = [0x0020_2020u32; 30];
        tint(&mut line, 5, look, 11, 0.055);
        assert_eq!((line[4], line[25]), (0x20_2020, 0x20_2020));
        assert!(line[5..25].iter().all(|&px| px == 0x2C_2C2C), "{:x?}", &line[5..25]);
        tint(&mut line, 5, Look { color: 0x0000_00FF, ..look }, 11, 1.0);
        assert_eq!(line[10], 0xFF_0000, "red is the high byte of a pixel and the low one of a colour");
    }
}
