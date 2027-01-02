//! topbar: the search card (rs-launcher's window) keeping a hidden bar on screen, when the settings ask for it.
use super::*;
use windows_sys::Win32::Graphics::Gdi::HMONITOR;
use winrust_common::search::hidden_bar::HiddenBar;

/// The search card is open on `mon` and the bar is to be there with it.
pub(crate) unsafe fn search_card_wants_bar(mon: HMONITOR) -> bool {
    if HiddenBar::from_opt(opt(Opt::SearchHiddenBar)) != HiddenBar::ShowBar {
        return false;
    }
    let card = FindWindowW(wide("rs_launcher").as_ptr(), null());
    !card.is_null() && IsWindowVisible(card) != 0 && MonitorFromWindow(card, MONITOR_DEFAULTTONEAREST) == mon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_asks_for_the_bar_only_when_chosen() {
        let was = opt(Opt::SearchHiddenBar);
        for other in [HiddenBar::Leave, HiddenBar::AtEdge] {
            opt_vals()[Opt::SearchHiddenBar as usize].store(other as u32, Relaxed);
            assert!(!unsafe { search_card_wants_bar(null_mut()) });
        }
        opt_vals()[Opt::SearchHiddenBar as usize].store(was, Relaxed);
        assert!(KeepOpen { search_open: true, ..Default::default() }.any());
    }
}
