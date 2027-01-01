//! Preview window-to-button pairing, split-mode sibling runs, and initial selection helpers.

use super::*;
use super::preview_state::{PV, PV_AWAY, PV_BAR, PV_BTN, PV_HOLD, PVWND, PreviewCard, PreviewHold};

pub(super) fn single_button_pairs(btn: i32) -> Vec<(HWND, i32)> {
    if btn <= 0 {
        return Vec::new();
    }
    BTNS.with_borrow(|b| {
        b.get(btn as usize)
            .map(|item| item.wins.iter().copied().map(|w| (w, btn)).collect())
            .unwrap_or_default()
    })
}

pub(super) fn pair_with_button(wins: Vec<HWND>, btn: i32) -> Vec<(HWND, i32)> {
    wins.into_iter().map(|w| (w, btn)).collect()
}

/// Filters live windows while keeping each window paired with its taskbar button and sorted in seen order.
pub(super) fn prepare_preview_pairs(mut pairs: Vec<(HWND, i32)>, is_alive: impl Fn(HWND) -> bool) -> Vec<(HWND, i32)> {
    pairs.retain(|&(w, _)| is_alive(w));
    crate::buttons::in_seen_order_pairs(&mut pairs);
    pairs
}

/// Whether `hot` is still a button the open preview stands for: its own button or any button in its
/// split-mode sibling run.
pub(super) fn holds_hot(btns: &[i32], pv_btn: i32, hot: i32) -> bool {
    hot != NONE && (hot == pv_btn || btns.contains(&hot))
}

/// Initial highlighted card on open: only pre-highlight in multi-button split runs where multiple buttons
/// share the popup; classic single-button previews start with no card highlighted until hovered.
pub(super) fn initial_preview_sel(btns: &[i32], hovered_btn: i32) -> Option<usize> {
    if btns.iter().any(|&b| b != hovered_btn) {
        btns.iter().position(|&b| b == hovered_btn)
    } else {
        None
    }
}

/// When the preview popup is already open for `btn` (same button or a sibling in its split-mode run)
/// and every window inside it is still alive, returns `Some(new_sel)` so the popup updates in place
/// without tearing down DWM thumbnails.
pub(super) fn reusable_selection(
    same_bar: bool,
    visible: bool,
    pv_btn: i32,
    btns: &[i32],
    all_alive: bool,
    btn: i32,
) -> Option<Option<usize>> {
    if !same_bar || !visible || btn <= 0 || btns.is_empty() || !all_alive || !holds_hot(btns, pv_btn, btn) {
        return None;
    }
    Some(initial_preview_sel(btns, btn))
}

/// Resolves the live `(window, button)` pairs shown for `btn` on `bar` (`null_mut()` = primary bar).
pub(super) unsafe fn preview_pairs(bar: HWND, btn: i32) -> Vec<(HWND, i32)> {
    if uncombine() {
        sibling_group(btn, (!bar.is_null()).then_some(bar))
    } else if bar.is_null() {
        single_button_pairs(btn)
    } else {
        pair_with_button(crate::second::wins_here(bar, btn), btn)
    }
}

/// True when the open popup's window cards match the live `(window, button)` mapping in card order.
/// `show_preview_inner` emits individual `PreviewCard::Window` cards alongside any `PreviewCard::Group`
/// cards and stably sorts cards by button index, so sorting `live_pairs` by button matches `p.cards`.
pub(super) fn window_pairs_match(cards: &[PreviewCard], btns: &[i32], live_pairs: &[(HWND, i32)]) -> bool {
    let mut live = live_pairs.to_vec();
    live.sort_by_key(|&(_, b)| b);
    let cur = cards.iter().zip(btns).filter_map(|(c, &b)| c.window_hwnd().map(|w| (w, b)));
    live.into_iter().eq(cur)
}

/// True when a background SMTC poll is due: either never completed yet or `ttl_ms` have elapsed.
pub(super) fn smtc_poll_due(last_done_ms: u64, now_ms: u64, ttl_ms: u64) -> bool {
    last_done_ms == 0 || now_ms.saturating_sub(last_done_ms) >= ttl_ms
}

/// Reuses the currently open preview popup when `btn` already belongs to it (same button or split-mode
/// sibling on the same bar) and the live window-to-button mapping is unchanged, updating only the active
/// card highlight with zero DWM churn.
pub(crate) unsafe fn select_open_button(bar: HWND, btn: i32) -> bool {
    select_open_button_with_pairs(bar, btn, None)
}

pub(super) unsafe fn select_open_button_with_pairs(bar: HWND, btn: i32, pre_pairs: Option<&[(HWND, i32)]>) -> bool {
    let pv = PVWND.get();
    if btn <= 0 || pv.is_null() || IsWindowVisible(pv) == 0 || PV_BAR.get() != bar {
        return false;
    }
    if !PV.with_borrow(|p| !p.cards.is_empty() && holds_hot(&p.btns, PV_BTN.get(), btn)) {
        return false;
    }
    let owned;
    let live_pairs: &[(HWND, i32)] = match pre_pairs {
        Some(p) => p,
        None => {
            owned = prepare_preview_pairs(preview_pairs(bar, btn), |w| IsWindow(w) != 0);
            &owned
        }
    };
    let updated = PV.with_borrow_mut(|p| {
        let groups_alive = p.cards.iter().all(|c| match c {
            PreviewCard::Window(_) => true,
            PreviewCard::Group { members, .. } => {
                !members.is_empty() && members.iter().all(|&(w, _)| IsWindow(w) != 0 && IsWindowVisible(w) != 0)
            }
        });
        let live = !live_pairs.is_empty() && groups_alive && window_pairs_match(&p.cards, &p.btns, live_pairs);
        let new_sel = reusable_selection(true, true, PV_BTN.get(), &p.btns, live, btn)?;
        let old_sel = p.sel;
        let old_mh = p.media_hot.take();
        let had_x = super::preview_wnd::take_pv_on_x();
        p.sel = new_sel;
        if old_sel != new_sel || old_mh.is_some() || had_x {
            invalidate_cards(pv, &p.rects, &[old_sel, new_sel, old_mh.map(|m| m.0)]);
        }
        Some(())
    });
    if updated.is_none() {
        return false;
    }
    super::preview_wnd::clear_pv_hot();
    PV_BTN.set(btn);
    PV_AWAY.set(0);
    if matches!(PV_HOLD.get(), PreviewHold::Pinned(_)) {
        PV_HOLD.set(PreviewHold::Hover);
        SetTimer(pv, 1, 150, None);
    }
    if bar.is_null() { crate::fullscreen::keep_bar_awake(); } else { crate::second::keep_bar_awake(bar); }
    super::preview_wnd::maybe_refresh_smtc(pv);
    true
}

/// The windows of app button `btn`'s run of adjacent same-program buttons, each paired with its button. The run
/// ends at any other program's button, an idle pin included, so neighbours only. `bar_mon` keeps only
/// the windows of that bar's monitor.
pub(super) unsafe fn sibling_group(btn: i32, bar_mon: Option<HWND>) -> Vec<(HWND, i32)> {
    if btn <= 0 {
        return Vec::new();
    }
    let target_mon = bar_mon.map(|bar| MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST));
    let on_mon = |w: HWND| target_mon.is_none_or(|mon| MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) == mon);
    let btn_wins: Vec<Vec<HWND>> = BTNS.with_borrow(|b| b.iter().map(|item| item.wins.clone()).collect());
    let id = |i: usize| -> Option<String> {
        let w = btn_wins.get(i)?.first().copied()?;
        group_key(&exe_of(w), &win_meta(w).0)
    };
    let idx = btn as usize;
    let Some(my) = id(idx) else {
        return btn_wins.get(idx)
            .map(|wins| wins.iter().copied().filter(|&w| on_mon(w)).map(|w| (w, btn)).collect())
            .unwrap_or_default();
    };
    let (mut lo, mut hi) = (idx, idx);
    while lo > 1 && id(lo - 1).as_deref() == Some(my.as_str()) { lo -= 1; }
    while hi + 1 < btn_wins.len() && id(hi + 1).as_deref() == Some(my.as_str()) { hi += 1; }
    let mut pairs = Vec::new();
    for i in lo..=hi {
        for &w in &btn_wins[i] {
            if on_mon(w) { pairs.push((w, i as i32)); }
        }
    }
    pairs
}