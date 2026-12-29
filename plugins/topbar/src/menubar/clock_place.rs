//! Where the clock stands in the top bar: at its right end, in the middle, or behind the logo. The bell stays at the right.

use super::*;

/// In the order of the setting's values (`Opt::ClockPlace`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum ClockPlace { Right, Center, Left }

#[cfg(test)]
thread_local! { pub(crate) static TEST_CLOCK: Cell<ClockPlace> = const { Cell::new(ClockPlace::Right) }; }

/// The setting, in any bar.
pub(crate) fn chosen() -> ClockPlace {
    #[cfg(test)]
    return TEST_CLOCK.get(); // not this PC's own setting
    #[cfg(not(test))]
    match opt(Opt::ClockPlace) { 1 => ClockPlace::Center, 2 => ClockPlace::Left, _ => ClockPlace::Right }
}

/// The place in the bar that is laid out now; a dock has its clock at the end.
pub(crate) fn now() -> ClockPlace {
    if part() == Part::Group && clock_w() > 0 { chosen() } else { ClockPlace::Right }
}

/// The clock's edges in a bar `w` px wide when it is not at the right end; `limit`: where the right group begins. The
/// middle gives way to a long group.
pub(crate) fn cell(w: i32, limit: i32) -> (i32, i32) {
    let first = left::logo().1 + sc(4);
    let left = if now() == ClockPlace::Left { first } else { ((w - clock_w()) / 2).min(limit - mac::group_gap() - clock_w()).max(first) };
    (left, left + clock_w())
}

/// Where the bar's left side goes on: behind the logo, or behind the clock and what stands at it.
pub(super) fn left_end() -> i32 {
    unsafe {
        as_group(|| match now() {
            ClockPlace::Left => cell(0, 0).1 + sc(4) + speed::room(speed::Place::Clock),
            _ => left::logo().1,
        })
    }
}
