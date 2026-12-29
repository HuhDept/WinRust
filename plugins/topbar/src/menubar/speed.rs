//! The network speed in the top bar: "↓ 1.2M  ↑ 34K", read once a second, a chip like the CPU's that keeps its width.

use super::*;

/// Logical px: its width, and where its second half starts. An arrow and room for "888M", or "999MB/s", twice.
fn size() -> (i32, i32) {
    if unit() == widgets::NetUnit::Auto { (108, 48) } else { (146, 67) }
}

/// The unit chosen for WinRust's network speed widget.
fn unit() -> widgets::NetUnit {
    #[cfg(test)]
    return TEST_UNIT.get();
    #[cfg(not(test))]
    widgets::NetUnit::from_opt(opt(Opt::NetWidget))
}

/// The place for the two settings: this bar's own and WinRust's network speed widget, which this meter stands for here.
pub(super) fn place_of(own: u32, widget: u32) -> Place {
    match own {
        1 => Place::Tray,
        2 => Place::Network,
        3 => Place::Clock,
        4 => Place::Name,
        _ if widget != 0 => Place::Tray,
        _ => Place::Off,
    }
}

/// What the setting of WinRust's network speed widget shows: on while this meter is.
pub(crate) fn widget_value() -> u32 {
    let v = opt(Opt::NetWidget);
    if v == 0 && on() && place() != Place::Off { 1 } else { v }
}

/// That setting was changed: off is off for this meter too.
pub(crate) fn set_widget(v: u32) {
    set_opt(Opt::NetWidget, v);
    if v == 0 && on() { set_opt(Opt::BarSpeed, 0); }
}

/// This bar's own setting: off switches the widget off too, else it would stay.
pub(crate) fn set_own(v: u32) {
    set_opt(Opt::BarSpeed, v);
    if v == 0 { set_opt(Opt::NetWidget, 0); }
}

/// Where it stands (`Opt::BarSpeed`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Place { Off, Tray, Network, Clock, Name } // in the order of the setting's values

thread_local! {
    static SHOWN: RefCell<(String, String)> = const { RefCell::new((String::new(), String::new())) };
    static LAST: RefCell<widgets::Rates> = const { RefCell::new(None) };
    static NAME_END: Cell<i32> = const { Cell::new(0) }; // where the app's name ended when it was drawn
}
#[cfg(test)]
thread_local! { pub(super) static TEST_PLACE: Cell<Place> = const { Cell::new(Place::Off) }; pub(super) static TEST_UNIT: Cell<widgets::NetUnit> = const { Cell::new(widgets::NetUnit::Auto) }; }

pub(crate) fn place() -> Place {
    #[cfg(test)]
    return TEST_PLACE.get(); // not this PC's own setting
    #[cfg(not(test))]
    place_of(opt(Opt::BarSpeed), opt(Opt::NetWidget))
}

/// The px the right group's layout keeps free for it at `at`.
pub(crate) fn room(at: Place) -> i32 {
    let gap = if at == Place::Tray { sc(widgets::GAP) } else { mac::group_gap() }; // the first of the widgets' row
    if part() == Part::Group && place() == at { sc(size().0) + gap } else { 0 }
}

/// Its left and right edges in the bar laid out as `l`.
pub(super) fn at(l: &Layout) -> Option<(i32, i32)> {
    let w = sc(size().0);
    let before = |x: i32| (x - mac::group_gap() - w, x - mac::group_gap());
    match place() {
        Place::Off => None,
        Place::Tray => Some((l.wid.0 - w, l.wid.0)),
        Place::Network => Some(before(l.sys.0)),
        Place::Clock if clock_place::now() == clock_place::ClockPlace::Left => Some((l.clock.1 + mac::group_gap(), l.clock.1 + mac::group_gap() + w)),
        Place::Clock => Some(before(l.clock.0)),
        Place::Name => Some((NAME_END.get() + sc(10), NAME_END.get() + sc(10) + w)),
    }
}

/// How far to the right the app's name may go, and the speed behind it.
pub(super) fn name_limit(l: &Layout) -> i32 {
    let (at, center) = (place(), clock_place::now() == clock_place::ClockPlace::Center);
    let end = if center { l.clock.0 - if at == Place::Clock { sc(size().0) + mac::group_gap() } else { 0 } } else { l.apps.0 };
    end - sc(12) - if at == Place::Name { sc(size().0) + sc(10) } else { 0 }
}

pub(super) fn name_ends(x: i32) { NAME_END.set(x); }

fn rate(bytes: u64) -> String { widgets::format_rate(bytes, unit()) }

/// Once a second: reads the traffic. Whether the numbers changed.
pub(super) fn read() -> bool {
    if place() == Place::Off {
        return false;
    }
    let octets = widgets::net_octets();
    let Some((down, up)) = LAST.with_borrow_mut(|l| widgets::rates(l, octets)) else { return false };
    if let Some((_, rx, tx)) = octets { fly::net::sample((rx, tx), (down, up)); }
    let now = (rate(down), rate(up));
    SHOWN.with_borrow_mut(|s| {
        let changed = *s != now;
        *s = now;
        changed
    })
}

/// Draws it; `air`: how far its wash stays from the bar's edges.
pub(super) unsafe fn paint(dc: HDC, cr: RECT, l: &Layout, font: HFONT, air: i32) {
    let Some((left, right)) = at(l) else { return };
    let lit = hv(SPEED, HOT.get() == SPEED) * 0.1 + press_t(SPEED) * 0.07;
    widgets::chip(dc, RECT { left, right, top: air, bottom: cr.bottom - air }, lit);
    SelectObject(dc, font);
    let half = size().1;
    SHOWN.with_borrow(|s| {
        for (x, arrow, n) in [(left + sc(10), "↓", &s.0), (left + sc(10 + half), "↑", &s.1)] {
            text(dc, arrow, RECT { left: x, right: x + sc(12), ..cr }, pal().dim, DT_LEFT);
            text(dc, if n.is_empty() { "–" } else { n }, RECT { left: x + sc(12), right: x + sc(half), ..cr }, pal().text, DT_LEFT);
        }
    });
}

/// For the preview: numbers to show without waiting for two readings.
pub(super) fn sample() { SHOWN.set(("1.2M".into(), "34K".into())); }
