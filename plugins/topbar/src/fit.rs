/// Minimum axis length that keeps natural button widths and the right-hand controls clear.
pub(crate) const fn content_width(
    compact_n: i32,
    labeled_n: i32,
    gap: i32,
    icon_max: i32,
    label_max: i32,
    left: i32,
    right: i32,
) -> i32 {
    let compact_n = if compact_n > 0 { compact_n } else { 0 };
    let labeled_n = if labeled_n > 0 { labeled_n } else { 0 };
    let count = compact_n + labeled_n;
    let gap_n = if count > 1 { count - 1 } else { 0 };
    let buttons = compact_n * icon_max + labeled_n * label_max + gap_n * gap;
    left + buttons + right
}

/// Segmented floating bars leave room between groups unless content-fit is explicitly selected.
pub(crate) const fn keep_natural_widths(content_fit: bool, floating_bar: bool, segmented: bool) -> bool {
    content_fit || (floating_bar && !segmented)
}

pub(crate) fn dock_span(screen_w: i32, default_w: i32, segmented: bool, inset: i32) -> i32 {
    if segmented { (screen_w - 2 * inset).max(0) } else { default_w }
}

/// Width of one compact (icon-only) button: the icon plus its air on both sides, the same number `layout()` draws as
/// `bw`. The icon size setting moves it, so it cannot be a fixed bar-size slot.
pub(crate) const fn compact_width(icon_px: i32, air: i32) -> i32 {
    let icon_px = if icon_px > 0 { icon_px } else { 0 };
    let air = if air > 0 { air } else { 0 };
    icon_px + 2 * air
}

/// What `content_width()` has to reserve per compact (icon-only) button. A row with labels draws its icon-only
/// buttons at the bar-size icon slot, a row without them at the icon's own pitch; reserving the other one made the
/// bar narrower than the row it holds and its last buttons ran into the tray (#1915, #540).
pub(crate) const fn compact_reserve(labels: bool, icon_slot: i32, pitch: i32) -> i32 {
    if labels {
        icon_slot
    } else {
        pitch
    }
}

/// Width of one compact (icon-only) button in a row of `n` that has `room` to live in: the pitch while the row
/// fits, otherwise squeezed to fit and never below `min_w`. A content-fit bar is capped by the screen, so it
/// squeezes too instead of painting its last buttons under the tray icons (#1915).
pub(crate) const fn compact_slot(n: i32, room: i32, gap: i32, pitch: i32, min_w: i32) -> i32 {
    let n = if n > 0 { n } else { 1 };
    if n * (pitch + gap) - gap <= room {
        return pitch;
    }
    let squeezed = (room + gap) / n - gap;
    if squeezed < min_w {
        min_w
    } else if squeezed > pitch {
        pitch
    } else {
        squeezed
    }
}

/// Width of the dock: fit to natural content when enabled, otherwise keep its configured default.
pub(crate) const fn dock_width(screen_w: i32, default_w: i32, content_w: Option<i32>, dock_min_w: i32, fit_min_w: i32) -> i32 {
    match content_w {
        Some(w) => fitted_width(screen_w, w, fit_min_w),
        None => fitted_width(screen_w, default_w, dock_min_w),
    }
}

pub(crate) const fn centered_x(screen_w: i32, content_w: i32) -> i32 {
    (screen_w - content_w) / 2
}

pub(crate) const fn fitted_width(screen_w: i32, content_w: i32, min_w: i32) -> i32 {
    let screen_w = if screen_w > 0 { screen_w } else { 0 };
    let content_w = if content_w < screen_w { content_w } else { screen_w };
    let min_w = if min_w < screen_w { min_w } else { screen_w };
    let min_w = if min_w > 0 { min_w } else { 0 };
    if content_w > min_w { content_w } else { min_w }
}

/// Width of a bar on the left or right edge in logical px, for the bar size's delta `d`; with window titles it is a list.
pub(crate) const fn side_width(d: i32, titles: bool) -> i32 {
    if titles { 220 + 4 * d } else { 60 + d }
}

/// The air a side bar can afford on each side of an app icon: the spacing setting's air, capped by what the
/// axis affords per button (`(room + gap) / n - gap` is the largest pitch that fits whole). A crowded axis
/// gives up air before icon size (#4066).
pub(crate) const fn side_air(icon_px: i32, spacing_air: i32, room: i32, n: i32, gap: i32) -> i32 {
    let spacing_air = if spacing_air > 0 { spacing_air } else { 0 };
    if n <= 0 || room <= 0 {
        return spacing_air;
    }
    let afford_air = ((room + gap) / n - gap - icon_px) / 2;
    if afford_air < 0 {
        0
    } else if afford_air < spacing_air {
        afford_air
    } else {
        spacing_air
    }
}

/// Cell of one icon-only side-bar button: `compact_slot` at the pitch the axis can afford. The main bar
/// (`buttons::layout::measured`) and the secondary side bars (`second::slots`) share it — pitch, air and
/// gap alike — so equal rooms give equal cells at every icon size and spacing (#4066).
pub(crate) const fn side_cell(n: i32, room: i32, gap: i32, icon_px: i32, spacing_air: i32, min_w: i32) -> i32 {
    compact_slot(n, room, gap, compact_width(icon_px, side_air(icon_px, spacing_air, room, n, gap)), min_w)
}

/// (along-axis start, size) of `n` buttons on an untitled side bar `width` px long, the last `side` px
/// holding the end groups: `side_cell` at the caller's gap/air, centred (or from the start when `left`)
/// without running into the end groups. Pure: the caller scales `gap`, `icon` and `air` alike (#4066).
#[allow(clippy::too_many_arguments)]
pub(crate) fn side_slots(width: i32, n: usize, side: i32, gap: i32, icon: i32, air: i32, min_w: i32, left: bool) -> Vec<(i32, i32)> {
    if n == 0 {
        return Vec::new();
    }
    let room = (width - side - 2 * gap).max(1);
    let bh = side_cell(n as i32, room, gap, icon, air, min_w);
    let used = n as i32 * (bh + gap) - gap;
    let top = if left { gap } else { ((width - used) / 2).min(width - side - gap - used).max(gap) };
    (0..n).map(|i| (top + i as i32 * (bh + gap), bh)).collect()
}

/// Air kept around a drawn side-bar icon: the spacing setting's air, shrunk to what its cell affords beside
/// the icon, so a squeezed cell gives up air before it gives up the chosen icon size (#4066).
pub(crate) const fn side_paint_air(want: i32, cell: i32, spacing_air: i32) -> i32 {
    let spacing_air = if spacing_air > 0 { spacing_air } else { 0 };
    let afford = if cell > want { (cell - want) / 2 } else { 0 };
    if afford < spacing_air { afford } else { spacing_air }
}

/// Drawn size of an icon-only side-bar button icon: the size asked for (`want`, already scaled), shrunk to
/// fit its cell along the axis (keeping `air` px free on both sides) and across the bar, where `cross` is
/// the drawable band itself (already inside the side padding), and never below `floor` — except that the
/// result never exceeds what the cell and the band afford, so a degenerate rect cannot overflow (#4066).
/// The main and secondary side bars, titled or not, draw by this one rule.
pub(crate) const fn side_compact_icon(want: i32, cell: i32, cross: i32, air: i32, floor: i32) -> i32 {
    let in_cell = if cell > 2 * air { cell - 2 * air } else { 1 };
    let in_cross = if cross > 0 { cross } else { 1 };
    let avail = if in_cell < in_cross { in_cell } else { in_cross };
    let drawn = if want < avail { want } else { avail };
    let floor = if floor < avail { floor } else { avail };
    if drawn < floor { floor } else { drawn }
}

/// Width of each app cell in the Oxid dock: natural `cell` while `apps_n * cell <= room`, otherwise shrunk to fit `room`
/// without letting apps cross into the right-hand controls.
pub(crate) const fn dock_cell(apps_n: i32, room: i32, cell: i32, min_cell: i32) -> i32 {
    let cell = if cell > 0 { cell } else { 1 };
    let min_cell = if min_cell > 0 { min_cell } else { 1 };
    let floor = if min_cell < cell { min_cell } else { cell };
    if apps_n <= 0 || apps_n * cell <= room {
        cell
    } else if room <= 0 {
        floor
    } else {
        let fit = room / apps_n;
        if fit < floor { floor } else if fit > cell { cell } else { fit }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segmented_floating_docks_leave_room_unless_content_fit_is_explicit() {
        for scale in [1, 2, 3] {
            let screen = 1920 * scale;
            let span = dock_span(screen, 1152 * scale, true, 8 * scale);
            assert_eq!(span, screen - 16 * scale);
            assert!(!keep_natural_widths(false, true, true));
            assert_eq!(dock_width(screen, span, None, 720 * scale, 240 * scale), span);
            assert!(keep_natural_widths(true, true, true));
            assert_eq!(dock_width(screen, span, Some(800 * scale), 720 * scale, 240 * scale), 800 * scale);
            assert_eq!(dock_span(screen, 1152 * scale, false, 8 * scale), 1152 * scale);
        }
    }

    #[test]
    fn a_titled_side_bar_is_a_list_at_every_bar_size() {
        for d in [-12, -6, 0, 8] {
            assert_eq!(side_width(d, false), 60 + d);
            assert!(side_width(d, true) >= 160, "{d}");
        }
        assert!(side_width(-12, true) < side_width(-6, true) && side_width(0, true) < side_width(8, true));
    }

    /// The drawn icon of a side-bar button at `icon` px in a cell from `side_cell`, by the paint rule.
    fn drawn(n: i32, room: i32, gap: i32, icon: i32, spacing: i32, cross: i32) -> i32 {
        let cell = side_cell(n, room, gap, icon, spacing, 16);
        side_compact_icon(icon, cell, cross, side_paint_air(icon, cell, spacing), 12)
    }

    #[test]
    fn both_side_bars_share_one_pitch_and_the_chosen_size_flows_through() {
        // The main layout and the secondary slots both call `side_cell` with `bar_gap()` and the spacing
        // air, so equal rooms mean equal cells (and drawn icons) at every offered size — including the
        // reporter's crowded case: 30 buttons in 900 px at gap 4 used to squeeze the main bar to a 22 px
        // icon and the secondary to 24 px (#4066).
        for icon in [16, 20, 24, 28, 32] {
            for spacing in [4, 8, 14] {
                let cell = side_cell(30, 900, 4, icon, spacing, 16);
                assert!(cell >= 16, "icon {icon} spacing {spacing}: cell {cell}");
            }
        }
        assert_eq!(side_cell(30, 900, 4, 24, 8, 16), 26);
        assert_eq!(drawn(30, 900, 4, 24, 8, 48), 24);
        // the drawn size never shrinks when the chosen size grows, crowded or not:
        let sizes: Vec<i32> = [16, 20, 24, 28, 32].into_iter().map(|icon| drawn(30, 900, 4, icon, 8, 48)).collect();
        assert_eq!(sizes, [16, 20, 24, 26, 26]);
        assert!(sizes.windows(2).all(|w| w[0] <= w[1]), "{sizes:?}");
    }

    #[test]
    fn the_spacing_setting_moves_side_bar_cells_when_the_axis_allows() {
        // 10 buttons in 900 px: every spacing's pitch fits whole, so wider spacing means taller cells.
        let cells: Vec<i32> = [4, 8, 14].into_iter().map(|air| side_cell(10, 900, 4, 24, air, 16)).collect();
        assert_eq!(cells, [32, 40, 52]);
        // crowded, the axis caps the air instead: no spacing asks for more pitch than the axis affords.
        assert_eq!(side_air(24, 14, 900, 30, 4), 1);
        assert_eq!(side_air(24, 8, 900, 30, 4), 1);
        assert_eq!(side_air(32, 8, 900, 30, 4), 0);
        assert_eq!(side_air(24, 8, 0, 30, 4), 8); // no room known: the setting stands
    }

    #[test]
    fn a_titled_side_bar_draws_the_chosen_icon_size() {
        // gap 2 is `bar_gap()` for titled bars; the band is the titled bar's width minus its 6 px paddings.
        // Under Auto the old code capped titled icons at the labeled cap (20 px at 100%) whatever the bar
        // size said; now they follow the chosen size, bounded only by the row height and the band (#4066).
        assert_eq!(drawn(10, 900, 2, 24, 8, 208), 24);
        assert_eq!(drawn(10, 900, 2, 32, 8, 208), 32);
        // crowded titled rows shrink the drawn icon with the row, never past the band:
        assert_eq!(drawn(50, 900, 2, 24, 8, 208), 16);
        assert!(drawn(50, 900, 2, 32, 8, 208) <= 208);
    }

    #[test]
    fn a_side_icon_fits_its_cell_the_bar_and_a_floor() {
        assert_eq!(side_compact_icon(24, 28, 60, 2, 12), 24); // fits whole
        assert_eq!(side_compact_icon(24, 20, 60, 2, 12), 16); // squeezed cell: 20 - 2 * 2
        assert_eq!(side_compact_icon(24, 40, 20, 2, 12), 20); // the band itself: 20
        assert_eq!(side_compact_icon(24, 40, 100, 2, 12), 24);
        assert_eq!(side_compact_icon(24, 10, 60, 2, 12), 6); // below the floor: the cell wins, no overflow
        // degenerate rects: the result never exceeds the cell or the band affordances
        for (cell, cross) in [(0, 60), (60, 0), (0, 0), (-5, 60), (60, -5), (4, 4), (10, 8)] {
            let got = side_compact_icon(24, cell, cross, 2, 12);
            assert!(got <= cell.max(1) && got <= cross.max(1), "cell {cell} cross {cross}: {got}");
        }
        assert_eq!(side_compact_icon(24, 0, 0, 2, 12), 1);
        assert_eq!(side_paint_air(24, 40, 8), 8); // room to spare: the setting's air
        assert_eq!(side_paint_air(24, 28, 8), 2); // squeezed cell: air gives way first
        assert_eq!(side_paint_air(24, 20, 8), 0); // cell below the icon: no air left to give
    }
}
