//! Where the parts of the panel stand (topbar-mixer-order.txt) and which tabs it has: devices that are listed on the first
//! page already need none.
use super::*;
use devices::{LAST, Page};
use layout::{APPS_CARD_TOP, MASTER_TOP};
use winrust_common::audio::{Endpoint, EndpointState, parts::{Part, order}};

/// Between two parts.
pub(super) const GAP: i32 = 10;
/// The tabs and the space under them.
pub(super) const TABS_H: i32 = 40;

/// What stands where: the tops, logical px. Without tabs the apps' card is at `tabs_top`.
pub(in crate::fly) struct Places {
    pub lists: [Vec<Endpoint>; 2],
    pub tabs: Vec<Page>,
    pub outputs: i32,
    pub inputs: i32,
    pub tabs_top: i32,
}

/// None when only the apps would be left. Inputs that a short screen has no room for keep their tab.
fn tabs(lists: &[Vec<Endpoint>; 2]) -> Vec<Page> {
    let [outputs, inputs] = first::lists();
    let no_room = inputs && lists[1].is_empty() && LAST.with_borrow(|l| l[1].iter().any(|d| d.state == EndpointState::Active));
    let mut tabs = vec![Page::Apps];
    if !outputs { tabs.push(Page::Output); }
    if !inputs || no_room { tabs.push(Page::Input); }
    if tabs.len() == 1 { tabs.clear(); }
    tabs
}

/// Whether the devices of `page` have no tab: they are listed already, and the right-click menu leads to the whole list.
pub(in crate::fly) fn untabbed(page: Page) -> bool {
    devices::slot(page).is_some() && !tabs(&first::listed()).contains(&page)
}

fn strip_h(tabs: &[Page]) -> i32 {
    if tabs.is_empty() { 0 } else { TABS_H }
}

/// How much more there is beside the apps than without the option.
pub(super) fn extra_h() -> i32 {
    let lists = first::listed();
    let cards = [first::volume_h(&lists[0]), first::inputs_h(&lists[1])].into_iter().filter(|&h| h > 0).map(|h| h + GAP).sum::<i32>();
    MASTER_TOP + cards + strip_h(&tabs(&lists)) - APPS_CARD_TOP
}

fn places(apps_h: i32) -> Places {
    let lists = first::listed();
    let tabs = tabs(&lists);
    let mut at = Places { lists, tabs, outputs: 0, inputs: 0, tabs_top: 0 };
    let mut top = MASTER_TOP;
    for part in order(crate::opt(Opt::MixerOrder)) {
        let (place, h) = match part {
            Part::Outputs => (&mut at.outputs, first::volume_h(&at.lists[0])),
            Part::Inputs => (&mut at.inputs, first::inputs_h(&at.lists[1])),
            Part::Apps => (&mut at.tabs_top, strip_h(&at.tabs) + apps_h),
        };
        *place = top;
        if h > 0 { top += h + GAP; }
    }
    at
}

pub(in crate::fly) fn now() -> Places {
    places(current_metrics().apps_h)
}

/// Where the card with the apps or devices starts.
pub(in crate::fly) fn apps_card_top() -> i32 {
    let at = places(0); // its own height moves only what is under it
    at.tabs_top + strip_h(&at.tabs)
}

/// The left edge and the width of tab `i` of `n`.
pub(super) fn tab_x(i: usize, n: usize) -> (i32, i32) {
    let (room, n) = (layout::MIXER_W - 32 + 2, n as i32);
    let step = room / n;
    (16 + i as i32 * step, step - 2)
}
