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
        let mut wins = BTNS.with_borrow(|b| b.get(btn as usize).map(|item| item.wins.clone())).unwrap_or_default();
        if crate::opt(crate::Opt::OwnMonitor) != 0 {
            let mon = MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST);
            wins.retain(|&w| MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) == mon);
        }
        pair_with_button(wins, btn)
    }
}

const SMTC_TTL_MS: u64 = 1500;
static SMTC_BUSY: AtomicBool = AtomicBool::new(false);
static LAST_SMTC_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(super) unsafe fn maybe_refresh_smtc(pv: HWND) {
    if smtc_poll_due(LAST_SMTC_MS.load(Relaxed), now_ms(), SMTC_TTL_MS) {
        let pv_raw = pv as usize;
        crate::shared::spawn_one(&SMTC_BUSY, move || {
            crate::quick::read_media();
            LAST_SMTC_MS.store(unsafe { now_ms() }, Relaxed);
            unsafe { PostMessageW(pv_raw as HWND, PV_MEDIA_REFRESH, 0, 0); }
        });
    }
}

/// Shows the windows (and any snap groups containing them) of app button `btn` as live previews above it.
/// In the split modes the previews cover the run of adjacent same-program buttons, each card mapped to its
/// button. False when it has no windows (the caller shows the tip).
pub(crate) unsafe fn show_preview(btn: i32, cx: i32) -> bool {
    show_preview_inner(null_mut(), btn, cx, false, preview_pairs(null_mut(), btn))
}

/// `show_preview` over the bar `bar` of another monitor, of the windows that button stands for there (#2550).
pub(crate) unsafe fn show_preview_on(bar: HWND, btn: i32, cx: i32) -> bool {
    show_preview_inner(bar, btn, cx, false, preview_pairs(bar, btn))
}

/// Same as `show_preview`, but waits for the pointer to reach it (instead of hiding after 300 ms) so triggering from a tall menu header works (#713).
pub(crate) unsafe fn show_preview_pinned(btn: i32, cx: i32) -> bool {
    show_preview_inner(null_mut(), btn, cx, true, preview_pairs(null_mut(), btn))
}

unsafe fn show_preview_inner(bar: HWND, btn: i32, cx: i32, pinned: bool, pairs: Vec<(HWND, i32)>) -> bool {
    // every card must stay mapped to its own button while dead windows drop and the seen order re-sorts them
    let pairs = prepare_preview_pairs(pairs, |w| IsWindow(w) != 0);
    if !pinned && select_open_button_with_pairs(bar, btn, Some(&pairs)) { return true; }
    let pv = PVWND.get();
    if pairs.is_empty() || pv.is_null() || btn <= 0 { return false; }
    let wins: Vec<HWND> = pairs.iter().map(|&(w, _)| w).collect();
    let win_btn: HashMap<isize, i32> = pairs.iter().map(|&(w, b)| (w as isize, b)).collect();
    let groups = snap_group::groups_for_windows(&wins);
    let mut cards: Vec<PreviewCard> = Vec::with_capacity(groups.len() + wins.len());
    let mut card_btns: Vec<i32> = Vec::with_capacity(cards.capacity());
    for g in groups {
        let Some(first) = g.members.first().map(|m| m.hwnd) else { continue; };
        let focus = g.members.iter().map(|m| m.hwnd).find(|w| wins.contains(w)).unwrap_or(first);
        let members = g.members.into_iter().map(|m| (m.hwnd, m.rect)).collect();
        cards.push(PreviewCard::Group { members, work: g.work, focus });
        card_btns.push(win_btn.get(&(focus as isize)).copied().unwrap_or(btn));
    }
    for (w, b) in pairs {
        cards.push(PreviewCard::Window(w));
        card_btns.push(b);
    }
    // the cards line up left to right like the buttons they stand for (a stable sort keeps the classic
    // preview's seen order, all of whose cards share the one button)
    let mut laid: Vec<(PreviewCard, i32)> = cards.into_iter().zip(card_btns).collect();
    laid.sort_by_key(|(_, b)| *b);
    let (cards, card_btns): (Vec<PreviewCard>, Vec<i32>) = laid.into_iter().unzip();
    let hold = if pinned {
        if mouse_down() { PreviewHold::WaitingRelease } else { PreviewHold::Pinned(GetForegroundWindow() as isize) }
    } else {
        PreviewHold::Hover
    };
    PV_BAR.set(bar);
    PV_BTN.set(btn);
    PV_AWAY.set(0);
    PV_HOLD.set(hold);
    if bar.is_null() { crate::fullscreen::keep_bar_awake(); } else { crate::second::keep_bar_awake(bar); }
    super::preview_wnd::layout_cards(pv, cards, cx, card_btns);
    SetTimer(pv, 1, if pinned { 50 } else { 150 }, None); // hides it once the pointer has left (or the user clicks away when pinned)
    maybe_refresh_smtc(pv);
    true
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
    maybe_refresh_smtc(pv);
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