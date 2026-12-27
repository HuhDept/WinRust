// The macOS style: one slim bar of Liquid Glass (liquid.rs) as wide as what is on it. Left to right: Start, a search
// pill, the apps (a soft tile behind the one in front, a dot under each running one), the tray and status
// icons, and the time and date on one line. No rim, no shadow. The app icons grow under the pointer (zoom.rs), the rest
// only lights a tile. App icons are scaled smoothly from hi-res sources by GDI+.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    ColorAdjustTypeDefault, ColorMatrix, ColorMatrixFlagsDefault, GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateImageAttributes, GdipCreatePath, GdipDeletePath, GdipDisposeImage,
    GdipDisposeImageAttributes, GdipDrawImageRectRect, GdipDrawLine, GdipFillPath, GdipSetImageAttributesColorMatrix, GdipSetInterpolationMode, GdipSetPixelOffsetMode, GdipSetSmoothingMode, GpBitmap, GpImage,
    GpImageAttributes, InterpolationModeHighQualityBicubic, PixelOffsetModeHighQuality,
};

mod anim;
mod corner;
mod draw;
mod folder;
pub(crate) mod group_drag;
pub(crate) mod groups;
mod icons;
mod labels;
mod right;
mod shapes;
mod status;
mod system;
pub(crate) mod zoom;

pub(crate) use anim::{bounce, release_unused, tick, under};
pub(crate) use corner::{corner_hide, corner_place, covered, fit_app, floats, is_desktop_class};
#[cfg(test)]
pub(crate) use corner::corner_wanted;
pub(crate) use draw::paint;
pub(crate) use folder::{SHOWN, tile as folder_tile};
pub(crate) use icons::{canvas, dock_icon, draw_icon, draw_icon_temp, draw_tray_icon, forget_icon, forget_icons, icon_pixels, forget_tray_icons};
pub(crate) use labels::{app_name, clock_line, label, real_name};
pub(crate) use right::right_group;
pub(crate) use shapes::{field, fill_round, glass_accent, glass_button, glass_card, glass_pill, hair, start_mark, wash};
pub(crate) use status::status;
#[cfg(test)]
pub(crate) use status::{status_layout, status_layout_devs};
pub(crate) use system::{dib, draw_avatar, power_with_update, radius, update_waits, user_name, welcome};

use anim::hop;
use labels::button_app;
use shapes::{argb, divider, magnifier, round_path, start_tiles, wash_of, windows_mark};

thread_local! {
    pub(super) static SEEN: RefCell<HashMap<isize, u64>> = RefCell::new(HashMap::new()); // when each dock icon first showed
}

/// 0..1 over 260 ms after an icon first appears on the dock: a new window's icon pops in instead of snapping into place.
/// With Windows' animation effects off it is there at its full size at once.
unsafe fn appear(key: isize) -> f32 {
    let now = now_ms();
    let t0 = SEEN.with_borrow_mut(|m| {
        if m.len() > 512 {
            m.clear(); // closed windows are never pruned one by one; a clear only replays the pop-in
        }
        *m.entry(key).or_insert(now)
    });
    if !winrust_common::motion::enabled() {
        return 1.0;
    }
    let t = now.saturating_sub(t0) as f32 / 260.0;
    if t >= 1.0 {
        return 1.0;
    }
    BUSY.set(true);
    ease(t)
}

fn size_step() -> i32 {
    [-4, 0, 6, -8][i18n::style::bar_size() as usize % 4]
}

/// The app icon and the dock's height in logical px: each has its own setting (Oxid settings, Dock); unset, the icon
/// size setting takes the icon from 30 to 38 px and the dock is 9 px more.
fn sizes() -> (f32, f32) {
    let g = i18n::style::glass_cfg();
    i18n::style::dock_sizes(g.icon, g.dock, (22 + size_step()) as f32 + 16.0 * i18n::style::icon_size() as f32 / 100.0)
}

/// The size of the side text and of the side symbols (1.0: 13 px and 16 px): they follow the dock's height.
pub(crate) fn side() -> (f32, f32) {
    if menubar::part() == menubar::Part::Group {
        return (1.0, 1.0); // the top bar has a height of its own
    }
    i18n::style::dock_side(sizes().1)
}

/// An app icon, px.
fn icon_rest() -> f32 {
    sizes().0 * crate::display_scale()
}

/// The bar's height: the icon and a little air, room for the line under a running app.
pub(crate) fn bar_height() -> i32 {
    (sizes().1 * crate::display_scale()).round() as i32
}

/// One app's cell.
pub(crate) fn cell() -> i32 {
    icon_rest().round() as i32 + sc(18)
}

/// The size app icons are loaded at elsewhere than on the dock (there: `dock_icon`).
pub(crate) fn icon_load_px() -> i32 {
    (icon_rest() * zoom::MOST).round() as i32 // as large as it gets under the pointer (zoom.rs): only ever scaled down
}

/// Start's cell: none on another monitor's dock that leaves Start out.
pub(crate) fn start_w() -> i32 { if second::hides().start { 0 } else { cell() } }

/// The air a divider stands in.
pub(crate) fn divider_room() -> i32 {
    sc(29)
}

/// The air between the pieces of the right group (tray, status, clock).
pub(crate) fn group_gap() -> i32 {
    sc(10)
}

pub(crate) fn pad() -> i32 {
    sc(12)
}

/// A small button of the bar (search as an icon, Task View).
fn small() -> i32 {
    sc(40)
}

/// Search: its left edge and width (width 0 when it is switched off), and whether it is the pill (else an icon).
pub(crate) fn search() -> (i32, i32, bool) {
    let x = pad() + start_w();
    match i18n::style::glass_cfg().search {
        _ if second::hides().search => (x, 0, false),
        1 => (x + sc(8), sc(190), true),
        2 => (x, small(), false),
        _ => (x, 0, false),
    }
}

/// The Task View button: its left edge and width (0 when it is switched off). It follows search.
pub(crate) fn taskview() -> (i32, i32) {
    let (sx, sw, pill) = search();
    (sx + sw + if pill { sc(6) } else { 0 }, if i18n::style::glass_cfg().taskview { small() } else { 0 })
}

/// Where the first app's cell starts: after Start, search, Task View and a divider.
pub(crate) fn apps_x0() -> i32 {
    let (tx, tw) = taskview();
    if tx + tw == pad() { pad() } else { tx + tw + divider_room() } // nothing before the apps: no divider either
}

/// The middle of search or Task View, along the bar (for their labels).
pub(crate) fn lead_cx(h: i32) -> i32 {
    let (x, w) = if h == SEARCH { let s = search(); (s.0, s.1) } else { taskview() };
    x + w / 2
}

thread_local! {
    static NOTES: Cell<usize> = const { Cell::new(0) }; // notifications that wait, as last counted
}

/// The notification bell's width: wider when it shows a number (0 when it is switched off).
pub(crate) fn bell_w() -> i32 {
    if !i18n::style::glass_cfg().bell || menubar::part() == menubar::Part::Dock { 0 } else if NOTES.get() > 0 { sc(50) } else { sc(34) }
}

/// The bell's left edge: it stands left of the clock.
pub(crate) fn bell_x(l: &Layout) -> i32 {
    l.clock.0 - menubar::speed::room(menubar::speed::Place::Clock) - group_gap() - bell_w()
}

/// Where the apps end (`n`: buttons on the bar, Start included).
fn apps_end(n: i32) -> i32 {
    if n > 1 { apps_x0() + (n - 1) * cell() } else { apps_x0() - divider_room() }
}

/// The width the bar wants: everything on it, and no more.
unsafe fn target_w() -> i32 {
    fitted_w(crate::barmon::width())
}

/// The same on a monitor `room` px wide, for the buttons in effect.
pub(crate) unsafe fn fitted_w(room: i32) -> i32 {
    let (big, l) = (100_000, layout(100_000));
    let w = apps_end(primary_n() as i32) + divider_room() + (big - l.apps.0);
    w.min(room - sc(16))
}

pub(crate) unsafe fn width() -> i32 {
    target_w()
}

/// The bar takes its new width when what is on it changed (asked for after the frame, not inside it).
pub(crate) unsafe fn follow_width(hwnd: HWND) {
    let mut cr: RECT = zeroed();
    GetClientRect(hwnd, &mut cr);
    if cr.right != target_w() {
        SetTimer(hwnd, 41, 1, None);
    }
}

pub(crate) unsafe fn width_step(hwnd: HWND) {
    KillTimer(hwnd, 41);
    let (x, w) = bar_x_w();
    SetWindowPos(hwnd, null_mut(), x, bar_y(), w, bar_h(), SWP_NOZORDER | SWP_NOACTIVATE);
    InvalidateRect(hwnd, null(), 0);
    corner_place(hwnd);
}
