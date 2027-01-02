//! One logical-coordinate layout for painting, keyboard traversal and pointer input.
use crate::{state::{App, Hit, Item, changed, item_height, sidebar_tools, visible_items}, *};

pub(crate) type Box4 = [i32; 4];
pub(crate) const MIN: (i32, i32) = (780, 460);
pub(crate) const GROUP_H: i32 = ROW_H + GROUP_EDGE;
const BUTTON: i32 = 2 * FIELD_H + space::PANEL;
const RESET_WIDTH: i32 = BUTTON + 2 * space::PAGE;
pub(crate) const KEY_H: i32 = FIELD_H - space::SMALL;

pub(crate) fn column(width: i32) -> (i32, i32) {
    let w = (width - SIDE - space::PAGE * 2).clamp(0, COL_MAX);
    let left = SIDE + (width - SIDE - w) / 2;
    (left, left + w)
}

pub(crate) fn search_rect() -> Box4 {
    [space::PANEL, nav::SEARCH.0, SIDE - space::PANEL, nav::SEARCH.1]
}

pub(crate) fn clear_rect() -> Box4 {
    let [_, top, right, bot] = search_rect();
    [right - FIELD_H, top, right, bot]
}

pub(crate) fn show_all_rect(height: i32) -> Box4 {
    [space::PANEL, height - nav::FOOTER_H, SIDE - space::PANEL, height]
}

pub(crate) fn nav_rect(idx: usize) -> Box4 {
    // Shortcuts keeps its compact 32 px step, including the gap.
    const COMPACT_GAP: i32 = 3;
    let y = nav::TOP + idx as i32 * nav::ITEM_H + if idx == 0 { 0 } else { nav::GROUP_GAP };
    [space::PANEL, y, SIDE - space::PANEL, y + nav::ITEM_H - COMPACT_GAP]
}

pub(crate) fn reset_rect(width: i32, armed: bool) -> Box4 {
    let right = column(width).1 - if armed { RESET_WIDTH + space::COMPACT } else { 0 };
    [right - RESET_WIDTH, HEAD - space::CONTROL - FIELD_H, right, HEAD - space::CONTROL]
}

pub(crate) fn cancel_rect(width: i32) -> Box4 {
    let [_, y, right, bot] = reset_rect(width, false);
    [right - RESET_WIDTH, y, right, bot]
}

pub(crate) fn empty_rect(width: i32) -> Box4 {
    let (l, r) = column(width);
    let mid = (l+r)/2;
    [mid - BUTTON, HEAD + ROW_H * 2, mid + BUTTON, HEAD + ROW_H * 2 + FIELD_H]
}

pub(crate) fn rec_buttons(right: i32, y: i32) -> [(Hit, Box4); 3] {
    let mut edge = right - FORM_PAD;
    [Hit::RecCancel, Hit::RecDisable, Hit::RecWin].map(|hit| {
        let w = if hit == Hit::RecWin { FIELD_H + space::GROUP } else { BUTTON };
        let top = y + CONTROL_INSET;
        let r = [edge - w, top, edge, top + FIELD_H];
        edge -= w + space::SMALL;
        (hit, r)
    })
}

pub(crate) fn row_reset_rect(right: i32, y: i32) -> Box4 {
    let x = right - space::SMALL;
    [x - FIELD_H, y + CONTROL_INSET, x, y + ROW_H - CONTROL_INSET]
}

pub(crate) fn inside([l, t, r, b]: Box4, x: i32, y: i32) -> bool {
    x >= l && x < r && y >= t && y < b
}

pub(crate) fn hit_test(a: &App, width: i32, height: i32, x: i32, y: i32) -> Option<Hit> {
    let hit = |r| inside(r, x, y);
    if !a.query.is_empty() && hit(clear_rect()) { return Some(Hit::Clear); }
    if hit(search_rect()) { return Some(Hit::Search); }
    if hit(show_all_rect(height)) { return Some(Hit::ShowAll); }
    if x < SIDE {
        return (0..=sidebar_tools(&a.installed, a.show_all).len()).find(|&i| hit(nav_rect(i))).map(Hit::Nav);
    }
    let items = visible_items(a);
    if y < HEAD {
        if a.armed_reset && hit(cancel_rect(width)) { return Some(Hit::CancelReset); }
        return (hit(reset_rect(width, a.armed_reset)) && !changed(a, &items).is_empty()).then_some(Hit::ResetScope);
    }
    if items.is_empty() && !a.query.is_empty() && hit(empty_rect(width)) { return Some(Hit::Clear); }
    let (left, right) = column(width);
    if x < left || x >= right || y >= height { return None; }
    let mut top = ROWS_TOP - a.scroll;
    for it in items {
        let end = top + item_height(&it);
        if y >= top && y < end {
            let Item::Action(act) = it else { return None };
            if a.recording == Some(act) {
                return rec_buttons(right, top).into_iter().find(|(_, r)| hit(*r)).map(|(h, _)| h);
            }
            if a.table[act as usize] != act.default() && a.reset_hits.iter().any(|&(action,r)| action == act && r[1] == top + CONTROL_INSET && hit(r)) {
                return Some(Hit::RowReset(act));
            }
            return Some(Hit::Row(act));
        }
        top = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc::Action;

    #[test]
    fn compact_sidebar_preserves_item_and_gap_heights() {
        let [_, top, _, bottom] = nav_rect(1);
        assert_eq!(bottom - top, 29);
        assert_eq!(nav_rect(2)[1] - bottom, 3);
    }

    #[test]
    fn only_painted_rows_and_controls_receive_clicks() {
        let mut a = App { installed: [true; TOOLS.len()], nav: Some(Tool::WizTree), ..App::default() };
        for w in [MIN.0, 1010, 1600, 2500] {
            let h = MIN.1;
            let (l,r) = column(w);
            let y = ROWS_TOP + GROUP_H;
            assert_eq!(l-SIDE, w-r);
            assert!(r-l <= COL_MAX);
            assert!(hit_test(&a,w,h,l,y-1).is_none());
            assert!(hit_test(&a,w,h,r,y).is_none());
            assert!(matches!(hit_test(&a,w,h,l,y), Some(Hit::Row(Action::DiskUp))));
            assert_eq!(state::scroll_bounds(&visible_items(&a),h).1,0);
            assert!(matches!(hit_test(&a,w,h,40,nav::SEARCH.0+1),Some(Hit::Search)));
            a.recording = Some(Action::DiskUp);
            for (hit,[x,top,right,b]) in rec_buttons(r,y) {
                assert!(x > l + FORM_PAD);
                assert!(hit_test(&a,w,h,(x+right)/2,(top+b)/2) == Some(hit));
            }
            a.recording = None;
        }
    }

    #[test]
    fn confirmation_moves_the_destructive_target_and_disarms_when_filtered_out() {
        let mut a = App { installed: [true; TOOLS.len()], nav: Some(Tool::WizTree), ..App::default() };
        let (w,h) = MIN;
        let [l,t,r,b] = reset_rect(w,false);
        let at = |a: &App| hit_test(a,w,h,(l+r)/2,(t+b)/2);
        assert!(at(&a).is_none());
        a.table[Action::DiskUp as usize] = sc::NONE;
        assert!(at(&a) == Some(Hit::ResetScope));
        a.armed_reset = true;
        assert!(at(&a) == Some(Hit::CancelReset));
        assert!(reset_rect(w,true)[2] <= reset_rect(w,false)[0]);
        a.armed_reset = false;
        a.query = "zzzzzz".into();
        assert!(at(&a).is_none());
    }
}
