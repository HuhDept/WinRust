//! Quick Settings visibility is independent of drag order and of the state of each device.
use super::*;

mod rock;

thread_local! {
    static EDIT: Cell<bool> = const { Cell::new(false) };
    static HIDDEN: Cell<Option<u32>> = const { Cell::new(None) };
}

fn path() -> std::path::PathBuf {
    order_file().with_file_name("quick-hidden-tiles.txt")
}

fn parse(text: &str) -> u32 {
    text.split_whitespace().filter_map(|s| s.parse::<u8>().ok())
        .filter(|&id| id < TILES).fold(0, |bits, id| bits | (1 << id))
}

fn encode(bits: u32) -> String {
    (0..TILES).filter(|&id| bits & (1 << id) != 0).map(|id| id.to_string()).collect::<Vec<_>>().join(" ")
}

fn hidden() -> u32 {
    HIDDEN.get().unwrap_or_else(|| {
        let bits = parse(&std::fs::read_to_string(path()).unwrap_or_default());
        HIDDEN.set(Some(bits));
        bits
    })
}

fn filter(mut ids: Vec<u8>, bits: u32) -> Vec<u8> {
    ids.retain(|&id| bits & (1 << id) == 0);
    ids
}

pub(super) fn shown(o: [u8; TILES as usize], caps: TileCaps) -> Vec<u8> {
    filter(visible_order(o, caps), hidden())
}

pub(super) fn editing() -> bool { EDIT.get() }

pub(super) fn set_edit(on: bool) {
    EDIT.set(on);
    OVER.set(None);
}

pub(super) fn edit_rect(w: i32, h: i32) -> RECT {
    let bottom = h - if crate::mac() { QM } else { 12 };
    r(w / 2 - 24, bottom - 36, w / 2 + 68, bottom)
}

pub(super) fn add_rect(w: i32, h: i32) -> RECT {
    let bottom = h - if crate::mac() { QM } else { 12 };
    r(w / 2 - 68, bottom - 36, w / 2 - 32, bottom)
}

fn around(x: i32, y: i32, a: i32, b: i32) -> RECT {
    RECT { left: x - sc(a), right: x + sc(a), top: y - sc(b), bottom: y + sc(b) }
}

fn minus_center(rc: RECT) -> (i32, i32) {
    let offset = sc(if crate::mac() { 12 } else { 9 });
    (rc.right - offset, rc.top + offset)
}

pub(super) fn minus_rect(rc: RECT) -> RECT {
    let (x, y) = minus_center(rc);
    around(x, y, 14, 14)
}

pub(super) unsafe fn draw_edit(dc: HDC, w: i32, h: i32, font: HFONT) {
    let tint = |a| mix(pal().bg, pal().accent, if OVER.get() == Some(a) { 0.34 } else { 0.16 });
    let add = add_rect(w, h);
    fill(dc, add, tint(Act::AddTiles), sc(36));
    let (x, y) = ((add.left + add.right) / 2, (add.top + add.bottom) / 2);
    fill(dc, around(x, y, 7, 1), pal().text, sc(2));
    fill(dc, around(x, y, 1, 7), pal().text, sc(2));
    let rc = edit_rect(w, h);
    let (label, bg, ink) = if editing() {
        ("Done", pal().accent, on_accent())
    } else {
        ("Edit tiles", tint(Act::EditTiles), pal().text)
    };
    fill(dc, rc, bg, sc(36));
    SelectObject(dc, font);
    text(dc, label, rc, ink, DT_CENTER);
}

pub(super) unsafe fn overlay(dc: HDC, bits: *mut u32, cr: RECT) {
    if TILE_GRAB.get().is_some_and(dragging) { return; }
    let ids = visible_tiles();
    if ids.is_empty() { return; }
    let mut cells = Vec::with_capacity(ids.len());
    let positions = TILE_POS.get();
    for (p, id) in ids.into_iter().enumerate() {
        let (l, t) = slot(p);
        let (x, y) = positions[id as usize];
        // During the glide after a drop, two cells can temporarily overlap.
        if (x.round() as i32, y.round() as i32) != (l, t) { return; }
        let (w, h) = slot_size(p);
        cells.push((id, r(l, t, l + w, t + h)));
    }
    // Paint the badge into the tile before the rotation. Its larger hit box stays still.
    for &(id, rc) in &cells {
        let hot = OVER.get() == Some(Act::RemoveTile(id));
        let (x, y) = minus_center(rc);
        let radius = sc(10) as f32;
        let gray = if style().light() { rgb(60, 60, 64) } else { rgb(148, 148, 152) };
        crate::mac::fill_round(dc, x as f32 - radius, y as f32 - radius, radius * 2.0,
            radius * 2.0, radius, gray, if hot { 0.86 } else { 0.64 });
        fill(dc, around(x, y, 5, 1), rgb(250, 250, 252), sc(2));
    }
    if winrust_common::motion::enabled() && !bits.is_null() {
        BUSY.set(true);
        let phase = (now_ms() % 260) as f32 * std::f32::consts::TAU / 260.0;
        let pad = if crate::mac() { 0 } else { sc(3) };
        let mut scratch = Vec::new();
        GdiFlush();
        // Quick uses a top-down, 32-bit client-sized DIB. No DC drawing until this borrow ends.
        let stride = cr.right as usize;
        let frame = std::slice::from_raw_parts_mut(bits, stride * cr.bottom as usize);
        for &(id, rc) in &cells {
            let bounds = [rc.left - pad, rc.top - pad, rc.right + pad, rc.bottom + pad];
            let amplitude = if rc.right - rc.left > 2 * (rc.bottom - rc.top) { 0.016 } else { 0.025 };
            rock::tilt(frame, stride, bounds, amplitude * (phase + id as f32 * 2.4).sin(), &mut scratch);
        }
    }
}

const HIDE: usize = 100;
const RESTORE: usize = 101;

unsafe fn choose(hw: HWND, pt: POINT, target: Option<u8>, bits: u32) -> usize {
    let menu = CreatePopupMenu();
    if menu.is_null() { return 0; }
    let (_, _, faces) = draw::tile_faces();
    let name = |id: u8| faces[id as usize].1.replace('&', "&&");
    let missing: Vec<_> = visible_order(order(), tile_caps()).into_iter()
        .filter(|&id| bits & (1 << id) != 0).collect();
    if let Some(id) = target {
        AppendMenuW(menu, MF_STRING, HIDE, wide(&format!("Hide {}", name(id))).as_ptr());
        if !missing.is_empty() { AppendMenuW(menu, MF_SEPARATOR, 0, null()); }
    } else if missing.is_empty() {
        AppendMenuW(menu, MF_GRAYED, 0, wide("All available tiles are visible").as_ptr());
    }
    for &id in &missing {
        AppendMenuW(menu, MF_STRING, id as usize + 1, wide(&format!("Add {}", name(id))).as_ptr());
    }
    if missing.len() > 1 {
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, RESTORE, wide("Restore all tiles").as_ptr());
    }
    i18n::style::menus();
    let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | if target.is_none() { TPM_BOTTOMALIGN } else { 0 };
    let cmd = TrackPopupMenu(menu, flags, pt.x, pt.y, 0, hw, null()) as usize;
    DestroyMenu(menu);
    cmd
}

pub(super) unsafe fn hide(hw: HWND, id: u8) {
    if id < TILES { save(hw, hidden() | (1 << id)); }
}

pub(super) unsafe fn show(hw: HWND, mut pt: POINT, target: Option<u8>) {
    if hw.is_null() || TILE_GRAB.get().is_some() || DRAG.get() != 0 { return; }
    ClientToScreen(hw, &mut pt);
    let cmd = choose(hw, pt, target, hidden());
    if FH.get() != hw || FLY.get() != Some(Kind::Quick) { return; }
    match cmd {
        HIDE => if let Some(id) = target { hide(hw, id); },
        RESTORE => save(hw, 0),
        n if (1..=TILES as usize).contains(&n) => save(hw, hidden() & !(1 << (n - 1))),
        _ => {}
    }
}

unsafe fn save(hw: HWND, next: u32) {
    if winrust_common::user_fs::write_atomic(path(), encode(next)).is_err() {
        MessageBoxW(hw, wide("Could not save tile visibility. Your previous choices are unchanged.").as_ptr(),
            wide("Quick settings").as_ptr(), MB_OK | MB_ICONERROR);
        return;
    }
    HIDDEN.set(Some(next));
    OVER.set(None);
    TILE_T.set(0);
    resize_state_panel(hw, Kind::Quick);
    InvalidateRect(hw, null(), 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibility_round_trip_keeps_drag_order() {
        let orig: Vec<u8> = (0..TILES).rev().collect();
        for bits in 0..(1u32 << TILES) {
            assert_eq!(parse(&encode(bits)), bits);
            let ids = filter(orig.clone(), bits);
            assert_eq!(ids.len(), TILES as usize - bits.count_ones() as usize);
            assert!(ids.windows(2).all(|a| a[0] > a[1]));
        }
        assert_eq!(parse("0 0 999 -1 nonsense 3"), 9);
        assert_eq!(filter(vec![2, 1, 4], 0), vec![2, 1, 4]);
    }
}
