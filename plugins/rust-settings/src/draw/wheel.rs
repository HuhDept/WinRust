//! Scroll only the foreground. Each tile contains premultiplied BGRA, never
//! pixels sampled from the stationary glass backdrop.
use super::*;
use std::cell::Cell;

const HEIGHT: i32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ThemeKey {
    colors: [u32; 12],
    online: Option<u32>,
    flags: u8,
    surfaces: Option<winrust_common::ui::Surfaces>,
}

impl ThemeKey {
    fn from_theme(t: Theme) -> Self {
        Self {
            colors: [t.bg, t.card, t.sep, t.hover, t.accent, t.fg, t.dim, t.off, t.good, t.warn, t.bad, t.on_accent],
            online: t.online,
            surfaces: t.surfaces,
            flags: u8::from(t.square) | (u8::from(t.contrast) << 1) | (u8::from(t.light) << 2) | (u8::from(t.themed) << 3),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Key {
    page: usize,
    dpi: i32,
    width: i32,
    height: i32,
    theme: ThemeKey,
}

struct Tile {
    y: i32,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}

impl Drop for Tile {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap as _);
            DeleteDC(self.dc);
        }
    }
}

struct LayerGuard;

impl LayerGuard {
    fn enter(dc: HDC) -> Self {
        LAYER.set(dc);
        Self
    }
}

impl Drop for LayerGuard {
    fn drop(&mut self) {
        LAYER.set(null_mut());
    }
}

#[derive(Default)]
struct Cache {
    key: Key,
    tiles: Vec<Tile>,
}

thread_local! {
    static CACHE: Cell<Cache> = Cell::new(Cache::default());
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static LAYER: Cell<HDC> = const { Cell::new(null_mut()) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn reset() {
    CACHE.take();
    GENERATION.set(GENERATION.get().wrapping_add(1));
}

pub(crate) fn transparent(dc: HDC) -> bool { !dc.is_null() && dc == LAYER.get() }
pub(crate) fn failed() { FAILED.set(true); }

fn supported(row: &Row) -> bool {
    match row {
        Row::Hint(row, _) | Row::Reveal(_, _, row) => supported(row),
        // These painters can copy opaque GDI bitmaps without an alpha channel.
        Row::Preview(_) | Row::Walls(..) | Row::Styles(_) | Row::Swatches(_) | Row::Arrange(_)
        | Row::Slider(_, _, Some(_)) | Row::Item(_, _, Cmd::Uninstall(..))
        | Row::BarPreview(..) | Row::BarPosition(_) => false,
        _ => true,
    }
}

fn tile_range(pos: i32, top: i32, bottom: i32) -> (i32, i32) {
    let first = (pos + top).div_euclid(HEIGHT) * HEIGHT;
    let last = (pos + bottom - 1).div_euclid(HEIGHT) * HEIGHT;
    (first, last)
}

unsafe fn raster(mem: HDC, area: ScrollArea, a: &App, y: i32, t: Theme) -> Option<Tile> {
    unsafe {
        let w = area.client.0;
        if w <= 0 {
            return None;
        }
        let len = usize::try_from(w).ok()?.checked_mul(HEIGHT as usize)?;
        let (bitmap, bits) = glass::dib(mem, w, HEIGHT)?;
        let dc = CreateCompatibleDC(mem);
        if dc.is_null() {
            DeleteObject(bitmap as _);
            return None;
        }
        let old = SelectObject(dc, bitmap as _);
        if old.is_null() {
            DeleteDC(dc);
            DeleteObject(bitmap as _);
            return None;
        }
        let tile = Tile { y, dc, bitmap, old };
        if bits.is_null() {
            return None;
        }
        bits.write_bytes(0, len);
        let rect = RECT { top: 0, bottom: HEIGHT, ..area.rows };
        let mut ink = Ink::new(rect, 1.0);
        let view = RECT { right: w, ..rect };
        FAILED.set(false);
        let _guard = LayerGuard::enter(dc);
        super::rows::paint_rows(dc, a, t, view, y, None, &mut ink);
        keys::paint(dc, a, &t, w, y);
        if !ink.flush_layer(dc, rect, a.dpi, &a.fonts, true) { failed(); }
        (!FAILED.get()).then_some(tile)
    }
}

pub(super) unsafe fn composite(mem: HDC, area: ScrollArea, a: &App, pos: i32, t: Theme) -> bool {
    if !LAYER.get().is_null() {
        return false;
    }
    let generation = GENERATION.get();
    let mut cache = CACHE.take();
    let key = Key {
        page: a.page,
        dpi: a.dpi,
        width: area.client.0,
        height: area.client.1,
        theme: ThemeKey::from_theme(t),
    };
    let r = area.rows;
    let w = r.right - r.left;
    if w <= 0 || r.left < 0 || r.right > area.client.0 || r.top < 0 || r.bottom > area.client.1 {
        return false;
    }
    let (first, last) = tile_range(pos, r.top, r.bottom);
    if cache.key != key || cache.tiles.is_empty() {
        let Some(page) = a.pages.get(a.page) else { return false; };
        if !page.rows.iter().all(supported) {
            return false;
        }
        cache = Cache { key, tiles: Vec::new() };
    }
    cache.tiles.retain(|tile| (first - HEIGHT..=last + HEIGHT).contains(&tile.y));
    for y in (first..=last).step_by(HEIGHT as usize) {
        if cache.tiles.iter().any(|tile| tile.y == y) {
            continue;
        }
        let Some(tile) = (unsafe { raster(mem, area, a, y, t) }) else {
            return false;
        };
        cache.tiles.push(tile);
    }
    if generation != GENERATION.get() {
        return false;
    }
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    for tile in &cache.tiles {
        let top = (tile.y - pos).max(r.top);
        let bottom = (tile.y - pos + HEIGHT).min(r.bottom);
        if top >= bottom {
            continue;
        }
        let src_y = top + pos - tile.y;
        let h = bottom - top;
        if unsafe { GdiAlphaBlend(mem, r.left, top, w, h, tile.dc, r.left, src_y, w, h, blend) } == 0 {
            return false;
        }
    }
    CACHE.set(cache);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_rejects_opaque_and_live_preview_rows() {
        assert!(supported(&Row::Header("Section".into())));
        assert!(supported(&Row::Info("Name".into(), "Value".into())));
        assert!(!supported(&Row::Preview(0)));
        assert!(!supported(&Row::Walls(vec![], 0)));
        assert!(!supported(&Row::Styles(0)));
        assert!(!supported(&Row::Swatches(0)));
        assert!(!supported(&Row::Arrange(0)));
        assert!(!supported(&Row::BarPreview(0, 0)));
        assert!(!supported(&Row::BarPosition(0)));
        assert!(!supported(&Row::Item("App".into(), String::new(), Cmd::Uninstall("rm".into(), None))));
        assert!(!supported(&Row::Hint(Box::new(Row::Preview(0)), "tip".into())));
    }

    #[test]
    fn tile_range_uses_euclidean_floor_for_negative_scroll() {
        assert_eq!(tile_range(0, 100, 356), (0, 256));
        assert_eq!(tile_range(-10, 0, 100), (-256, 0));
        assert_eq!(tile_range(-256, 0, 256), (-256, -256));
        assert_eq!(tile_range(256, 0, 256), (256, 256));
    }

    #[test]
    fn theme_key_tracks_colors_and_mode_flags() {
        let base = Theme {
            bg: 1, card: 2, sep: 3, hover: 4, accent: 5, fg: 6, dim: 7, off: 8,
            square: false, contrast: false, surfaces: None, light: false, themed: false,
            good: 9, online: None, warn: 10, bad: 11, on_accent: 12,
        };
        let a = ThemeKey::from_theme(base);
        assert_ne!(a, ThemeKey::from_theme(Theme { square: true, ..base }));
        assert_ne!(a, ThemeKey::from_theme(Theme { contrast: true, ..base }));
        assert_ne!(a, ThemeKey::from_theme(Theme { light: true, ..base }));
        assert_ne!(a, ThemeKey::from_theme(Theme { themed: true, ..base }));
        assert_ne!(a, ThemeKey::from_theme(Theme { bg: 99, ..base }));
        assert_ne!(a, ThemeKey::from_theme(Theme { online: Some(42), ..base }));
    }
}
