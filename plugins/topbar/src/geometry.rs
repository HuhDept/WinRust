//! topbar: where the bar and its parts go: sides, floating mode, DPI scaling and widths.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

/// A corner radius in logical px, 0 in the square styles, respecting `geometry.control_radius_dip`.
pub(super) fn rr(v: i32) -> i32 {
    let r = i18n::style::resolved_bar();
    if r.corners == i18n::style::CornerMode::Square {
        return 0;
    }
    if r.era_variant.is_some() {
        return sc((r.geometry.control_radius_dip as i32).min(v));
    }
    sc(v)
}

/// The bar sits at the top of the screen (resolved from `resolved_bar().side`, including Tiling).
pub(super) fn at_top() -> bool {
    !vert() && i18n::style::side() == i18n::style::Side::Top
}

/// The bar stands on the left or right edge of the screen (its "width" is bar_h(), it spans the screen height).
pub(super) fn vert() -> bool {
    matches!(i18n::style::side(), i18n::style::Side::Left | i18n::style::Side::Right)
}

/// Whether the bottom-edge bar uses the floating dock layout: active for `FloatingDock`/`MacDock` layout modes,
/// with `Opt::FloatDock`, or when autohide and `floating` are both on.
pub(crate) fn floats_for(layout_mode: i18n::style::BarLayoutMode, side: i18n::style::Side, autohide: bool, enabled: bool, float_dock: bool) -> bool {
    side == i18n::style::Side::Bottom
        && (matches!(layout_mode, i18n::style::BarLayoutMode::FloatingDock | i18n::style::BarLayoutMode::MacDock)
            || float_dock
            || (autohide && enabled))
}

#[cfg(test)]
pub(super) fn floats(s: Style, side: i18n::style::Side, autohide: bool, enabled: bool, float_dock: bool) -> bool {
    floats_for(i18n::style::preset_for(s).bar.layout_mode, side, autohide, enabled, float_dock)
}

pub(super) fn floating_bar() -> bool {
    let r = i18n::style::resolved_bar();
    !matches!(r.layout_mode, i18n::style::BarLayoutMode::FloatingDock | i18n::style::BarLayoutMode::MacDock)
        && floats_for(r.layout_mode, i18n::style::side(), i18n::style::autohide(), r.floating, opt(Opt::FloatDock) != 0)
}

/// The floating dock (a pill in the middle of the bottom edge); the macOS dock layout is a dock too.
pub(super) fn dock() -> bool {
    let r = i18n::style::resolved_bar();
    floats_for(r.layout_mode, i18n::style::side(), i18n::style::autohide(), r.floating, opt(Opt::FloatDock) != 0)
}
/// The macOS style.
pub(super) fn mac() -> bool {
    style() == Style::Mac
}
/// The macOS dock: a glass shelf as wide as its icons, magnifying under the pointer.
pub(super) fn mac_dock() -> bool {
    i18n::style::resolved_bar().layout_mode == i18n::style::BarLayoutMode::MacDock && dock()
}

/// Screen x of a side bar's current left edge, slid away by the show/hide animation.
pub(super) unsafe fn bar_x() -> i32 {
    let left = barmon::left();
    if i18n::style::side() == i18n::style::Side::Left { left - bar_off() } else { left + barmon::width() - bar_h() + bar_off() }
}

/// Top-left of the bar window now.
pub(super) unsafe fn bar_pos() -> (i32, i32) {
    if vert() { (bar_x(), barmon::top()) } else { (bar_x_w().0, bar_y()) }
}

/// Screen x of a popup of width `w` next to a side bar.
pub(super) unsafe fn side_x(w: i32) -> i32 {
    if i18n::style::side() == i18n::style::Side::Left { barmon::left() + bar_h() + sc(8) } else { barmon::left() + barmon::width() - bar_h() - sc(8) - w }
}

/// Length of the bar's long axis: the screen height for a side bar, the width otherwise.
pub(super) unsafe fn axis_len() -> i32 {
    if vert() { barmon::height() } else { barmon::width() }
}

/// Gap under the floating dock.
pub(super) fn dock_gap() -> i32 {
    if mac_dock() { sc(4) } else if dock() { sc(8) } else { 0 }
}

/// Screen x and width of the bar: the whole screen, the dock, or a centered bar sized to its contents.
pub(super) unsafe fn bar_x_w() -> (i32, i32) {
    let (cx, left) = (barmon::width(), barmon::left());
    if mac_dock() {
        let w = mac::width();
        (left + (cx - w) / 2, w)
    } else if dock() {
        let w = dock_w(cx);
        (left + fit::centered_x(cx, w), w)
    } else if let Some(w) = fit_content_w() {
        let w = fit::fitted_width(cx, w, sc(240));
        (left + fit::centered_x(cx, w), w)
    } else {
        (left, cx)
    }
}

/// Width of the floating dock on a monitor `cx` wide, for the buttons in effect: three fifths of it, or its contents.
pub(super) unsafe fn dock_w(cx: i32) -> i32 {
    fit::dock_width(cx, (cx * 3 / 5).max(sc(720)), fit_content_w(), sc(720), sc(240))
}

/// Natural width needed by the current buttons and the controls to their right.
pub(super) unsafe fn fit_content_w() -> Option<i32> {
    if !fit::keep_natural_widths(opt(Opt::FitContent) != 0, floating_bar()) || vert() {
        return None;
    }
    let (_, icon_slot, label_max) = bar_button_limits();
    let start_left = i18n::style::start_left();
    let gap = bar_gap();
    let (compact_n, labeled_n) = if show_labels() {
        let n = primary_n();
        BTNS.with_borrow(|buttons| {
            let labeled: Vec<bool> = buttons.iter().take(n).enumerate().map(|(i, b)| i > 0 && !b.wins.is_empty()).collect();
            let labeled_n = labeled.iter().filter(|&&on| on).count() as i32;
            let idle_pins = labeled.iter().skip(1).filter(|&&on| !on).count() as i32;
            (lead_keys().len() as i32 + i32::from(!start_left) + idle_pins, labeled_n)
        })
    } else {
        ((primary_n() as i32 + lead_keys().len() as i32 - i32::from(start_left)).max(0), 0)
    };
    // What one icon-only button takes depends on the row: a row with labels draws them at the bar-size icon slot,
    // a row without them at `icon_px() + 2 * sc(8)` (`layout()`'s pitch), which the icon size setting moves.
    // Reserving the wrong one left the bar narrower than the row it holds and its last buttons under the tray
    // chevron and the widget pills (#540, #1915). Labeled buttons are accounted for separately below.
    let compact_w = fit::compact_reserve(show_labels(), icon_slot, fit::compact_width(icon_px(), icon_air()));
    let start_w = paint::start_button_width(compact_w);
    let left = sc(GEAR_X.0)
        + if start_left { start_w + gap } else { 0 }
        + if gear_on_bar() { sc(GEAR_X.1 + 6) } else { 0 };
    let rtools = right_tool_keys().len() as i32;
    let rtools_w = if rtools > 0 { rtools * sc(32) + (rtools - 1) * gap + sc(8) } else { 0 };
    let right = sc(6) + clock_w() + sc(4) + sc(32) * power_keys().len() as i32
        + sc(4) + sys_w() + widgets::width() + argus::width_with_tray(sc(24) * tray_count() as i32) + sc(16)
        + rtools_w
        + sc(i32::from(showdesk_strip()) * showdesk_w()); // the strip is right of the clock (buttons.rs layout)
    let start_extra = if start_left { 0 } else { (start_w - compact_w).max(0) };
    Some(fit::content_width(compact_n, labeled_n, gap, compact_w, label_max, left + start_extra, right))
}

/// Screen y of the bar's current top edge, slid away by the show/hide animation.
pub(super) unsafe fn bar_y() -> i32 {
    if at_top() { barmon::top() - bar_off() } else { bar_top() + bar_off() }
}

/// Screen y of a popup of height `h` next to the bar: above it, or below it when the bar is at the top.
pub(super) unsafe fn pop_y(h: i32) -> i32 {
    if vert() { barmon::top() + barmon::height() - sc(8) - h } else if at_top() { barmon::top() + bar_h() + sc(8) } else { bar_top() - sc(8) - h }
}

/// Height in px a popup next to the bar can take without leaving the screen (8 px kept free at both ends).
pub(super) unsafe fn pop_room() -> i32 {
    let sh = barmon::height();
    if vert() { sh - sc(16) } else if at_top() { sh - bar_h() - sc(16) } else { bar_top() - barmon::top() - sc(16) }
}

pub(super) fn display_scale() -> f32 {
    pick_scale(SCALE.get(), f32::from_bits(SCALE_BITS.load(Relaxed)))
}

/// This thread's scale; a thread that never set one (a worker, 0.0) takes the main bar's. A monitor at 100% is a scale
/// too: taking it for "not set" drew its bar at the primary monitor's scale (#1267).
fn pick_scale(own: f32, shared: f32) -> f32 {
    if own > 0.0 { own } else { shared }
}

pub(super) fn sc(v: i32) -> i32 {
    (v as f32 * display_scale()) as i32
}

/// Taskbar symbols use the chosen size; slots and hit targets stay unchanged.
pub(super) fn icon_sc(v: i32) -> i32 {
    if mac_dock() {
        return ((v as f32 * mac::side().1 * display_scale()).round() as i32).max(1); // the Oxid dock: by its height
    }
    sc((v as f32 * i18n::style::icon_size() as f32 / 100.0).round() as i32).max(1)
}

/// Pure logical horizontal taskbar height (DIP) derived from `GeometrySpec` and user `bar_size`.
/// Yields 30 DIP for XP, 40 DIP for Win7/8/8.1/10, and 48 DIP for Win11 at Normal size (`bar_size == 1`).
pub(crate) fn bar_height_dip_for(bar_size: u8, era_variant_active: bool, normal_dip: u16, compact_dip: u16) -> i32 {
    let s = bar_size as usize % 4; // 0=small, 1=normal, 2=large, 3=very small
    if era_variant_active && normal_dip > 0 {
        let base = normal_dip as i32;
        let compact = if compact_dip > 0 { compact_dip as i32 } else { (base - 6).max(26) };
        return match s {
            0 => compact.min(base),
            1 => base,
            2 => base + 8,
            _ => (compact - 4).max(26),
        };
    }
    let d = [-6, 0, 8, -12][s];
    BAR_H + d
}

/// Effective logical horizontal taskbar height in DIPs.
pub(crate) fn bar_height_dip() -> i32 {
    let r = i18n::style::resolved_bar();
    bar_height_dip_for(
        i18n::style::bar_size(),
        r.era_variant.is_some(),
        r.geometry.taskbar_normal_dip,
        r.geometry.taskbar_compact_dip,
    )
}

/// Thickness of a panel on a vertical or horizontal edge at the current scale.
pub(super) fn bar_h_for_vert(vertical: bool) -> i32 {
    let d = [-6, 0, 8, -12][i18n::style::bar_size() as usize % 4]; // small / normal / large / very small
    if vertical { sc(side_resize::width(d, opt(Opt::SideTitles) != 0 && !mac(), side_resize::saved_width())) } else { sc(bar_height_dip()) }
}

pub(super) fn bar_h() -> i32 {
    if mac_dock() {
        return mac::bar_height();
    }
    bar_h_for_vert(vert())
}

pub(super) fn lang_slot() -> i32 {
    // topbar-no-lang.txt = 1: no label, and no slot for it either (paint() and the hit test then skip it).
    if opt(Opt::NoLang) != 0 {
        return 0;
    }
    tray_grid::metrics().lang
}

/// The network icon's slot, 0 when it is hidden (topbar-no-network.txt).
pub(super) fn net_slot() -> i32 {
    if opt(Opt::NoNet) != 0 { 0 } else if caelestia_bar() { paint::STATUS_SLOT } else { tray_grid::metrics().wifi }
}

/// The sound icon's slot, 0 when it is hidden (topbar-no-sound.txt).
pub(super) fn vol_slot() -> i32 {
    if opt(Opt::NoSound) != 0 { 0 } else if caelestia_bar() { paint::STATUS_SLOT } else { tray_grid::metrics().vol }
}

/// The PC battery slot (icon + percentage), 0 when no battery is present.
pub(super) fn bat_slot() -> i32 {
    if BAT.get().0 < 0 { 0 } else if caelestia_bar() { paint::STATUS_SLOT } else { tray_grid::metrics().bat }
}

/// One connected device's battery slot (icon + percentage).
pub(super) fn dev_slot() -> i32 {
    tray_grid::metrics().dev
}

/// The width of the right group: exactly what paint() draws at those offsets. A wider slot was a hole between the
/// volume icon and the clock (and a click on empty space opened the battery panel).
pub(super) fn sys_w_for_vert(vertical: bool) -> i32 {
    let g = tray_grid::metrics();
    if caelestia_bar() {
        // the side bar's own equal slots
        let pill = net_slot() + vol_slot() + bat_slot();
        return sc(lang_slot() + if pill > 0 { pill + g.end } else { 0 });
    }
    let total = g.sys_logical_width(
        opt(Opt::NoLang) == 0,
        opt(Opt::NoNet) == 0,
        opt(Opt::NoSound) == 0,
        BAT.get().0 >= 0,
        devbat::list().len(),
        vertical,
    );
    sc(total)
}

pub(super) fn sys_w() -> i32 {
    if !tray_grid::active() {
        return unsafe { mac::status().0.w }; // the Oxid dock lays the group out by its symbols' ink
    }
    sys_w_for_vert(vert())
}

/// Width and height of `s` in the font `f` of `dc`.
pub(super) unsafe fn text_size(dc: HDC, f: HFONT, s: &str) -> (i32, i32) {
    SelectObject(dc, f);
    winrust_common::dwrite::measure_text(dc, s, 0, DT_SINGLELINE | DT_NOPREFIX)
}

/// The clock cell: along a horizontal bar, the wider of the time and the date in the bar's own fonts (with equal air on
/// both sides); along a vertical side bar, the stacked clock height.
pub(super) fn clock_w() -> i32 {
    if opt(Opt::NoClock) != 0 || second::hides().clock {
        return 0;
    }
    if vert() {
        return paint::vert_clock_h();
    }
    clock_width_for(mac_dock())
}

// Secondary bars always paint the two-line clock, even if the primary uses the dock.
pub(super) fn clock_width_for(dock: bool) -> i32 {
    unsafe {
        if !dock { return second::clock_width::clock_cell(); }
        let [f_txt, _, _, _] = bar_fonts();
        let dc = CreateCompatibleDC(null_mut());
        let w = text_size(dc, f_txt, &mac::clock_line()).0 + 2 * sc(10);
        DeleteDC(dc);
        w
    }
}

/// The cell of the clock: the wider of its two lines plus the same air on both sides.
pub(super) fn clock_cell_w(tw: i32, dw: i32) -> i32 {
    (tw.max(dw) + 2 * sc(CLOCK_PAD)).max(sc(CLOCK_MIN))
}

/// Screen y of the bar's top edge when it is in place (bottom of its monitor, or its top in the tiling style).
pub(super) unsafe fn bar_top() -> i32 {
    if at_top() { barmon::top() } else { barmon::top() + barmon::height() - bar_h() - dock_gap() }
}

#[cfg(test)]
mod scale_tests {
    #[test]
    fn a_monitor_at_100_percent_keeps_its_own_scale() {
        assert_eq!(super::pick_scale(1.0, 1.5), 1.0);
        assert_eq!(super::pick_scale(2.0, 1.5), 2.0);
        assert_eq!(super::pick_scale(0.0, 1.5), 1.5);
    }

    #[test]
    fn bar_height_dip_follows_era_geometry_and_bar_size_override() {
        // Non-era presets keep 48 DIP normal (42 / 48 / 56 / 36)
        assert_eq!(super::bar_height_dip_for(1, false, 48, 40), 48);
        assert_eq!(super::bar_height_dip_for(0, false, 48, 40), 42);
        assert_eq!(super::bar_height_dip_for(2, false, 48, 40), 56);
        assert_eq!(super::bar_height_dip_for(3, false, 48, 40), 36);
        // Classic eras: XP 30 DIP, Win7/8/10 40 DIP, Win11 48 DIP
        assert_eq!(super::bar_height_dip_for(1, true, 30, 30), 30);
        assert_eq!(super::bar_height_dip_for(1, true, 40, 30), 40);
        assert_eq!(super::bar_height_dip_for(0, true, 40, 30), 30);
        assert_eq!(super::bar_height_dip_for(1, true, 48, 40), 48);
    }
}
