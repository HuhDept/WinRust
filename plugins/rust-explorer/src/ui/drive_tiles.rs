//! This PC in the icon views: a drive is a tile with its icon, name, usage bar and free space, in every size Ctrl+wheel steps
//! through, as in Explorer. The list view knows a tile as one big (empty) picture plus the label's line, so its own hit
//! test, keyboard and scrolling work on whole tiles; the tile itself is painted here.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::{Graphics::GdiPlus::*, UI::Input::KeyboardAndMouse::GetFocus};

const PAD: i32 = 10; // from the card's edge to what is on it, and between the icon and the text
const TEXT_W: i32 = 200; // the text and the bar are never narrower
const TITLE_H: i32 = 20;
const BAR_H: i32 = 8;
const NOTE_H: i32 = 18;
const BAR_GAP: i32 = 3; // above and below the bar
const TEXT_H: i32 = TITLE_H + BAR_GAP + BAR_H + BAR_GAP + NOTE_H;

/// The size of a tile with its margins, in logical pixels, and whether the text stands beside the icon or under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tile { pub(crate) w: i32, pub(crate) h: i32, pub(crate) icon: i32, pub(crate) beside: bool }

/// The tile for a picture size of the icon views (one of THUMB_SIZES).
pub(crate) fn tile(icon: i32) -> Tile {
    let beside = icon <= 96;
    let (w, h) = if beside { (icon + PAD + TEXT_W, icon.max(TEXT_H)) } else { (icon.max(TEXT_W), icon + PAD + TEXT_H) };
    Tile { w: w + 2 * (PAD + GRID_CARD_X), h: h + 2 * PAD + GRID_CARD_TOP + GRID_CARD_BOTTOM, icon, beside }
}

thread_local! { static IMAGES: Cell<isize> = const { Cell::new(0) }; } // the empty image list that gives the tiles their size

/// `list` shows This PC as tiles now.
pub(crate) fn on(list: HWND) -> bool {
    ST.with(|c| c.try_borrow().is_ok_and(|s| s.thumbs && s.main_list == list && this_pc(&s.dir))) && !searching()
}

/// Gives `list` cells of the current tile size.
pub(crate) unsafe fn lay_out(list: HWND, line_h: i32) {
    let t = tile(view_size());
    let (cw, ch) = (sc(t.w), sc(t.h));
    let new = ImageList_Create(cw, (ch - line_h).max(1), ILC_COLOR32, 1, 1) as isize;
    if new == 0 { return; }
    put(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, new);
    let old = IMAGES.replace(new);
    if old != 0 { ImageList_Destroy(old as _); }
    let gap = compact::cur();
    put(list, LVM_SETICONSPACING, 0, (((ch + sc(gap.grid_gap_y)) as isize) << 16) | (cw + sc(gap.grid_gap_x)) as isize);
}

/// `list` shows something else again: it gets the pictures' image list back.
pub(crate) unsafe fn leave(list: HWND) {
    let il = IMAGES.replace(0);
    if il == 0 { return; }
    if put(list, LVM_GETIMAGELIST, LVSIL_NORMAL as usize, 0) == il {
        put(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, ST.with_borrow(|s| s.himl));
    }
    ImageList_Destroy(il as _);
}

/// The usage bar of a drive like Windows' "This PC": accent, red once the drive is more than 90 % full.
pub(crate) unsafe fn usage_bar(dc: HDC, bar: RECT, back: u32, (free, total): (u64, u64)) {
    let (h, used) = (bar.bottom - bar.top, 1.0 - free as f32 / total as f32);
    fill(dc, bar, mix(back, pal().text, 0.12), h);
    let w = ((bar.right - bar.left) as f32 * used) as i32;
    fill(dc, rc(bar.left, bar.top, bar.left + w.max(h), bar.bottom), if used > 0.9 { winrust_common::style::BAD } else { pal().accent }, h);
}

/// "56 GB free of 238 GB"
pub(crate) fn free_text((free, total): (u64, u64)) -> String {
    let gb = |b: u64| b as f64 / 1_073_741_824.0;
    // whole gigabytes would read "0 GB", or a number of four digits
    if free < 1 << 30 || !(10 << 30..1 << 40).contains(&total) {
        trf!("rust_explorer.free_of", size_text(free), size_text(total))
    } else {
        trf!("rust_explorer.gb_free_of_gb", format!("{:.0}", gb(free)), format!("{:.0}", gb(total)))
    }
}

/// NM_CUSTOMDRAW of the list while it shows tiles.
pub(crate) unsafe fn draw(cd: &NMLVCUSTOMDRAW) -> LRESULT {
    let (dc, list, i) = (cd.nmcd.hdc, cd.nmcd.hdr.hwndFrom, cd.nmcd.dwItemSpec);
    match cd.nmcd.dwDrawStage {
        CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize,
        CDDS_POSTPAINT => {
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(list, &mut cr);
            if let Some(mr) = marquee_rect_for(list) { draw_marquee(dc, cr, mr); }
            CDRF_DODEFAULT as isize
        }
        CDDS_ITEMPREPAINT => {
            let row = ST.with(|c| c.try_borrow().ok().and_then(|s| s.rows.get(i).map(|r| (r.name.clone(), r.icon))));
            let Some((name, raw_icon)) = row else { return CDRF_DODEFAULT as isize };
            let icon = resolve_tile_icon(&name, raw_icon);
            if raw_icon < 0 && icon >= 0 {
                let _ = ST.with(|c| c.try_borrow_mut().map(|mut s| {
                    if let Some(r) = s.rows.get_mut(i) && r.name == name { r.icon = icon; }
                }));
            }
            let t = tile(view_size());
            let mut r = RECT { left: LVIR_ICON as i32, ..std::mem::zeroed() };
            SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize);
            let mid = (r.left + r.right) / 2;
            let cell = rc(mid - sc(t.w) / 2, r.top, mid - sc(t.w) / 2 + sc(t.w), r.top + sc(t.h));
            let r = super::theme_bridge::resolve_theme(); let b = CreateSolidBrush(super::theme_bridge::listbg_resolved(&r));
            FillRect(dc, &cell, b);
            DeleteObject(b);
            let sel = SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_DROPHILITED) as isize) != 0; // or a drag is over it
            let hot = ROWHOT.get() == i as isize;
            draw_tile(dc, grid_card_rect(cell), t, &name, icon, card_bg(sel, hot, GetFocus() == list), hot);
            CDRF_SKIPDEFAULT as isize
        }
        _ => CDRF_DODEFAULT as isize,
    }
}

unsafe fn draw_tile(dc: HDC, card: RECT, t: Tile, root: &str, icon: i32, back: u32, hot: bool) {
    let Some((title, kind, cap)) = drive_info(root) else { return };
    let r = super::theme_bridge::resolve_theme(); if back != super::theme_bridge::listbg_resolved(&r) { fill(dc, card, back, sc(10)); }
    let (pad, px) = (sc(PAD), sc(t.icon));
    let text_h = sc(if cap.is_some() { TEXT_H } else { TITLE_H + NOTE_H }); // a drive without a known capacity has no bar
    let (ix, iy, left, mut y) = if t.beside {
        let mid = (card.top + card.bottom) / 2;
        (card.left + pad, mid - px / 2, card.left + 2 * pad + px, mid - text_h / 2)
    } else {
        ((card.left + card.right - px) / 2, card.top + pad, card.left + pad, card.top + 2 * pad + px)
    };
    draw_icon(dc, icon, ix, iy, px);
    let (right, align) = (card.right - pad, if t.beside { DT_LEFT } else { DT_CENTER });
    let (f_name, f_note) = list_fonts();
    SetBkMode(dc, TRANSPARENT as i32);
    let name_font = list_name_font(f_name, hot);
    let old = SelectObject(dc, name_font as HFONT);
    text(dc, &title, rc(left, y, right, y + sc(TITLE_H)), pal().text, align);
    y += sc(TITLE_H);
    if let Some(cap) = cap {
        y += sc(BAR_GAP);
        usage_bar(dc, rc(left, y, right, y + sc(BAR_H)), back, cap);
        y += sc(BAR_H + BAR_GAP);
    }
    SelectObject(dc, f_note as HFONT);
    text(dc, &cap.map_or_else(|| kind.to_string(), free_text), rc(left, y, right, y + sc(NOTE_H)), pal().dim, align);
    SelectObject(dc, old);
}

/// Resolves a drive tile's system image-list index, recovering from `DRIVES`/`DEVICES` (or stock drive icon)
/// if `row.icon` was cleared (e.g. during a shell image-list refresh).
fn resolve_tile_icon(root: &str, icon: i32) -> i32 {
    if icon >= 0 { return icon; }
    let cached = drive_row_icon(root);
    if cached >= 0 { cached } else { stock_icon(SIID_DRIVEFIXED) }
}

/// The system image list's icon `idx` at `px` pixels, from its sharpest source.
unsafe fn draw_icon(dc: HDC, idx: i32, x: i32, y: i32, px: i32) {
    let (bmp, mut g) = (crate::desk_icons::ensure_cached(idx, px), ptr::null_mut());
    let drawn = if !bmp.is_null() && GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
        let ok = GdipDrawImageRectI(g, bmp as *mut GpImage, x, y, px, px) == 0;
        GdipDeleteGraphics(g);
        ok
    } else {
        false
    };
    if !drawn && idx >= 0 {
        ImageList_Draw(small_icons() as _, idx, dc, x, y, ILD_TRANSPARENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_tile_icon_recovers_from_drives_and_devices_when_row_icon_is_cleared() {
        let old_drives = DRIVES.take();
        let old_devs = DEVICES.take();
        let phone = PathBuf::from(crate::sh::PORTABLE).join("XPLORE 6");
        DRIVES.set(vec![Drive { root: r"C:\".into(), title: "Charlie (C:)".into(), kind: "Local disk", cap: None, icon: SIID_DRIVEFIXED, sys: 42 }]);
        DEVICES.set(vec![crate::sh::PortableDevice { name: "XPLORE 6".into(), path: phone.clone(), icon: 77 }]);

        assert_eq!(resolve_tile_icon(r"C:\", 99), 99, "existing valid icon stays untouched");
        assert_eq!(resolve_tile_icon(r"C:\", -1), 42, "cleared drive row recovers from DRIVES");
        assert_eq!(resolve_tile_icon(&phone.to_string_lossy(), -1), 77, "cleared portable device recovers from DEVICES");
        assert!(resolve_tile_icon(r"Z:\", -1) >= 0, "unknown drive falls back to stock fixed-drive icon");

        DRIVES.set(old_drives);
        DEVICES.set(old_devs);
    }

    #[test]
    fn every_view_size_has_a_tile_that_holds_its_icon_and_text() {
        for size in THUMB_SIZES {
            let t = tile(size);
            let (w, h) = (t.w - 2 * (PAD + GRID_CARD_X), t.h - 2 * PAD - GRID_CARD_TOP - GRID_CARD_BOTTOM);
            let (need_w, need_h) = if t.beside { (size + PAD + TEXT_W, size.max(TEXT_H)) } else { (size.max(TEXT_W), size + PAD + TEXT_H) };
            assert!(w >= need_w && h >= need_h, "{size}: {t:?}");
        }
    }

    #[test]
    fn a_bigger_view_never_has_a_lower_tile() {
        assert!(THUMB_SIZES.windows(2).all(|s| tile(s[0]).h <= tile(s[1]).h));
        assert!(tile(96).beside && !tile(128).beside);
    }

    #[test]
    fn free_space_is_told_in_whole_gigabytes() {
        assert_eq!(free_text((60 << 30, 238 << 30)), "Свободно 60 ГБ из 238 ГБ");
        assert_eq!(free_text((300 << 30, 2 << 40)), "300.00 GB свободно из 2.00 TB");
    }
}
