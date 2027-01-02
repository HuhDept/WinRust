//! topbar: fills the Alt+Tab grid. The live previews come first, all at once, since DWM needs nothing from the apps.
//! Icons follow one card per message: a slow one (a busy window) then holds up neither the previews nor the next Tab
//! or the release of Alt. Previews DWM could not give yet are asked for again a few times (#4676).

use super::*;

pub(super) const SW_LOAD: u32 = WM_APP + 54; // fill card wp of the layout lp
pub(super) const SW_RETRY_TIMER: usize = 11; // after SW_HOVER_TIMER (10)
const RETRIES: u8 = 4;
const RETRY_MS: u32 = 150;

thread_local! {
    static SW_ERA: Cell<(isize, u64)> = const { Cell::new((0, 0)) }; // number of the layout being filled, and since when
    static TRIES: Cell<u8> = const { Cell::new(0) };
}

/// The cards were laid out anew: their previews now, their icons from the first.
pub(super) unsafe fn start(sw: HWND) {
    let era = SW_ERA.get().0 + 1;
    SW_ERA.set((era, now_ms()));
    let wins = SW.with_borrow(|(v, _)| v.clone());
    thumbs::seed_cards(sw, &wins);
    SW_CARDS.with_borrow_mut(|(r, ids)| {
        for (k, (&w, c)) in wins.iter().zip(r.iter()).enumerate() {
            ids[k] = thumbs::register_card(sw, w, c);
        }
    });
    TRIES.set(0);
    if !wins.is_empty() { SetTimer(sw, SW_RETRY_TIMER, RETRY_MS, None); }
    PostMessageW(sw, SW_LOAD, 0, era);
}

/// The grid closed: what is still on its way belongs to no card.
pub(super) unsafe fn stop(sw: HWND) {
    SW_ERA.set((SW_ERA.get().0 + 1, 0));
    KillTimer(sw, SW_RETRY_TIMER);
}

pub(super) unsafe fn card(sw: HWND, k: usize, era: isize) {
    let current = || SW_ERA.get().0 == era;
    let Some(w) = SW.with_borrow(|(v, _)| v.get(k).copied()).filter(|_| current()) else { return };
    if !thumbs::fill_card(sw, k, w, current) { return; }
    invalidate_sw_cards(sw, &[Some(k)]);
    if now_ms().saturating_sub(SW_ERA.get().1) > 50 { UpdateWindow(sw); } // slow: show what there is, a paint would wait for the last card
    PostMessageW(sw, SW_LOAD, k + 1, era);
}

/// Asks again for the previews that are missing and refits those whose window changed size.
pub(super) unsafe fn retry(sw: HWND) {
    let n = TRIES.get() + 1;
    TRIES.set(n);
    if n >= RETRIES || IsWindowVisible(sw) == 0 { KillTimer(sw, SW_RETRY_TIMER); }
    let wins = SW.with_borrow(|(v, _)| v.clone());
    let changed: Vec<Option<usize>> = SW_CARDS.with_borrow_mut(|(r, ids)| {
        wins.iter().zip(r.iter()).zip(ids.iter_mut()).enumerate().filter_map(|(k, ((&w, c), id))| {
            let moved = match id {
                Some(t) => thumbs::refit_card(t, c),
                None => { *id = thumbs::register_card(sw, w, c); id.is_some() }
            };
            moved.then_some(Some(k))
        }).collect()
    });
    if !changed.is_empty() { invalidate_sw_cards(sw, &changed); }
}
