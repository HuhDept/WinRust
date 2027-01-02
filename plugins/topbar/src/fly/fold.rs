//! Keep the saved order, including tiles that disappear with their hardware.
use super::*;

const FIRST: usize = 6;
const DOTS: i32 = 28;
thread_local! { static PAGE: Cell<usize> = const { Cell::new(0) }; }

#[cfg(test)]
pub(super) fn expand_for_test() { PAGE.set(1); }
pub(super) fn reset() { PAGE.set(0); }
pub(super) fn expanded() -> bool { PAGE.get() != 0 }
pub(super) fn more() -> bool { !crate::mac() && all_tiles().len() > FIRST }
pub(super) fn dots() -> RECT { let y=slider_top(); r(144,y-DOTS-6,216,y-6) }

fn paged(n: usize) -> bool {
    let room = BAR_ROOM.get();
    let tail = 44 * sliders() + OUTPUT_H + 12 + MEDIA_H - 8 + 60;
    room > 0 && sc(20 + TILE_DY * tile_rows_for(n) + DOTS + tail) > room
}

fn slice(mut ids: Vec<u8>, page: usize, small: bool) -> Vec<u8> {
    if ids.len() <= FIRST { return ids; }
    if small {
        let start = page.min((ids.len()-1)/FIRST) * FIRST;
        ids.drain(..start);
    }
    if small || page == 0 { ids.truncate(FIRST); }
    ids
}

pub(super) fn visible(ids: Vec<u8>) -> Vec<u8> {
    if crate::mac() { return ids; }
    let small = paged(ids.len());
    slice(ids, PAGE.get(), small)
}

pub(super) fn slider_top() -> i32 {
    let n=all_tiles().len();
    let count=if expanded() && !paged(n) { n } else { n.min(FIRST) };
    20 + TILE_DY * tile_rows_for(count) + if n>FIRST { DOTS } else { 0 }
}

pub(super) unsafe fn toggle() {
    let hw=FH.get();
    if hw.is_null() || !is_open(Kind::Quick) || !more() { return; }
    let n=all_tiles().len();
    let pages=if paged(n) { n.div_ceil(FIRST) } else { 2 };
    PAGE.set((PAGE.get()+1)%pages);
    OVER.set(None);
    resize_state_panel(hw,Kind::Quick);
    InvalidateRect(hw,null(),0);
}

#[test]
fn every_available_tile_is_reachable_in_saved_order() {
    for n in 1..=TILES {
        let ids:Vec<_>=(0..n).rev().collect();
        assert_eq!(slice(ids.clone(),0,false),ids[..ids.len().min(FIRST)]);
        assert_eq!(slice(ids.clone(),1,false),ids);
        let all:Vec<_>=(0..ids.len().div_ceil(FIRST)).flat_map(|i|slice(ids.clone(),i,true)).collect();
        assert_eq!(all,ids);
    }
}
