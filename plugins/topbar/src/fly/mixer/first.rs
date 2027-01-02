//! What the first page lists above the apps (topbar-mixer-outputs.txt): devices to switch to with one click. The outputs
//! take the place of the row that leads to their tab, on the card with the main volume; the inputs have a card under it.
use super::*;
use devices::{LAST, Page};
use winrust_common::audio::{Endpoint, EndpointState};

/// More than these are on their tab; the device in use is always the first.
const MOST: usize = 6;
/// Above and below the inputs on their card.
pub(in crate::fly) const INPUTS_PAD: i32 = 4;
/// Between their card and the tabs.
pub(in crate::fly) const GAP: i32 = 10;
const INPUTS_FRAME: i32 = INPUTS_PAD * 2 + GAP;

/// Whether the outputs and the inputs are listed.
pub(super) fn lists() -> [bool; 2] {
    let mode = crate::opt(Opt::MixerOutputs);
    [mode != 0, mode == 2]
}

/// The lists to read for the first page while `page` is open, which reads its own.
pub(super) fn wanted(page: Page) -> [bool; 2] {
    let mut wanted = lists();
    if let Some(i) = devices::slot(page) { wanted[i] = false; }
    wanted
}

/// The rows that fit: with a short screen the apps keep room for one of theirs.
fn fitting(known: &[Vec<Endpoint>; 2], [outputs, inputs]: [bool; 2], room: i32) -> [Vec<Endpoint>; 2] {
    let rows = |i: usize, most: i32| {
        let active = known[i].iter().filter(|d| d.state == EndpointState::Active).cloned().collect();
        let mut rows = hidden::listed(active);
        rows.truncate(MOST.min(most as usize));
        rows
    };
    let spare = if room > 0 { (room - layout::LEAST_H).max(0) } else { i32::MAX };
    let outs = if outputs { rows(0, 1 + spare / MASTER_OUT_H) } else { Vec::new() };
    let left = spare - extra(&outs) - INPUTS_FRAME;
    let ins = if inputs { rows(1, left.max(0) / MASTER_OUT_H) } else { Vec::new() };
    [outs, ins]
}

/// How much taller the first card is than with the single row.
fn extra(outputs: &[Endpoint]) -> i32 {
    (outputs.len() as i32 - 1).max(0) * MASTER_OUT_H
}

/// The outputs and the inputs to draw; no outputs = the single row with the name of the one in use.
pub(in crate::fly) fn listed() -> [Vec<Endpoint>; 2] {
    LAST.with_borrow(|l| fitting(l, lists(), layout::available_logical_h()))
}

/// The heights the lists add: to the first card, and with the inputs' card to everything above the apps.
pub(in crate::fly) fn heights([outputs, inputs]: &[Vec<Endpoint>; 2]) -> (i32, i32) {
    let card = if inputs.is_empty() { 0 } else { INPUTS_FRAME + inputs.len() as i32 * MASTER_OUT_H };
    (extra(outputs), extra(outputs) + card)
}

pub(super) fn above_h() -> i32 {
    heights(&listed()).1
}

pub(super) fn choose(id: u64) {
    let found = LAST.with_borrow(|l| [Page::Output, Page::Input].into_iter().zip(l)
        .find_map(|(page, list)| Some((page, list.iter().find(|d| devices::key(d) == id)?.clone()))));
    if let Some((page, dev)) = found.filter(|(_, d)| !d.default) { devices::choose_on(page, dev); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EndpointState::*;

    fn dev(name: &str, i: usize, state: EndpointState) -> Endpoint {
        Endpoint { id: format!("first-test-{name}-{i}"), name: format!("{name} {i}"), default: i == 0, state }
    }

    fn known(n: usize) -> [Vec<Endpoint>; 2] {
        ["out", "in"].map(|name| (0..n).map(|i| dev(name, i, if i == 1 { Disabled } else { Active })).collect())
    }

    #[test]
    fn only_devices_that_can_be_chosen_and_fit_are_on_the_first_page() {
        let known = known(9);
        let sizes = |lists, room| fitting(&known, lists, room).map(|l| l.len());
        let both = fitting(&known, [true, true], 0);
        assert_eq!(both.each_ref().map(Vec::len), [MOST, MOST]);
        assert_eq!(both[1][..2].iter().map(|d| &*d.id).collect::<Vec<_>>(), ["first-test-in-0", "first-test-in-2"]);
        assert_eq!(sizes([false, false], 0), [0, 0]);
        assert_eq!(sizes([true, false], 2000), [MOST, 0]);
        assert_eq!(sizes([true, true], 200), [1, 0]); // no room: as without the option
        let two_more = layout::LEAST_H + 2 * MASTER_OUT_H;
        assert_eq!(sizes([true, true], two_more), [3, 0]); // the outputs come first
        assert_eq!(sizes([true, true], layout::LEAST_H + 5 * MASTER_OUT_H + INPUTS_FRAME + 2 * MASTER_OUT_H), [MOST, 2]);
    }

    #[test]
    fn the_first_page_makes_room_for_the_devices_and_each_has_its_row() {
        // the option is process-wide: a process of its own, no race with the other mixer tests
        const CHILD: &str = "WINRUST_MIXER_FIRST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let profile = std::env::temp_dir().join(format!("winrust-mixer-first-{}", std::process::id()));
            let name = "fly::mixer::first::tests::the_first_page_makes_room_for_the_devices_and_each_has_its_row";
            let run = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", name, "--nocapture"])
                .env(CHILD, "1").env("APPDATA", &profile).output().unwrap();
            let _ = std::fs::remove_dir_all(&profile);
            assert!(run.status.success() && String::from_utf8_lossy(&run.stdout).contains("1 passed"), "{}", String::from_utf8_lossy(&run.stderr));
            return;
        }
        let set = |mode| crate::options::opt_vals()[Opt::MixerOutputs as usize].store(mode, Relaxed);
        let size = || (mixer_size().1, app_row_y(0, 0).0);
        let compact = size();
        let taller = |by: i32| (compact.0 + by, compact.1 + by);
        LAST.with_borrow_mut(|l| *l = known(4)); // three that can be chosen
        assert_eq!(size(), compact); // off by default
        assert!(mixer_rects().iter().any(|(_, a)| *a == Act::MixerOutputs));
        set(1);
        assert_eq!(size(), taller(2 * MASTER_OUT_H));
        set(2);
        assert_eq!(size(), taller(5 * MASTER_OUT_H + INPUTS_FRAME));
        let rs = mixer_rects();
        assert!(!rs.iter().any(|(_, a)| *a == Act::MixerOutputs));
        let at = |want: Act| rs.iter().find(|(_, a)| *a == want).unwrap().0;
        let row = |name, i| at(Act::MixerDevice(devices::key(&dev(name, i, Active))));
        // from the top: the outputs, the volume, the inputs, the tabs
        let order = [row("out", 0), row("out", 2), row("out", 3), at(Act::VolSlide), row("in", 0), row("in", 2), row("in", 3),
            at(Act::MixerPage(Page::Apps))];
        assert!(order.windows(2).all(|w| w[0].bottom <= w[1].top));
        LAST.with_borrow_mut(|l| l[1].clear()); // no microphone: no card
        assert_eq!(size(), taller(2 * MASTER_OUT_H));
        LAST.with_borrow_mut(|l| l[0].clear()); // not read yet: the single row
        assert!(mixer_rects().iter().any(|(_, a)| *a == Act::MixerOutputs));
        assert_eq!(size(), compact);
    }
}
