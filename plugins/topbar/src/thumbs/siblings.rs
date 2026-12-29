//! The run of adjacent same-program buttons behind a hovered one: the split modes preview them as one group.

use super::*;

pub(super) fn button_wins(btn: i32) -> Vec<HWND> {
    BTNS.with_borrow(|b| b.get(btn as usize).map(|b| b.wins.clone()).unwrap_or_default())
}

/// The windows of app button `btn`'s run of adjacent same-program buttons, each mapped to its button. The run
/// ends at any other program's button, an idle pin included, so neighbours only (#...). `bar_mon` keeps only
/// the windows of that bar's monitor. Empty `per` = the classic single-button preview.
pub(super) unsafe fn sibling_group(btn: i32, bar_mon: Option<HWND>) -> (Vec<HWND>, Vec<i32>) {
    let on_mon = |w: HWND| bar_mon.is_none_or(|bar| MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST));
    BTNS.with_borrow(|b| {
        let id = |i: usize| -> Option<String> {
            let w = b.get(i)?.wins.first().copied()?;
            group_key(&exe_of(w), &win_meta(w).0)
        };
        let btn = btn.max(1) as usize;
        let Some(my) = id(btn) else { return (button_wins(btn as i32), Vec::new()) };
        let (mut lo, mut hi) = (btn, btn);
        while lo > 1 && id(lo - 1).as_deref() == Some(my.as_str()) { lo -= 1; }
        while hi + 1 < b.len() && id(hi + 1).as_deref() == Some(my.as_str()) { hi += 1; }
        let mut wins: Vec<HWND> = Vec::new();
        let mut per: Vec<i32> = Vec::new();
        for i in lo..=hi {
            for &w in &b[i].wins {
                if on_mon(w) { wins.push(w); per.push(i as i32); }
            }
        }
        (wins, per)
    })
}