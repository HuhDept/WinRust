//! Windows XP Luna blue tasks pane: a pure owner-draw painter of the left side bar with its blue
//! gradient background, rounded task cards and section headers. Hit-testing is logical (a plain
//! `[(rect, id)]` table) and creates no child HWNDs. Selection metadata is kept in memory only, so
//! nothing reads the disk from `LVN_ITEMCHANGED`.

#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use super::{era_fill_round, era_text};

/// Width of the tasks pane at 96 DPI, in logical pixels.
pub const XP_NAV_BAR_W: i32 = 180;

// Luna blue gradient, cards, and headers.
pub(crate) const LUNA_TOP: u32 = 0xE68CAA; // 0x6487DC in BGR: #6487DC → #8CAAE6 vertical gradient
pub(crate) const LUNA_BOTTOM: u32 = 0xE6AA8C;
const CARD: u32 = 0xF5DFD6; // #D6DFF5 in BGR
const CARD_EDGE: u32 = 0xC5B25A; // soft border of the card
const HEADER_A: u32 = 0xB24801; // #0148B2 in BGR
const HEADER_B: u32 = 0xC55B28; // #285BC5 in BGR
const CARD_TEXT: u32 = 0x140065; // #650014 navy ink on the card
const CARD_TITLE: u32 = 0x801E46; // #461E80

/// One logical task row inside a card, or the card's own header.
#[derive(Clone, Debug, PartialEq)]
pub struct XpTaskCard {
    /// Section title painted above the card ("File and Folder Tasks").
    pub header: String,
    /// Rows: `(label, hit id)` — `id` is what a click reports through the hit table.
    pub rows: Vec<(String, i32)>,
}

/// Per-row metadata the tasks pane highlights, cached in memory only: never touches the disk, so
/// `LVN_ITEMCHANGED` stays free of I/O.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CachedRowDetails {
    pub name: String,
    pub kind: String,
    pub size_text: String,
    pub is_dir: bool,
    pub selected: bool,
    pub count: usize,
}

// A thread-local cache the details pane fills at paint or reload time only.
thread_local! {
    static ROW_CACHE: RefCell<Vec<CachedRowDetails>> = const { RefCell::new(Vec::new()) };
}

/// Replaces the cached row metadata (called when the listing reloads, never from `LVN_ITEMCHANGED`).
pub(crate) fn cache_rows(rows: Vec<CachedRowDetails>) { ROW_CACHE.with_borrow_mut(|c| *c = rows); }

/// Read-only view of the cache, for painters and hit-tests.
pub(crate) fn cached_rows<R>(f: impl FnOnce(&[CachedRowDetails]) -> R) -> Option<R> {
    ROW_CACHE.with_borrow(|c| (!c.is_empty()).then(|| f(c)))
}

/// Computes 9-slice patches for an XP task-card header when an external texture pack defines
/// `SliceSlot::WindowCaptionActive`; returns `None` to keep the clean-room procedural sRGB gradient.
#[allow(dead_code)]
pub(crate) fn xp_header_nine_slice_patches(
    header_rc: RECT,
    pack: Option<&winrust_common::materials::texture_pack::TexturePackManifest>,
) -> Option<[winrust_common::materials::nine_slice::PatchRect; 9]> {
    let spec = pack?.slices.iter().find(|s| s.slot == winrust_common::materials::nine_slice::SliceSlot::WindowCaptionActive)?;
    Some(winrust_common::materials::nine_slice::compute_nine_slice_patches(
        spec.src_rect[2] as i32,
        spec.src_rect[3] as i32,
        header_rc.left,
        header_rc.top,
        (header_rc.right - header_rc.left).max(0),
        (header_rc.bottom - header_rc.top).max(0),
        spec.margins,
    ))
}

/// Pure painter of the Luna side bar. `tasks` are the cards; `hot`/`pressed` are hit ids.
pub(crate) unsafe fn paint_tasks_pane(dc: HDC, area: RECT, tasks: &[XpTaskCard], hot: i32, pressed: i32, scale: f32) {
    let sc = |v: i32| (v as f32 * scale).round() as i32;
    let w = area.right - area.left;
    // vertical Luna gradient: two flat steps are enough at real DPIs and cost nothing
    let mid = area.top + (area.bottom - area.top) / 2;
    fill(dc, rc(area.left, area.top, area.right, mid), LUNA_TOP, 0);
    fill(dc, rc(area.left, mid, area.right, area.bottom), LUNA_BOTTOM, 0);
    let pad = sc(10);
    let mut y = area.top + pad;
    let inner_w = w - 2 * pad;
    for card in tasks {
        // section header: white on the darker blue, slight arc simulated by a 2-px taller band
        let head_h = sc(24);
        fill(dc, rc(area.left + pad, y, area.left + pad + inner_w, y + head_h), HEADER_A, 0);
        fill(dc, rc(area.left + pad, y + head_h / 2, area.left + pad + inner_w, y + head_h), HEADER_B, 0);
        let f = kept_font(11, 600, ui_face()) as HFONT;
        let of = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT as i32);
        text(dc, &card.header, rc(area.left + pad + sc(8), y, area.left + pad + inner_w - sc(8), y + head_h), 0xFFFFFF, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        SelectObject(dc, of);
        y += head_h + sc(2);
        // the card itself: rounded, lighter blue, its rows centered
        let row_h = sc(22);
        let card_h = sc(8) + row_h * card.rows.len() as i32 + sc(8);
        let card_r = rc(area.left + pad, y, area.left + pad + inner_w, y + card_h);
        era_fill_round(dc, card_r, CARD, sc(9));
        fill(dc, rc(card_r.left, card_r.top, card_r.right, card_r.top + 1), CARD_EDGE, 0);
        fill(dc, rc(card_r.left, card_r.bottom - 1, card_r.right, card_r.bottom), CARD_EDGE, 0);
        let mut ry = card_r.top + sc(8);
        for (label, id) in &card.rows {
            let row_r = rc(card_r.left + sc(4), ry, card_r.right - sc(4), ry + row_h);
            if *id == hot || *id == pressed {
                fill(dc, row_r, if *id == pressed { mix(CARD, HEADER_A, 0.25) } else { mix(CARD, HEADER_B, 0.14) }, sc(4));
            }
            let f = kept_font(11, 400, ui_face()) as HFONT;
            let of = SelectObject(dc, f);
            era_text(dc, label, rc(row_r.left + sc(10), row_r.top, row_r.right - sc(6), row_r.bottom), if *id == hot { CARD_TITLE } else { CARD_TEXT }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            SelectObject(dc, of);
            ry += row_h;
        }
        y = card_r.bottom + pad;
        if y > area.bottom - pad { break; }
    }
}

/// Hit-testing is a plain table of rects to ids: no child windows, no capture, no timers.
pub(crate) fn xp_tasks_hits(area: RECT, tasks: &[XpTaskCard], scale: f32) -> Vec<(RECT, i32)> {
    let sc = |v: i32| (v as f32 * scale).round() as i32;
    let pad = sc(10);
    let mut y = area.top + pad;
    let mut hits = Vec::new();
    for card in tasks {
        y += sc(24) + sc(2);
        let row_h = sc(22);
        let card_h = sc(8) + row_h * card.rows.len() as i32 + sc(8);
        let mut ry = y + sc(8);
        for (_label, id) in &card.rows {
            if ry + row_h > area.bottom { break; }
            hits.push((rc(area.left + pad + sc(4), ry, area.left + pad + sc(4) + inner_w(area, pad, 0), ry + row_h), *id));
            ry += row_h;
        }
        y += card_h + pad;
        if y > area.bottom - pad { break; }
    }
    hits
}

fn inner_w(area: RECT, pad: i32, _sc: i32) -> i32 { area.right - area.left - 2 * pad }

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> XpTaskCard {
        XpTaskCard { header: "File and Folder Tasks".into(), rows: vec![("Make a new folder".into(), 1), ("Share this folder".into(), 2)] }
    }

    #[test]
    fn hit_table_covers_every_row_once() {
        let area = rc(0, 0, 200, 400);
        let hits = xp_tasks_hits(area, &[card()], 1.0);
        assert_eq!(hits.len(), 2);
        assert!(xp_header_nine_slice_patches(rc(10, 10, 170, 34), None).is_none());
        let pack = winrust_common::materials::texture_pack::TexturePackManifest {
            schema_version: 1,
            id: "xp-test".into(),
            name: "XP Test".into(),
            slices: vec![winrust_common::materials::nine_slice::NineSliceSpec {
                slot: winrust_common::materials::nine_slice::SliceSlot::WindowCaptionActive,
                image: "cap.png".into(),
                src_rect: [0, 0, 32, 24],
                margins: winrust_common::materials::nine_slice::NineSliceMargins { left: 6, top: 4, right: 6, bottom: 4 },
                stretch: winrust_common::materials::nine_slice::SliceStretch::Stretch,
                linear_space: false,
            }],
        };
        let patches = xp_header_nine_slice_patches(rc(10, 10, 170, 34), Some(&pack)).unwrap();
        assert_eq!(patches[0].dst, [10, 10, 6, 4]);
        assert_eq!(patches[8].dst, [164, 30, 6, 4]);
        assert!(hits.iter().all(|(r, id)| r.right > r.left && *id >= 1));
        // no two rows overlap
        let sorted = hits.clone();
        for w in sorted.windows(2) {
            assert!(
                w[0].0.bottom <= w[1].0.top,
                "rows overlap: bottom {} > top {}",
                w[0].0.bottom, w[1].0.top
            );
        }
    }

    #[test]
    fn pane_never_grows_past_its_area() {
        let area = rc(0, 0, 200, 60); // too short for even one card
        let hits = xp_tasks_hits(area, &[card()], 1.0);
        assert!(hits.iter().all(|(r, _)| r.bottom <= area.bottom), "a row escaped the pane");
    }

    #[test]
    fn row_cache_is_memory_only_and_replacable() {
        cache_rows(vec![CachedRowDetails { name: "a.txt".into(), kind: "Text".into(), size_text: "1 KB".into(), is_dir: false, selected: true, count: 1 }]);
        let seen = cached_rows(|rows| rows[0].name.clone());
        assert_eq!(seen.as_deref(), Some("a.txt"));
        cache_rows(vec![]);
        assert!(cached_rows(|_| ()).is_none());
    }

    #[test]
    fn luna_palette_matches_the_contract() {
        // gradient goes from #6487DC to #8CAAE6 (BGR values in LUNA_TOP / LUNA_BOTTOM)
        assert_eq!(LUNA_TOP, 0xE68CAA);
        assert_eq!(LUNA_BOTTOM, 0xE6AA8C);
        assert_eq!(CARD, 0xF5DFD6);
        assert_eq!(HEADER_A, 0xB24801);
    }
}
