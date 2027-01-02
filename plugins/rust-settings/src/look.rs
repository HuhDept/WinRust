//! Personalization: the WinRust look (a gallery of styles, own colours, the bar) over the files in %ProgramData%\WinRust
//! that every WinRust program reads. The bar creates most of them elevated; it lets users write them (topbar/src/shared.rs),
//! an older bar does not, and then a change is refused with a note.
use super::*;
use winrust_common::style::{self as st, ALL, AUTOHIDES, CORNERS, ICON_SIZES, OPACITIES, PALS, SIDES};

mod appearance;
pub(crate) mod caelestia;
pub(crate) mod colors;
pub(crate) mod transparency;
pub(crate) use appearance::{Appearance, appearance_rows, colors_locked};

/// The gallery: GALLERY_COLS cards a line, each line two rows tall.
pub(super) const GALLERY_COLS: usize = 4;
pub(super) const GALLERY_SLOTS: u8 = (ALL.len().div_ceil(GALLERY_COLS) * 2) as u8;
pub(super) const SWATCHES: usize = 8;
/// The looks offered for wintools: the bar's, or light / dark with Windows' apps.
pub(crate) const TOOLS_STYLES: [st::OwnStyle; 2] = [st::OwnStyle::Bar, st::OwnStyle::Windows];

pub(crate) fn write_denied_note() {
    note(tr!("rust_settings.this_setting_cannot_be_written_yet_updat").to_string());
}

fn aurora_switch() -> Option<bool> {
    st::atmos::current().is_none().then(glass::aurora_enabled)
}

fn terminal_switch() -> Option<bool> {
    Some(winrust_common::terminal::enabled())
}

/// The Aurora backdrop toggle, icon variant, corner and wintools theme rows on Personalization (`Op::Aurora`, `Op::Look(7..=10)`).
pub(super) fn personal_rows() -> Vec<Row> {
    fn row(label: &str, value: fn() -> String, id: u8) -> Row {
        Row::Cycle(label.into(), value, Op::Look(id))
    }
    vec![
        Row::Hint(
            Box::new(Row::Switch(
                tr!("rust_settings.aurora_background").into(),
                aurora_switch,
                Op::Aurora,
            )),
            tr!("rust_settings.turn_off_for_a_solid_background_from_you").into(),
        ),
        Row::Hint(
            Box::new(Row::Switch(
                tr!("rust_settings.winrust_look_in_terminal").into(),
                terminal_switch,
                Op::Terminal,
            )),
            tr!("rust_settings.windows_terminal_theme_colors_for_cmd_an").into(),
        ),
        rows::hinted(row(tr!("rust_settings.app_icons"), value::<7>, 7),
            tr!("rust_settings.icon_style_used_across_winrust_tools_and")),
        row(tr!("rust_settings.rust_explorer_icon"), value::<10>, 10),
        rows::hinted(row(tr!("rust_settings.corners"), value::<8>, 8),
            tr!("rust_settings.corner_rounding_for_the_taskbar_popups_a")),
        rows::hinted(row(tr!("rust_settings.theme_of_notepad_and_the_other_tools"), value::<9>, 9),
            tr!("rust_settings.match_the_winrust_bar_style_or_follow_wi")),
    ]
}

pub(super) fn topbar_hwnd() -> HWND {
    unsafe { FindWindowW(wide("topbar").as_ptr(), wide("topbar").as_ptr()) }
}

/// Core taskbar rows: shared %ProgramData%\WinRust settings (`Op::Look(0..=6)`) and opaque-on-maximized (`Op::BarFlag(109)`).
pub(super) fn topbar_core_rows() -> Vec<Row> {
    fn row(label: &str, value: fn() -> String, id: u8) -> Row {
        Row::Cycle(label.into(), value, Op::Look(id))
    }
    let hinted = |r: Row, h: &str| Row::Hint(Box::new(r), h.into());
    vec![
        Row::Header(tr!("rust_settings.taskbar_position").into()),
        Row::BarPosition(0),
        Row::BarPosition(1),
        Row::Header(tr!("rust_settings.appearance_behavior").into()),
        hinted(row(tr!("rust_settings.hide_the_bar_until_needed"), value::<1>, 1),
            tr!("rust_settings.under_windows_hides_the_bar_only_when_a")),
        row(tr!("rust_settings.bar_size"), value::<2>, 2),
        hinted(row(tr!("rust_settings.icon_size"), value::<3>, 3),
            tr!("rust_settings.scales_all_bar_icons_as_a_percentage")),
        row(tr!("rust_settings.bar_opacity"), value::<4>, 4),
        Row::Switch(st::click_through_label().into(), topbar_opts::flag_fn::<114>, Op::BarFlag(114)),
        hinted(Row::Switch(tr!("rust_settings.opaque_when_a_window_is_maximized").into(), topbar_opts::flag_fn::<109>, Op::BarFlag(109)), tr!("rust_settings.turns_the_bar_fully_opaque_while_a_windo")),
        hinted(Row::Switch(tr!("rust_settings.hide_the_line_before_the_tray").into(), topbar_opts::flag_fn::<110>, Op::BarFlag(110)), tr!("rust_settings.removes_the_thin_line_between_the_app_bu")),
        row(tr!("rust_settings.app_buttons"), value::<5>, 5),
        row(tr!("rust_settings.start_button"), value::<6>, 6),
    ]
}

fn value<const N: u8>() -> String {
    let (mut list, cur) = choices(N);
    cur.filter(|&i| i < list.len()).map(|i| list.swap_remove(i)).unwrap_or_default()
}

/// The values of bar setting `id` and the current one.
pub(super) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    let off = || tr!("rust_settings.off_2").to_string();
    let always = || tr!("rust_settings.always").to_string();
    let pct = |v: &[u8]| v.iter().map(|v| format!("{v} %")).collect::<Vec<_>>();
    match id {
        0 => (vec![
            tr!("rust_settings.bottom").into(),
            tr!("rust_settings.top").into(),
            tr!("rust_settings.left").into(),
            tr!("rust_settings.right").into(),
        ], SIDES.iter().position(|&s| s == if st::tiling_top() { st::Side::Top } else { st::side() })),
        1 => (vec![off(), tr!("rust_settings.under_windows").into(), always()], AUTOHIDES.iter().position(|&h| h == st::autohide_mode())),
        2 => (vec![
            tr!("rust_settings.very_small").into(),
            tr!("rust_settings.small").into(),
            tr!("rust_settings.normal").into(),
            tr!("rust_settings.large").into(),
        ], st::BAR_SIZES.iter().position(|&v| v == st::bar_size())),
        3 => (pct(&ICON_SIZES), ICON_SIZES.iter().position(|&v| v == st::icon_size())),
        4 => (pct(&OPACITIES), OPACITIES.iter().position(|&v| v == st::bar_opacity())),
        5 => (vec![tr!("rust_settings.centered").into(), tr!("rust_settings.left").into()], Some(st::align_left() as usize)),
        7 => (vec![
            tr!("rust_settings.a_glass").into(),
            tr!("rust_settings.b_tiles").into(),
            tr!("rust_settings.c_bevel").into(),
        ], Some(winrust_common::icons::variant() as usize)),
        10 => (vec![
            tr!("rust_settings.winrust").into(),
            tr!("rust_settings.blue_folder").into(),
            tr!("rust_settings.like_windows").into(),
        ], Some(winrust_common::icons::explorer_look() as usize)),
        8 => (vec![
            tr!("rust_settings.as_in_the_style").into(),
            tr!("rust_settings.rounded").into(),
            tr!("rust_settings.square").into(),
        ], CORNERS.iter().position(|&c| c == st::corners())),
        9 => (vec![
            tr!("rust_settings.same_as_the_bar").into(),
            tr!("rust_settings.like_windows_apps_light_or_dark").into(),
        ], TOOLS_STYLES.iter().position(|&s| s == st::tools_style())),
        _ => (vec![tr!("rust_settings.with_the_apps").into(), tr!("rust_settings.in_the_corner").into()], Some(st::start_left() as usize)),
    }
}

pub(super) fn choose(id: u8, i: usize) {
    let res = match id {
        0 => SIDES.get(i).copied().map_or(Ok(()), st::try_set_side),
        1 => AUTOHIDES.get(i).copied().map_or(Ok(()), st::try_set_autohide_mode),
        2 => st::BAR_SIZES.get(i).copied().map_or(Ok(()), st::try_set_bar_size),
        3 => ICON_SIZES.get(i).copied().map_or(Ok(()), st::try_set_icon_size),
        4 => OPACITIES.get(i).copied().map_or(Ok(()), st::try_set_bar_opacity),
        5 => st::try_set_align_left(i == 1),
        6 => st::try_set_start_left(i == 1),
        7 => winrust_common::icons::try_set_variant(i as u8),
        10 => winrust_common::icons::try_set_explorer_look(i as u8),
        8 => CORNERS.get(i).copied().map_or(Ok(()), st::try_set_corners),
        9 => TOOLS_STYLES.get(i).copied().map_or(Ok(()), st::try_set_tools_style),
        _ => return,
    };
    if res.is_err() {
        write_denied_note();
    } else {
        st::broadcast();
    }
}

/// The column of `n` under `x` in a band from `left` to `right`.
pub(super) fn column(x: i32, left: i32, right: i32, n: usize) -> Option<usize> {
    (x >= left && x < right).then(|| ((x - left) as i64 * n as i64 / (right - left) as i64) as usize)
}

// Keep the cards in the same row model as scrolling, search and hit testing.
// The first slot's presence is the only expansion state.
fn set_gallery(rows: &mut Vec<Row>, show: Option<bool>) -> Option<usize> {
    let i = rows.iter().position(|row| matches!(row, Row::Cycle(_, _, Op::Gallery)))?;
    let start = i + 1;
    let slots = rows[start..].iter().take_while(|r| matches!(r, Row::Styles(_))).count();
    let expand = show.unwrap_or(slots == 0);
    if expand && slots == 0 {
        rows.splice(start..start, (0..GALLERY_SLOTS).map(Row::Styles));
    } else if !expand && slots > 0 {
        rows.drain(start..start + slots);
    }
    Some(i)
}

pub(super) fn gallery(show: Option<bool>) {
    APP.with_borrow_mut(|a| {
        let Some(page) = a.pages.get_mut(a.page) else { return };
        let Some(i) = set_gallery(&mut page.rows, show) else { return };
        // A card can be selected after scrolling past the launcher. Keep the theme above it visible.
        a.scroll = a.scroll.min(i.saturating_sub(1) as i32 * ROW_H);
        (a.hover, a.keyed, a.found, a.armed) = (None, None, None, None);
    });
    fx::FX.with_borrow_mut(|f| f.jump());
}

/// A click on the gallery's row `slot`.
pub(super) fn pick_style(x: i32, left: i32, right: i32, slot: u8) {
    let card = column(x, left, right, GALLERY_COLS).map(|c| slot as usize / 2 * GALLERY_COLS + c);
    if let Some(&s) = card.and_then(|i| ALL.get(i)) {
        if st::try_set_style(s).is_err() {
            write_denied_note();
        } else {
            gallery(Some(false));
        }
    }
}

/// A click on a colour circle: Windows' colour dialog, starting at the colour shown.
pub(super) unsafe fn pick_color(hwnd: HWND, x: i32, left: i32, right: i32) {
    let Some(i) = column(x, left, right, SWATCHES) else { return };
    if appearance::colors_locked() { return; }
    if !st::is_writable("colors.txt") {
        write_denied_note();
        return;
    }
    if sys::pick_color(hwnd, shown()[i]).is_some_and(|c| st::try_set_custom_color(i, Some(c)).is_err()) {
        write_denied_note();
    }
}

pub(super) fn reset_colors() {
    if appearance::colors_locked() { return; }
    if st::try_reset_custom().is_err() {
        write_denied_note();
    }
}

fn shown() -> [u32; SWATCHES] {
    let p = st::pal();
    [p.bg, p.line, p.hover, p.active, p.accent, p.text, p.dim, st::icon_ink()]
}

pub(crate) fn color_name(i: usize) -> &'static str {
    match i {
        0 => tr!("rust_settings.background"),
        1 => tr!("rust_settings.lines"),
        2 => tr!("rust_settings.hover"),
        3 => tr!("rust_settings.pressed"),
        4 => tr!("rust_settings.accent"),
        5 => tr!("rust_settings.text"),
        6 => tr!("rust_settings.captions"),
        _ => tr!("rust_settings.icons"),
    }
}

/// One card of the gallery in `r`: a little screen in the style's own colours, its name under it, a ring around the current one.
pub(super) unsafe fn card(dc: HDC, ink: &mut Ink, r: RECT, i: usize, t: &Theme, dpi: i32) {
    let Some(&s) = ALL.get(i) else { return };
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let pal = if s == st::Style::Mac && st::mac_light() { &st::MAC_LIGHT } else { &PALS[i] };
    let corner = |v: i32| if s.square() { 0 } else { p(v) * 2 };
    let inset = |r: RECT, d: i32| RECT { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d };
    let view = RECT { left: r.left + p(8), top: r.top + p(8), right: r.right - p(8), bottom: r.top + p(76) };
    unsafe {
        if s == st::style() {
            draw::shape(dc, inset(view, -p(3)), t.accent, corner(11));
            draw::shape(dc, inset(view, -p(1)), t.card, corner(9));
        }
        draw::shape(dc, view, pal.bg, corner(8));
        let line = |top: i32, w: i32, h: i32, c: u32| draw::shape(dc, RECT { left: view.left + p(10), top: view.top + p(top), right: view.left + p(10) + w, bottom: view.top + p(top + h) }, c, corner(2));
        let w = view.right - view.left - p(20);
        line(10, w * 2 / 3, 6, pal.text);
        line(22, w / 2, 4, pal.dim);
        line(33, w, 8, pal.hover);
        // the bar at the bottom with its buttons
        let bar = RECT { left: view.left + p(5), top: view.bottom - p(17), right: view.right - p(5), bottom: view.bottom - p(5) };
        draw::shape(dc, bar, pal.active, corner(5));
        for (k, c) in [pal.accent, pal.text, pal.dim, pal.line].into_iter().enumerate() {
            let x = (bar.left + bar.right) / 2 - p(22) + p(12) * k as i32;
            draw::shape(dc, RECT { left: x, top: bar.top + p(3), right: x + p(7), bottom: bar.bottom - p(2) }, c, corner(3));
        }
        let name = RECT { left: r.left, top: view.bottom + p(4), right: r.right, bottom: r.bottom };
        ink.body(12.0, s.title(), name, if s == st::style() { t.fg } else { t.dim }, DT_CENTER);
    }
}

/// Paints `SWATCHES` colour circles with an accent ring around customized slots (`mine[i] != u32::MAX`).
pub(crate) unsafe fn paint_swatches(dc: HDC, ink: &mut Ink, r: RECT, t: &Theme, dpi: i32, colors: [u32; SWATCHES], mine: [u32; SWATCHES]) {
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let step = (r.right - r.left) / SWATCHES as i32;
    for (i, c) in colors.into_iter().enumerate() {
        let cx = r.left + step * i as i32 + step / 2;
        let dot = |d: i32| RECT { left: cx - p(d), top: r.top + p(36 - d), right: cx + p(d), bottom: r.top + p(36 + d) };
        unsafe {
            draw::shape(dc, dot(21), if mine[i] != u32::MAX { t.accent } else { t.sep }, p(42));
            draw::shape(dc, dot(19), t.card, p(38));
            draw::shape(dc, dot(16), c, p(32));
            ink.body(12.0, color_name(i), RECT { left: cx - step / 2, top: r.top + p(64), right: cx + step / 2, bottom: r.top + p(90) }, t.dim, DT_CENTER);
        }
    }
}

/// The colour circles, a ring around the user's own ones.
pub(super) unsafe fn swatches(dc: HDC, ink: &mut Ink, r: RECT, t: &Theme, dpi: i32) {
    let mine = st::custom_colors().filter(|_| st::atmos::current().is_none()).unwrap_or([u32::MAX; SWATCHES]);
    unsafe { paint_swatches(dc, ink, r, t, dpi, shown(), mine); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_starts_folded_opens_once_and_preserves_surrounding_controls() {
        let mut rows = appearance_rows();
        rows.push(Row::Swatches(0));
        rows.extend(personal_rows());
        let folded = rows.len();
        assert!(!rows.iter().any(|r| matches!(r, Row::Styles(_))));
        let at = set_gallery(&mut rows, None).unwrap();
        set_gallery(&mut rows, Some(true));
        assert_eq!(rows.len(), folded + GALLERY_SLOTS as usize);
        for slot in 0..GALLERY_SLOTS {
            assert!(matches!(rows[at + 1 + slot as usize], Row::Styles(i) if i == slot));
        }
        set_gallery(&mut rows, None);
        set_gallery(&mut rows, Some(false));
        assert_eq!(rows.len(), folded);
        assert!(matches!(rows[at - 1], Row::Cycle(_, _, Op::Appearance(Appearance::Theme))));
        assert!(matches!(rows[at + 1], Row::Switch(_, _, Op::Appearance(Appearance::Landscape))));
        assert!(rows.iter().any(|r| matches!(r, Row::Swatches(0))));
        assert!(rows.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::Look(7))))));
    }

    #[test]
    fn columns_and_gallery() {
        assert_eq!(column(0, 0, 400, 4), Some(0));
        assert_eq!(column(399, 0, 400, 4), Some(3));
        assert_eq!(column(400, 0, 400, 4), None);
        assert!(GALLERY_SLOTS as usize / 2 * GALLERY_COLS >= ALL.len());
        const { assert!(PALS.len() == ALL.len()) };
        assert_eq!(choices(9).0.len(), TOOLS_STYLES.len());
    }

    #[test]
    fn personal_rows_includes_aurora_switch() {
        let rows = personal_rows();
        assert!(rows.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::Aurora)))));
        assert!(rows.iter().any(|r| find::label(r) == Some("Фон «Аврора»")));
    }
}
