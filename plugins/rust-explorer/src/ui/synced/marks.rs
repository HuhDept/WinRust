//! The sync state on the pictures of the icon views.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

/// Where the state sits on a picture: its top right corner, which no other mark uses. On a small icon it is a corner of it.
fn corner(picture: RECT) -> RECT {
    let px = picture.right - picture.left;
    if px < sc(32) { return rc(picture.right - sc(9), picture.bottom - sc(9), picture.right + sc(3), picture.bottom + sc(3)); }
    let (side, gap) = ((px / 4).clamp(sc(16), sc(22)), (px / 24).min(sc(4)));
    rc(picture.right - gap - side, picture.top + gap, picture.right - gap, picture.top + gap + side)
}

pub(super) unsafe fn draw(list: HWND, dc: HDC, i: usize) {
    let Some(s) = state(list, i) else { return };
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    let Some(picture) = overlays::picture(list, i, cr) else { return };
    let r = corner(picture);
    let side = r.right - r.left;
    let mem = CreateCompatibleDC(dc);
    let old = SelectObject(mem, mark(dc, s, side) as HGDIOBJ);
    AlphaBlend(dc, r.left, r.top, side, side, mem, 0, 0, side, side, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 });
    SelectObject(mem, old);
    DeleteDC(mem);
}

/// The state on a disc in the colour of the list, `side` px across. Drawn once and kept: a screen of small icons shows hundreds.
unsafe fn mark(dc: HDC, s: Sync, side: i32) -> isize {
    thread_local!(static MARKS: RefCell<HashMap<(Sync, i32, u32, bool), isize>> = RefCell::new(HashMap::new()));
    let key = (s, side, listbg(), winrust_common::style::style().light());
    if let Some(bmp) = MARKS.with_borrow(|m| m.get(&key).copied()) { return bmp; }
    let bmp = crate::desk_icons::pixels_to_hbitmap(&vec![0; (side * side) as usize], side);
    let mut dib: DIBSECTION = std::mem::zeroed();
    if GetObjectW(bmp as _, size_of::<DIBSECTION>() as i32, &mut dib as *mut _ as _) == 0 { return 0; }
    let (mem, all) = (CreateCompatibleDC(dc), rc(0, 0, side, side));
    let old = SelectObject(mem, bmp as _);
    fill_rect_solid(mem, &all, listbg());
    glyph(mem, all, s, ((side as f32 / scale().max(0.5)) * 0.68).round() as i32, DT_CENTER);
    SelectObject(mem, old);
    DeleteDC(mem);
    GdiFlush();
    let middle = (side - 1) as f32 / 2.0;
    for (i, px) in std::slice::from_raw_parts_mut(dib.dsBm.bmBits as *mut [u8; 4], (side * side) as usize).iter_mut().enumerate() {
        let away = (i as i32 % side) as f32 - middle;
        let cover = (side as f32 / 2.0 + 0.5 - away.hypot((i as i32 / side) as f32 - middle)).clamp(0.0, 1.0);
        px[3] = 255;
        *px = px.map(|c| (c as f32 * cover) as u8);
    }
    MARKS.with_borrow_mut(|m| m.insert(key, bmp as isize));
    bmp as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_stays_clear_of_the_type_badge_and_the_check_box() {
        set_dpi(96);
        for px in [48, 96, 256] {
            let picture = rc(10, 20, 10 + px, 20 + px);
            let (c, b) = (corner(picture), type_badges::badge_rect(picture, px));
            assert!(c.right <= picture.right && c.top >= picture.top && c.bottom <= b.top, "{px}");
            assert!(c.left >= picture.left + sc(GRID_CARD_X) + sc(16), "{px}");
        }
    }
}
