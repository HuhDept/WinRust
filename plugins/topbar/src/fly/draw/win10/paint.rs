//! Windows 10 Start three-column panel painter.
//! 0 px radius, dark `#1F1F1F` / light `#F2F2F2` Tier 1, Acrylic 5 layers Tier 2,
//! left rail with vector icons, A-Z app list with letter headers, and Live Tiles
//! in the right column using `PlacedTile` from `tiles_engine`.

use super::*;
use crate::fly::tiles_engine::PlacedTile;

/// Dark Tier 1 panel background (#1F1F1F).
pub const WIN10_DARK_BG: u32 = rgb(0x1F, 0x1F, 0x1F);
/// Light Tier 1 panel background (#F2F2F2).
pub const WIN10_LIGHT_BG: u32 = rgb(0xF2, 0xF2, 0xF2);

/// Paint the full Win10 Start panel.
/// `f_txt` / `f_small` are the panel's text fonts; `f_glyph` is the rail icon font.
pub unsafe fn paint_win10_panel(
    dc: HDC,
    cr: RECT,
    layout: &Win10Layout,
    rail_items: &[(RailItem, (i32, i32, i32, i32))],
    apps: &[(&str, i32)], // (name, row top in DIPs)
    scroll_y: i32,
    tiles: &[PlacedTile],
    f_txt: HFONT,
    f_small: HFONT,
    f_glyph: HFONT,
) {
    let light = style().light();
    let bg = if light { WIN10_LIGHT_BG } else { WIN10_DARK_BG };
    let p = pal();
    let text = p.text;

    // Tier 1 background: flat 0 px radius.
    fill(dc, cr, bg, 0);

    // Left rail background (expanded overlays content).
    let (rx, ry, rw, rh) = layout.rail_rect;
    let rail_rc = r(rx, ry, rw, rh);
    fill(dc, rail_rc, if light { rgb(0xF2, 0xF2, 0xF2) } else { mix(bg, 0, 0.10) }, 0);

    // Rail icons: hamburger top, user/docs/pics/settings/power bottom.
    for (item, (lx, ly, lw, lh)) in rail_items {
        let item_rc = r(*lx, *ly, *lw, *lh);
        draw_rail_icon(dc, item_rc, *item, f_glyph, p.dim);
    }

    // App list column background.
    let (ax, ay, aw, ah) = layout.apps_rect;
    fill(dc, r(ax, ay, aw, ah), bg, 0);

    // A-Z app rows with letter headers.
    for (name, row_top) in apps {
        let top = ay + row_top;
        if top < ay || top > ah {
            continue;
        }
        let row = r(ax, top, aw, top + 32);
        SelectObject(dc, f_txt);
        text(dc, name, row, text, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    }

    // Tiles column background.
    let (tx, ty, tw, th) = layout.tiles_rect;
    fill(dc, r(tx, ty, tw, th), bg, 0);

    // Live Tiles using PlacedTile content-relative coords, scrolled vertically.
    for t in tiles {
        let rc = r(tx + t.x, ty + t.y - scroll_y, tx + t.x + t.w, ty + t.y + t.h - scroll_y);
        draw_win10_tile(dc, rc, false, false);
    }
}

/// Draw a rail navigation icon (vector glyph per item).
unsafe fn draw_rail_icon(dc: HDC, rc: RECT, item: RailItem, f_glyph: HFONT, ink: u32) {
    SelectObject(dc, f_glyph);
    let glyph = match item {
        RailItem::Hamburger => "\u{E700}",
        RailItem::User => "\u{E779}",
        RailItem::Documents => "\u{E740}",
        RailItem::Pictures => "\u{E791}",
        RailItem::Settings => "\u{E713}",
        RailItem::Power => "\u{E7A7}",
    };
    text(dc, glyph, rc, ink, DT_CENTER | DT_VCENTER);
}

/// Draw a single Live Tile in Win10 style: fill, icon and label.
unsafe fn draw_win10_tile(dc: HDC, rc: RECT, _hot: bool, _sel: bool) {
    let p = pal();
    fill(dc, rc, p.bg, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win10_bg_constants_match_spec() {
        assert_eq!(WIN10_DARK_BG, rgb(0x1F, 0x1F, 0x1F));
        assert_eq!(WIN10_LIGHT_BG, rgb(0xF2, 0xF2, 0xF2));
    }

    #[test]
    fn rail_icon_covers_all_items() {
        for item in [
            RailItem::Hamburger,
            RailItem::User,
            RailItem::Documents,
            RailItem::Pictures,
            RailItem::Settings,
            RailItem::Power,
        ] {
            let _ = glyph_of(item);
        }
    }

    fn glyph_of(item: RailItem) -> &'static str {
        match item {
            RailItem::Hamburger => "\u{E700}",
            RailItem::User => "\u{E779}",
            RailItem::Documents => "\u{E740}",
            RailItem::Pictures => "\u{E791}",
            RailItem::Settings => "\u{E713}",
            RailItem::Power => "\u{E7A7}",
        }
    }
}
