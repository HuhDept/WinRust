use super::*;

pub(crate) const SEARCH_GLYPH: &str = "\u{E721}";

/// Draws the power buttons; `cell(start, len)` is the button's rectangle along the bar.
pub(crate) unsafe fn paint_power(dc: HDC, l: &Layout, hot: i32, f_glyph: HFONT, cell: impl Fn(i32, i32) -> RECT) {
    let bp = i18n::style::bar_pal();
    let ink = i18n::style::bar_icon_ink();
    // Power buttons belong to the taskbar's tray end, not to app buttons: their icons follow the tray icon size.
    let tray_px = if mac_dock() || caelestia_bar() { None } else {
        Some(crate::tray_grid::glyph_px_for_dpi(display_scale(), crate::tray_grid::metrics().icon))
    };
    for (i, &k) in power_keys().iter().enumerate() {
        let rc = cell(l.power.0 + i as i32 * sc(32), sc(32));
        if liquid_bar() {
            // the Oxid bar is glass: a solid pill hides the blur, so use the same soft hover wash as the other dock buttons (#1074)
            let lit = hv(k, hot == k) * 0.1 + press_t(k) * 0.07;
            crate::mac::wash(dc, rc, lit, sc(8));
        } else {
            // No resting pill: every other bar button stays clear at rest, so translucent bars never show an opaque backdrop or dark AA corners (#2637).
            glow(dc, k, hot == k, rc, bp.bg, mix(bp.hover, bp.accent, 0.35), sc(8));
        }
        if caelestia_bar() {
            let shape = if k == KEYB { crate::paint::symbols::KEYBOARD } else { crate::paint::symbols::POWER_SETTINGS_NEW };
            crate::paint::symbol(dc, (rc.left + rc.right) / 2, (rc.top + rc.bottom) / 2, crate::paint::symbol_px(), shape, if k == KEYB { crate::paint::secondary() } else { mix(BAD, bp.text, 0.25) });
            continue;
        }
        let glyph = match k { POW_R => "\u{E777}", POW_S => "\u{E7E8}", POW_H => hibernate_glyph(), _ => "\u{E765}" };
        let glyph_px = tray_px.map(|px| power_glyph_px(k, px));
        if !mac_dock()
            && let Some(side) = glyph_px
            && crate::tray_grid::ink_glyph_sized(dc, glyph, rc, side, side, ink).is_some()
        {
            continue;
        }
        let font = if mac_dock() { f_glyph } else { glyph_px.map_or(f_glyph, |px| symbol_font(px, f_glyph)) };
        SelectObject(dc, font);
        text(dc, glyph, rc, ink, DT_CENTER);
    }
    SelectObject(dc, f_glyph);
}

/// Optical mask size for a power glyph, in pixels, for a tray icon size of `px`. The Segoe Fluent power ring
/// (U+E7E8) is 15/16 of its em box; the restart and hibernate rings fill their box. Scaling those two to 15/16
/// keeps all three rings the same diameter as the surrounding tray icons.
fn power_glyph_px(key: i32, px: i32) -> i32 {
    if matches!(key, POW_R | POW_H) { (px * 15 + 8) / 16 } else { px }
}

/// The tools in the Win7 dropdown, in order: the ones switched on in the settings (Search, Task View, Recycle Bin, gear).
pub(crate) fn tools_keys() -> Vec<i32> {
    let mut v = Vec::new();
    if crate::search_state().0 { v.push(SEARCH); }
    if crate::taskview_shown() { v.push(TASKVIEW); }
    if opt(Opt::RecycleBin) != 0 { v.push(TRASH); }
    if opt(Opt::NoGear) == 0 && i18n::style::user_overrides().gear_on_bar != Some(false) { v.push(GEAR); }
    v
}

/// Pure helper: slots on the leading side of the app row for a given `ToolsPlacement`.
pub(crate) fn lead_keys_for(
    placement: i18n::style::ToolsPlacement,
    search: usize,
    taskview: bool,
    trash: bool,
    has_win7_tools: bool,
) -> &'static [i32] {
    use i18n::style::ToolsPlacement;
    match placement {
        ToolsPlacement::Win7Dropdown => if has_win7_tools { &[TOOLS] } else { &[] },
        ToolsPlacement::DockMinimal | ToolsPlacement::RightBeforeTray => &[],
        ToolsPlacement::LeftLead | ToolsPlacement::CaelestiaVertical => lead_row(search, taskview, trash),
    }
}

/// Pure helper: slots placed on the right side right before the tray for a given `ToolsPlacement`.
pub(crate) fn right_tool_keys_for(
    placement: i18n::style::ToolsPlacement,
    search: usize,
    taskview: bool,
    trash: bool,
) -> &'static [i32] {
    match placement {
        i18n::style::ToolsPlacement::RightBeforeTray => lead_row(search, taskview, trash),
        _ => &[],
    }
}

/// The buttons that share the row with Start and the apps, without the hidden ones (#277).
pub(crate) fn lead_keys() -> &'static [i32] {
    lead_keys_for(i18n::style::resolved_bar().tools_placement, search_slots(), taskview_shown(), opt(Opt::RecycleBin) != 0, !tools_keys().is_empty())
}

/// The tool buttons placed on the right side before the tray (`ToolsPlacement::RightBeforeTray`).
pub(crate) fn right_tool_keys() -> &'static [i32] {
    right_tool_keys_for(i18n::style::resolved_bar().tools_placement, search_slots(), taskview_shown(), opt(Opt::RecycleBin) != 0)
}

/// Pure helper: how many slots Search takes on the bar (`0` hidden, `1` icon, `4` wide pill on horizontal bars).
pub(crate) fn search_slots_for(shown: bool, wide_pill: bool, vertical: bool) -> usize {
    if !shown {
        0
    } else if wide_pill && !vertical {
        4
    } else {
        1
    }
}

/// The slots Search takes in a row of buttons: the wide field takes four (#228).
pub(crate) fn search_slots() -> usize {
    let (shown, wide) = search_state();
    search_slots_for(shown, wide, vert())
}

fn lead_row(search: usize, taskview: bool, trash: bool) -> &'static [i32] {
    const ALL: [i32; 6] = [SEARCH, SEARCH, SEARCH, SEARCH, TASKVIEW, TRASH];
    match (taskview, trash) {
        (true, true) => &ALL[4 - search..],
        (true, false) => &ALL[4 - search..5],
        (false, false) => &ALL[..search],
        (false, true) => [&[TRASH][..], &[SEARCH, TRASH], &[], &[], &[SEARCH, SEARCH, SEARCH, SEARCH, TRASH]][search],
    }
}

/// The gear, compressed buttons and power group can have three different slot sizes.
/// Each caller restores the original font before the next lookup.
unsafe fn navigation_font(cell: RECT, fallback: HFONT) -> HFONT {
    let Some(px) = crate::paint::glyph_px(cell) else { return fallback };
    symbol_font(px, fallback)
}

/// The icon font at `px` device pixels, or `fallback`.
unsafe fn symbol_font(px: i32, fallback: HFONT) -> HFONT {
    thread_local! {
        static NAV_FONTS: Cell<[(u64, HFONT); 4]> = const { Cell::new([(0, null_mut()); 4]) };
    }
    let face = winrust_common::style::icon_face();
    let key = key_of((px, face));
    let cache = NAV_FONTS.get();
    if let Some((_, font)) = cache.iter().find(|(k, _)| *k == key) { return *font; }
    let font = CreateFontW(-px, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr());
    if font.is_null() { return fallback; }
    let [first, second, third, (_, old)] = cache;
    NAV_FONTS.set([(key, font), first, second, third]);
    if !old.is_null() { DeleteObject(old); }
    font
}

/// The `glyph` of a one-slot button in `cell`, over its highlight.
pub(crate) unsafe fn lead_icon(dc: HDC, glyph: &str, cell: RECT, hot: bool, f_glyph: HFONT, scale: f32) {
    let bp = i18n::style::bar_pal();
    let ink = i18n::style::bar_icon_ink();
    if caelestia_bar() {
        use crate::paint::symbols;
        let shape = match glyph {
            "\u{E713}" => symbols::SETTINGS,
            SEARCH_GLYPH => symbols::SEARCH,
            "\u{E7C4}" => symbols::SELECT_WINDOW,
            _ => symbols::DELETE,
        };
        let col = if hot { bp.text } else { mix(bp.dim, bp.text, 0.5) };
        crate::paint::symbol(dc, (cell.left + cell.right) / 2, (cell.top + cell.bottom) / 2, crate::paint::symbol_px(), shape, col);
        return;
    }
    SelectObject(dc, navigation_font(cell, f_glyph));
    text_scaled(dc, glyph, cell, if hot { ink } else { mix(bp.dim, ink, 0.5) }, DT_CENTER, scale);
    SelectObject(dc, f_glyph);
}

/// The wide search field in `rc`, over its highlight: the glass, then what is typed into Start or the field's name (#228).
pub(crate) unsafe fn search_field(dc: HDC, rc: RECT, f_glyph: HFONT) {
    let bp = i18n::style::bar_pal();
    let glass = RECT { right: rc.left + sc(36), ..rc };
    SelectObject(dc, navigation_font(glass, f_glyph));
    text(dc, SEARCH_GLYPH, glass, bp.dim, DT_CENTER);
    SelectObject(dc, bar_fonts()[0]);
    let at = RECT { left: rc.left + sc(38), right: rc.right - sc(8), ..rc };
    match fly::typed().filter(|q| !q.is_empty()) {
        Some(q) => text(dc, &pill_text(&q), at, bp.text, DT_LEFT),
        None => text(dc, tr!("topbar.search_3"), at, bp.dim, DT_LEFT),
    }
    SelectObject(dc, f_glyph);
}

/// The gear, Search, Task View and Recycle Bin; `cell(start, len)` is a button's rectangle along the bar.
pub(crate) unsafe fn paint_lead(dc: HDC, l: &Layout, hot: i32, f_glyph: HFONT, cell: impl Fn(i32, i32) -> RECT) {
    let bp = i18n::style::bar_pal();
    let ink_base = i18n::style::bar_icon_ink();
    let all = [
        (GEAR, gear_on_bar().then_some(l.gear_x), sc(GEAR_X.1), "\u{E713}"),
        (SEARCH, l.lead_pos(SEARCH), l.bw, SEARCH_GLYPH),
        (TASKVIEW, l.lead_pos(TASKVIEW), l.bw, "\u{E7C4}"),
        (TRASH, l.lead_pos(TRASH), l.bw, "\u{E74D}"),
    ];
    if let Some(at) = l.lead_pos(TOOLS) {
        // Windows 7 tools dropdown: one chevron next to Start, turned over while its strip is open.
        let rc = cell(at, l.bw);
        let open = fly::is_open(fly::Kind::Tools);
        glow(dc, TOOLS, hot == TOOLS || open, rc, mix(bp.bg, bp.hover, 0.5), bp.hover, sc(8));
        let turn = hv(900_001, open);
        let deg = if at_top() { 180.0 } else { 0.0 } + 180.0 * turn;
        let ink = mix(mix(bp.dim, ink_base, 0.6), bp.accent, turn);
        chevron(dc, (rc.left + rc.right) / 2, (rc.top + rc.bottom) / 2, icon_sc(5), deg, ink);
        SelectObject(dc, f_glyph);
    }
    for (k, at, len, glyph) in all {
        if let Some(at) = at {
            let slots = lead_keys().iter().filter(|&&x| x == k).count() as i32;
            if slots > 1 {
                let rc = cell(at, slots * (l.bw + l.gap) - l.gap);
                glow(dc, k, hot == k, rc, mix(bp.bg, bp.hover, 0.7), bp.hover, sc(16));
                search_field(dc, rc, f_glyph);
                continue;
            }
            let rc = cell(at, len);
            glow(dc, k, hot == k, rc, bp.bg, bp.hover, sc(8));
            let (scale, _) = icon_scale(k, hot == k);
            lead_icon(dc, glyph, rc, hot == k, f_glyph, scale);
        } else if let Some((rat, rlen)) = l.right_tool_pos(k) {
            let slots = right_tool_keys().iter().filter(|&&x| x == k).count() as i32;
            let rc = cell(rat, rlen);
            if slots > 1 {
                glow(dc, k, hot == k, rc, mix(bp.bg, bp.hover, 0.7), bp.hover, sc(16));
                search_field(dc, rc, f_glyph);
            } else {
                glow(dc, k, hot == k, rc, bp.bg, bp.hover, sc(8));
                let (scale, _) = icon_scale(k, hot == k);
                lead_icon(dc, glyph, rc, hot == k, f_glyph, scale);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_glyph_is_optically_smaller_than_the_power_glyph() {
        assert_eq!(power_glyph_px(POW_R, 22), 21);
        assert_eq!(power_glyph_px(POW_H, 22), 21);
        assert_eq!(power_glyph_px(POW_S, 22), 22);
        assert_eq!(power_glyph_px(KEYB, 22), 22);
        assert_eq!(power_glyph_px(POW_R, 16), 15);
        assert_eq!(power_glyph_px(POW_R, 24), 23);
    }
}
