// Static alpha masks from upstream SVG geometry. The bar chooses the ink at paint time.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipDrawImageRectI, GdipDisposeImage, GdipSetInterpolationMode,
    GdipSetPixelOffsetMode, InterpolationModeHighQualityBicubic, PixelOffsetModeHighQuality,
};

const SIDE: usize = 48;
const AREA: usize = SIDE * SIDE;
const COUNT: usize = 34;
const MASKS: &[u8; AREA * COUNT * 5] = include_bytes!("system-icons.alpha");
pub(crate) const NAMES: [&str; 6] = ["Classic", "Lucide", "Fluent", "Rounded", "ItsHover", "Compact"];

fn mask(theme: u32, glyph: usize) -> Option<&'static [u8]> {
    if !(1..NAMES.len() as u32).contains(&theme) || glyph >= COUNT { return None; }
    let start = ((theme as usize - 1) * COUNT + glyph) * AREA;
    Some(&MASKS[start..start + AREA])
}

fn sound(level: i32, muted: bool) -> usize {
    if muted || level == 0 { 5 } else if level < 34 { 6 } else if level < 67 { 7 } else { 8 }
}

fn power(pct: i32, ac: bool) -> usize {
    if ac { 12 } else if pct <= 20 { 9 } else if pct < 75 { 10 } else { 11 }
}

pub(crate) unsafe fn speaker(dc: HDC, cx: i32, cy: i32, side: i32, ink: u32) -> bool {
    let (level, muted) = VOL.get();
    draw(dc, cx, cy, side, sound(level, muted), ink)
}

pub(crate) unsafe fn battery(dc: HDC, cx: i32, cy: i32, side: i32, ink: u32) -> bool {
    let (pct, ac) = BAT.get();
    draw(dc, cx, cy, side, power(pct, ac), ink)
}

pub(super) unsafe fn network(dc: HDC, cx: i32, cy: i32, side: i32, ink: u32) -> bool {
    let id = match net() {
        Link::Wifi(q) => (arcs_lit(q) - 1) as usize,
        Link::Offline => 3,
        Link::Cable => 4,
        Link::NoInternet(_) => return false, // preserve the warning and the signal level
    };
    draw(dc, cx, cy, side, id, ink)
}


// Tile IDs are stable even when the user hides or reorders tiles. Keep the foreground
// chosen by the panel, particularly on a filled accent badge.
fn tile_id(i: usize, quality: i32) -> Option<usize> {
    match i {
        0 if quality < 0 => Some(3),
        0 => Some((arcs_lit(quality) - 1) as usize),
        1..=11 => Some(12 + i),
        _ => None,
    }
}

pub(crate) unsafe fn tile(dc: HDC, i: usize, q: i32, rc: RECT, ink: u32) -> bool {
    let Some(id) = tile_id(i, q) else { return false };
    panel_icon(dc, rc, ink, id, 20)
}

unsafe fn panel_icon(dc: HDC, rc: RECT, ink: u32, id: usize, size: i32) -> bool {
    let theme = opt(Opt::SystemIcons);
    let Some(alpha) = mask(theme, id) else { return false };
    let side = sc(size - if theme == 5 { 2 } else { 0 }).min(rc.right-rc.left).min(rc.bottom-rc.top);
    render(dc, (rc.left+rc.right)/2, (rc.top+rc.bottom)/2, side.max(1), ink, alpha)
}

pub(crate) unsafe fn control(dc: HDC, glyph: &str, rc: RECT, ink: u32, flags: u32) {
    let id = match glyph {
        "\u{E706}" => 24, // brightness
        "\u{F4C3}" | "\u{E9E9}" => 25, // mixer
        "\u{E892}" => 26,
        "\u{E768}" => 27,
        "\u{E769}" => 28,
        "\u{E893}" => 29,
        "\u{E713}" => 30, // settings
        "\u{E76C}" => 31,
        "\u{E711}" => 32,
        "\u{E7F5}" => 33,
        "\u{E74F}" | "\u{E767}" => { let (v,m) = VOL.get(); sound(v,m) }
        "\u{E83E}" | "\u{E83F}" => { let (pct,ac) = BAT.get(); power(pct,ac) }
        _ => COUNT,
    };
    let size = match id { 31 | 32 => 15, 9..=12 => 22, _ => 19 };
    if !panel_icon(dc, rc, ink, id, size) {
        text(dc, glyph, rc, ink, flags);
    }
}

unsafe fn draw(dc: HDC, cx: i32, cy: i32, size: i32, id: usize, ink: u32) -> bool {
    let theme = opt(Opt::SystemIcons);
    let Some(alpha) = mask(theme, id) else { return false };
    let side = if theme == 5 { size * 9 / 10 } else { size }.max(1);
    let light = (ink & 255) + ((ink >> 8) & 255) + ((ink >> 16) & 255) > 382;
    let color = match (theme, id, light) {
        (4, 0..=2, true) => 0xffd680,
        (4, 0..=2, false) => 0x914c00,
        (4, 5, true) => 0x8b97ff,
        (4, 5, false) => 0x2525b0,
        (4, 12, true) => 0xd0ea78,
        (4, 12, false) => 0x486900,
        _ => ink,
    };
    let color = if id == 12 && crate::paint::CHARGING.load(Relaxed) && BAT.get().0 < 100 && opt(Opt::NoChargeAnim) == 0 {
        let phase = (now_ms() % 2400) as f32 / 2400.0;
        mix(color, pal().text, 0.28 * (1.0 - (2.0 * phase - 1.0).abs()))
    } else { color };
    render(dc, cx, cy, side, color, alpha)
}

unsafe fn render(dc: HDC, cx: i32, cy: i32, side: i32, color: u32, alpha: &[u8]) -> bool {
    let [r,g,b,_] = color.to_le_bytes();
    let mut pixels = [0u32; AREA];
    for (p, a) in pixels.iter_mut().zip(alpha) {
        *p = u32::from_le_bytes([b,g,r,*a]);
    }
    let mut bitmap = null_mut();
    let n = SIDE as i32;
    // PixelFormat32bppARGB. pixels remains alive until the GDI+ image is disposed.
    if GdipCreateBitmapFromScan0(n, n, n * 4, 0x0026_200A, pixels.as_mut_ptr().cast(), &mut bitmap) != 0 { return false; }
    let mut graphics = null_mut();
    let mut drawn = false;
    if GdipCreateFromHDC(dc, &mut graphics) == 0 {
        GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
        GdipSetPixelOffsetMode(graphics, PixelOffsetModeHighQuality);
        drawn = GdipDrawImageRectI(graphics, bitmap.cast(), cx - side/2, cy - side/2, side, side) == 0;
        GdipDeleteGraphics(graphics);
    }
    GdipDisposeImage(bitmap.cast());
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_visible_masks_and_an_unpainted_border_area() {
        assert!(mask(0, 0).is_none());
        assert!(mask(u32::MAX, 1).is_none());
        assert!(mask(1, COUNT).is_none());
        for t in 1..6 {
            for i in 0..COUNT {
                let pixels = mask(t,i).unwrap();
                assert!(pixels.iter().any(|&a| a > 128));
                assert!(pixels.contains(&0));
            }
        }
    }

    #[test]
    fn render_all_masks_to_a_windows_memory_dc() {
        use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::GdiplusShutdown};
        unsafe {
            let mut token = 0;
            let mut startup: GdiplusStartupInput = zeroed();
            startup.GdiplusVersion = 1;
            assert_eq!(GdiplusStartup(&mut token, &startup, null_mut()), 0);
            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, 64, 64);
            let old = SelectObject(dc, bmp);
            for a in MASKS.chunks_exact(AREA) {
                for side in [16, 24, 32, 48] {
                    PatBlt(dc, 0, 0, 64, 64, BLACKNESS);
                    assert!(render(dc, 32, 32, side, 0xffffff, a));
                    assert!((8..56).step_by(2).any(|x| (8..56).step_by(2).any(|y| GetPixel(dc, x, y) > 0)));
                    assert_eq!(GetPixel(dc, 0, 0), 0);
                }
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
            GdiplusShutdown(token);
        }
    }

    #[test]
    fn panel_and_bar_use_ascending_wifi_levels() {
        assert_eq!([-1,0,33,34,66,67,100].map(|q| tile_id(0,q)), [3,0,0,1,1,2,2].map(Some));
        for theme in 1..6 {
            let [weak, medium, strong] = [0,1,2].map(|i| mask(theme,i).unwrap().iter().map(|&a| a as u32).sum::<u32>());
            assert!(weak < medium && medium < strong);
            for i in 1..12 { assert!(mask(theme, tile_id(i,0).unwrap()).is_some()); }
        }
    }

    #[test]
    fn flags_override_numeric_levels() {
        assert_eq!(sound(95,true),5);
        assert_eq!([0,1,34,67].map(|v| sound(v,false)),[5,6,7,8]);
        assert_eq!([4,41,95].map(|v| power(v,false)),[9,10,11]);
        assert_eq!(power(4,true),12);
    }
}
