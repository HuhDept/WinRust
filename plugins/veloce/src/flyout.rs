//! Flyouts: which pill opens which, where the window goes, and what it shows, as `Scene`s. Pure, tested.
//! The window itself is `popup.rs` (Windows only).

use crate::calendar;
use crate::config::ModuleKind;
use crate::layout::Bounds;
use crate::scene::{Action, Align, Font, Item, Paint, Scene, Weight, inset_stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlyoutKind {
    Calendar,
    System,
    Launcher,
    /// The tray icons that do not fit on the bar.
    TrayOverflow,
    /// Radios, volume, brightness, Wi-Fi networks.
    Quick,
    /// The notifications Windows keeps.
    Notifications,
    /// Clipboard history (Win+V); no pill opens it.
    Clips,
}

/// The flyout a module's pill opens, if any.
pub fn for_module(kind: ModuleKind) -> Option<FlyoutKind> {
    match kind {
        ModuleKind::Clock | ModuleKind::Date => Some(FlyoutKind::Calendar),
        ModuleKind::Cpu | ModuleKind::Memory => Some(FlyoutKind::System),
        ModuleKind::Launcher => Some(FlyoutKind::Launcher),
        ModuleKind::Tray => Some(FlyoutKind::TrayOverflow),
        ModuleKind::Notifications => Some(FlyoutKind::Notifications),
        ModuleKind::Network | ModuleKind::Volume | ModuleKind::Battery | ModuleKind::Status => Some(FlyoutKind::Quick),
    }
}

/// Top-left of a `w` x `h` flyout: `gap` below the anchor pill, centred on it, kept `gap` inside the monitor.
/// All in screen pixels.
pub fn place(anchor: Bounds, w: f32, h: f32, monitor: Bounds, gap: f32) -> (f32, f32) {
    let lo = monitor.x + gap;
    let hi = (monitor.right() - gap - w).max(lo);
    let x = (anchor.x + anchor.w / 2.0 - w / 2.0).clamp(lo, hi);
    let y = (anchor.bottom() + gap).min((monitor.bottom() - gap - h).max(monitor.y));
    (x.round(), y.round())
}

/// Sizes for the current DPI, and the corner radius of the flyout's surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub scale: f32,
    pub font_px: f32,
    pub radius: f32,
    pub border_px: f32,
}

/// The surface every flyout stands on.
pub(crate) fn frame(s: &mut Scene, m: &Metrics) {
    let all = Bounds { x: 0.0, y: 0.0, w: s.width, h: s.height };
    s.items.push(Item::Fill { bounds: all, radius: m.radius, paint: Paint::Panel, alpha: 1.0 });
    if m.border_px > 0.0 {
        let (b, r) = inset_stroke(all, m.radius, m.border_px);
        s.items.push(Item::Stroke { bounds: b, radius: r, paint: Paint::Border, width: m.border_px });
    }
}

pub(crate) fn text(bounds: Bounds, t: &str, size_px: f32, weight: Weight, align: Align, paint: Paint) -> Item {
    Item::Text { bounds, text: t.to_string(), font: Font::Ui, size_px, weight, align, paint }
}

/// What the calendar shows; names come from the user's locale (Windows side).
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarView {
    pub year: i32,
    pub month: u32,
    pub today: (i32, u32, u32),
    /// 0 = Monday .. 6 = Sunday.
    pub first_weekday: u32,
    /// "December 2026"
    pub title: String,
    /// Short weekday names, Monday first.
    pub weekday_names: [String; 7],
}

pub fn calendar_scene(v: &CalendarView, m: &Metrics, hover: Option<Action>) -> Scene {
    let s = m.scale;
    let pad = (12.0 * s).round();
    let cell = (36.0 * s).round();
    let header = (36.0 * s).round();
    let week_row = (26.0 * s).round();
    let mut sc = Scene {
        width: 2.0 * pad + 7.0 * cell,
        height: 2.0 * pad + header + week_row + 6.0 * cell,
        ..Default::default()
    };
    frame(&mut sc, m);

    // Header: the month (a click goes back to this month), then ‹ ›.
    let title = Bounds { x: pad, y: pad, w: 5.0 * cell, h: header };
    let prev = Bounds { x: pad + 5.0 * cell, y: pad, w: cell, h: header };
    let next = Bounds { x: pad + 6.0 * cell, y: pad, w: cell, h: header };
    for (b, a) in [(title, Action::ThisMonth), (prev, Action::PrevMonth), (next, Action::NextMonth)] {
        if hover == Some(a) {
            sc.items.push(Item::Fill { bounds: b, radius: m.radius / 2.0, paint: Paint::Hover, alpha: 1.0 });
        }
        sc.hits.push((b, a));
    }
    let title_text = Bounds { x: title.x + (8.0 * s).round(), w: title.w - (8.0 * s).round(), ..title };
    sc.items.push(text(title_text, &v.title, m.font_px * 1.15, Weight::Bold, Align::Start, Paint::Primary));
    sc.items.push(text(prev, "‹", m.font_px * 1.4, Weight::Regular, Align::Center, Paint::Primary));
    sc.items.push(text(next, "›", m.font_px * 1.4, Weight::Regular, Align::Center, Paint::Primary));

    // Weekday names in the locale's order.
    let y = pad + header;
    for col in 0..7u32 {
        let name = &v.weekday_names[((v.first_weekday + col) % 7) as usize];
        let b = Bounds { x: pad + col as f32 * cell, y, w: cell, h: week_row };
        sc.items.push(text(b, name, m.font_px * 0.85, Weight::Regular, Align::Center, Paint::Muted));
    }

    // Six weeks of days.
    let y = y + week_row;
    let grid = calendar::month_grid(v.year, v.month, v.first_weekday);
    for (i, c) in grid.iter().enumerate() {
        let b = Bounds { x: pad + (i % 7) as f32 * cell, y: y + (i / 7) as f32 * cell, w: cell, h: cell };
        let today = (c.year, c.month, c.day) == v.today;
        let paint = if today {
            let r = (cell * 0.4).round();
            sc.items.push(Item::Circle { cx: b.x + cell / 2.0, cy: b.y + cell / 2.0, r, paint: Paint::Accent });
            Paint::OnAccent
        } else if c.in_month {
            Paint::Primary
        } else {
            Paint::Muted
        };
        let weight = if today { Weight::Bold } else { Weight::Regular };
        sc.items.push(text(b, &c.day.to_string(), m.font_px, weight, Align::Center, paint));
    }
    sc
}

/// What the launcher shows. Texts come translated from the Windows side; `query_width` is the measured width of
/// the query, for the caret.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LauncherView {
    pub query: String,
    pub query_width: f32,
    /// Shown in the empty search box.
    pub placeholder: String,
    /// App names, best first.
    pub rows: Vec<String>,
    /// Each row's icon in the renderer's picture cache; 0 (or missing) draws the row's glyph instead.
    pub images: Vec<u64>,
    /// Each row's glyph when it has no icon (a command's); missing or `None`: the app glyph.
    pub glyphs: Vec<Option<char>>,
    pub selected: usize,
    /// Shown instead of rows when there are none ("No apps found", "Loading apps…").
    pub empty: String,
    /// All apps as a grid of icons (after "Show all apps") instead of the list.
    pub grid: bool,
    /// The app index of `rows[0]` (the grid shows a window of the results); `selected` and hits count from 0.
    pub first: usize,
    /// How many results there are in all, for the grid's scroll bar.
    pub total: usize,
    /// The footer's text: "Show all apps" or "Show less".
    pub toggle_label: String,
}

/// Search glyph of the icon font.
const SEARCH_GLYPH: &str = "\u{E721}";
/// App glyph of the icon font, before each row.
const APP_GLYPH: &str = "\u{ECAA}";

/// Side of an app icon in the launcher's rows.
pub fn launcher_icon_px(scale: f32) -> f32 {
    (20.0 * scale).round()
}

/// `launcher_scene`'s `hover` for its footer ("Show all apps" / "Show less").
pub const TOGGLE_HOVER: usize = usize::MAX;

/// Side of an app icon in the "all apps" grid.
pub fn grid_icon_px(scale: f32) -> f32 {
    (32.0 * scale).round()
}

const CHEVRON_DOWN: &str = "\u{E70D}";
const CHEVRON_UP: &str = "\u{E70E}";

/// A search box over `crate::launcher::MAX_ROWS` rows. The height does not change with the number of results, so the
/// window does not jump while typing. `hover` is the row under the pointer.
pub fn launcher_scene(v: &LauncherView, m: &Metrics, hover: Option<usize>) -> Scene {
    let s = m.scale;
    let pad = (10.0 * s).round();
    let width = (380.0 * s).round();
    let field_h = (38.0 * s).round();
    let row_h = (34.0 * s).round();
    let gap = (8.0 * s).round();
    let inner = width - 2.0 * pad;
    let rows_n = crate::launcher::MAX_ROWS as f32;
    let cell_w = (inner / crate::launcher::GRID_COLS as f32).floor();
    let cell_h = (84.0 * s).round();
    let body_h = if v.grid { crate::launcher::GRID_ROWS as f32 * cell_h } else { rows_n * row_h };
    let mut sc = Scene { width, height: 2.0 * pad + field_h + gap + body_h + gap + row_h, ..Default::default() };
    frame(&mut sc, m);

    // Search field: glyph, query or placeholder, caret.
    let field = Bounds { x: pad, y: pad, w: inner, h: field_h };
    let r = (m.radius * 0.75).round();
    sc.items.push(Item::Fill { bounds: field, radius: r, paint: Paint::Hover, alpha: 1.0 });
    let icon_w = (field_h * 0.8).round();
    let icon = Bounds { x: field.x + (6.0 * s).round(), y: field.y, w: icon_w, h: field_h };
    sc.items.push(Item::Text {
        bounds: icon,
        text: SEARCH_GLYPH.to_string(),
        font: Font::Icons,
        size_px: m.font_px,
        weight: Weight::Regular,
        align: Align::Center,
        paint: Paint::Muted,
    });
    let tx = icon.right() + (4.0 * s).round();
    let text_b = Bounds { x: tx, y: field.y, w: field.right() - tx - pad, h: field_h };
    if v.query.is_empty() {
        sc.items.push(text(text_b, &v.placeholder, m.font_px, Weight::Regular, Align::Start, Paint::Muted));
    } else {
        sc.items.push(text(text_b, &v.query, m.font_px, Weight::Regular, Align::Start, Paint::Primary));
    }
    let caret_h = (m.font_px * 1.3).round();
    let caret = Bounds {
        x: (tx + v.query_width).min(text_b.right()).round(),
        y: (field.y + (field_h - caret_h) / 2.0).round(),
        w: s.round().max(1.0),
        h: caret_h,
    };
    sc.items.push(Item::Fill { bounds: caret, radius: 0.0, paint: Paint::Accent, alpha: 1.0 });

    // Rows, or the grid.
    let top = field.bottom() + gap;
    if v.rows.is_empty() {
        let b = Bounds { x: pad, y: top, w: inner, h: row_h };
        sc.items.push(text(b, &v.empty, m.font_px, Weight::Regular, Align::Center, Paint::Muted));
    }
    let image_or_glyph = |sc: &mut Scene, k: usize, cell: Bounds, size: f32, selected: bool| match v.images.get(k).copied().filter(|&i| i != 0) {
        Some(image) => {
            let bounds = Bounds { x: (cell.x + (cell.w - size) / 2.0).round(), y: (cell.y + (cell.h - size) / 2.0).round(), w: size, h: size };
            sc.items.push(Item::Image { bounds, image });
        }
        None => sc.items.push(Item::Text {
            bounds: cell,
            text: v.glyphs.get(k).copied().flatten().map_or_else(|| APP_GLYPH.to_string(), |g| g.to_string()),
            font: Font::Icons,
            size_px: if size > launcher_icon_px(s) { (m.font_px * 1.8).round() } else { m.font_px },
            weight: Weight::Regular,
            align: Align::Center,
            paint: if selected { Paint::Accent } else { Paint::Muted },
        }),
    };
    if v.grid {
        let cols = crate::launcher::GRID_COLS;
        let size = grid_icon_px(s);
        let small = (m.font_px * 0.85).round();
        for (k, name) in v.rows.iter().take(cols * crate::launcher::GRID_ROWS).enumerate() {
            let i = v.first + k;
            let b = Bounds { x: pad + (k % cols) as f32 * cell_w, y: top + (k / cols) as f32 * cell_h, w: cell_w, h: cell_h };
            if i == v.selected {
                sc.items.push(Item::Fill { bounds: b, radius: r, paint: Paint::Active, alpha: 1.0 });
            } else if hover == Some(i) {
                sc.items.push(Item::Fill { bounds: b, radius: r, paint: Paint::Hover, alpha: 1.0 });
            }
            let icon = Bounds { x: b.x, y: b.y + (10.0 * s).round(), w: b.w, h: size };
            image_or_glyph(&mut sc, k, icon, size, i == v.selected);
            let nb = Bounds { x: b.x + (4.0 * s).round(), y: icon.bottom() + (6.0 * s).round(), w: b.w - (8.0 * s).round(), h: (small * 1.6).round() };
            sc.items.push(text(nb, name, small, Weight::Regular, Align::Center, Paint::Primary));
            sc.hits.push((b, Action::Launch(i)));
        }
        // A scroll bar when not every row fits.
        let rows_all = v.total.div_ceil(cols);
        if rows_all > crate::launcher::GRID_ROWS {
            let track_h = body_h;
            let h = (track_h * crate::launcher::GRID_ROWS as f32 / rows_all as f32).round().max(12.0 * s);
            let first_row = v.first / cols;
            let max = rows_all - crate::launcher::GRID_ROWS;
            let y = top + ((track_h - h) * first_row.min(max) as f32 / max as f32).round();
            let w = (3.0 * s).round().max(2.0);
            sc.items.push(Item::Fill { bounds: Bounds { x: width - pad / 2.0 - w / 2.0, y, w, h }, radius: w / 2.0, paint: Paint::Muted, alpha: 1.0 });
        }
    } else {
        for (i, name) in v.rows.iter().take(crate::launcher::MAX_ROWS).enumerate() {
            let b = Bounds { x: pad, y: top + i as f32 * row_h, w: inner, h: row_h };
            if i == v.selected {
                sc.items.push(Item::Fill { bounds: b, radius: r, paint: Paint::Active, alpha: 1.0 });
            } else if hover == Some(i) {
                sc.items.push(Item::Fill { bounds: b, radius: r, paint: Paint::Hover, alpha: 1.0 });
            }
            let glyph = Bounds { x: b.x + (4.0 * s).round(), y: b.y, w: icon_w, h: row_h };
            image_or_glyph(&mut sc, i, glyph, launcher_icon_px(s), i == v.selected);
            let nb = Bounds { x: glyph.right() + (4.0 * s).round(), w: b.right() - glyph.right() - pad, ..b };
            sc.items.push(text(nb, name, m.font_px, Weight::Regular, Align::Start, Paint::Primary));
            sc.hits.push((b, Action::Launch(i)));
        }
    }

    // Footer: "Show all apps" / "Show less".
    let fb = Bounds { x: pad, y: top + body_h + gap, w: inner, h: row_h };
    if hover == Some(TOGGLE_HOVER) {
        sc.items.push(Item::Fill { bounds: fb, radius: r, paint: Paint::Hover, alpha: 1.0 });
    }
    let glyph_w = (m.font_px * 2.0).round();
    sc.items.push(text(Bounds { x: fb.x + glyph_w, w: fb.w - 2.0 * glyph_w, ..fb }, &v.toggle_label, (m.font_px * 0.9).round(), Weight::Regular,
        Align::Center, Paint::Accent));
    sc.items.push(Item::Text {
        bounds: Bounds { x: fb.right() - glyph_w, w: glyph_w, ..fb },
        text: if v.grid { CHEVRON_UP } else { CHEVRON_DOWN }.to_string(),
        font: Font::Icons,
        size_px: (m.font_px * 0.8).round(),
        weight: Weight::Regular,
        align: Align::Center,
        paint: Paint::Accent,
    });
    sc.hits.push((fb, Action::ToggleGrid));
    sc
}

/// The tray icons behind "+N": a grid of up to six columns. `hover` is the icon under the pointer.
pub fn tray_scene(images: &[u64], m: &Metrics, hover: Option<usize>) -> Scene {
    let s = m.scale;
    let pad = (8.0 * s).round();
    let cell = (36.0 * s).round();
    let n = images.len().max(1);
    let cols = n.min(6);
    let rows = n.div_ceil(cols);
    let mut sc = Scene { width: 2.0 * pad + cols as f32 * cell, height: 2.0 * pad + rows as f32 * cell, ..Default::default() };
    frame(&mut sc, m);
    let size = crate::bar::image_size(s).0;
    let r = (m.radius * 0.5).round();
    for (i, &image) in images.iter().enumerate() {
        let b = Bounds { x: pad + (i % cols) as f32 * cell, y: pad + (i / cols) as f32 * cell, w: cell, h: cell };
        if hover == Some(i) {
            sc.items.push(Item::Fill { bounds: b, radius: r, paint: Paint::Hover, alpha: 1.0 });
        }
        if image != 0 {
            let ib = Bounds { x: (b.x + (cell - size) / 2.0).round(), y: (b.y + (cell - size) / 2.0).round(), w: size, h: size };
            sc.items.push(Item::Image { bounds: ib, image });
        }
        sc.hits.push((b, Action::TrayIcon(i)));
    }
    sc
}

/// The tooltip's picture: a surface box with a hairline border and the text in the middle.
pub fn tip_scene(text: &str, text_w: f32, font_px: f32, scale: f32, radius: f32, border: f32) -> Scene {
    let pad = (10.0 * scale).round();
    let width = (text_w + 2.0 * pad).ceil();
    let height = (font_px * 2.0).round();
    let all = Bounds { x: 0.0, y: 0.0, w: width, h: height };
    let mut s = Scene { width, height, ..Default::default() };
    s.items.push(Item::Fill { bounds: all, radius, paint: Paint::Panel, alpha: 1.0 });
    if border > 0.0 {
        let (b, r) = inset_stroke(all, radius, border);
        s.items.push(Item::Stroke { bounds: b, radius: r, paint: Paint::Border, width: border });
    }
    s.items.push(Item::Text {
        bounds: Bounds { x: pad, y: 0.0, w: width - 2.0 * pad, h: height },
        text: text.to_string(),
        font: Font::Ui,
        size_px: font_px,
        weight: Weight::Regular,
        align: Align::Center,
        paint: Paint::Primary,
    });
    s
}

/// One line of the system flyout: label, value, and an optional meter (0..=1) in `meter_paint`.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemRow {
    pub label: String,
    pub value: String,
    pub meter: Option<(f32, Paint)>,
}

/// A power button of the system flyout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

impl Power {
    pub const ALL: [Power; 5] = [Power::Lock, Power::Sleep, Power::SignOut, Power::Restart, Power::ShutDown];

    fn glyph(self) -> char {
        match self {
            Power::Lock => '\u{E72E}',
            Power::Sleep => '\u{E708}',
            Power::SignOut => '\u{E748}',
            Power::Restart => '\u{E72C}',
            Power::ShutDown => '\u{E7E8}',
        }
    }

    /// Ends the session or turns the PC off: a first click only asks to be clicked again.
    pub fn needs_confirm(self) -> bool {
        matches!(self, Power::SignOut | Power::Restart | Power::ShutDown)
    }
}

/// The power buttons under the system rows (Sleep is left out where the PC cannot sleep), the button waiting for its
/// second click.
#[derive(Clone, Debug, PartialEq)]
pub struct PowerView {
    pub buttons: Vec<(Power, String)>,
    pub armed: Option<Power>,
    /// Shown on the armed button ("Confirm").
    pub confirm: String,
}

pub fn system_scene(rows: &[SystemRow], m: &Metrics, power: Option<&PowerView>, hover: Option<Action>) -> Scene {
    let s = m.scale;
    let pad = (14.0 * s).round();
    let width = (if power.is_some() { 340.0 } else { 280.0 } * s).round();
    let line = (22.0 * s).round();
    let meter_h = (4.0 * s).round().max(2.0);
    let meter_gap = (6.0 * s).round();
    let row_gap = (12.0 * s).round();
    let rows_h: f32 = rows
        .iter()
        .map(|r| line + if r.meter.is_some() { meter_gap + meter_h } else { 0.0 })
        .sum::<f32>()
        + row_gap * rows.len().saturating_sub(1) as f32;
    // The power buttons: a separator, then a row of buttons this tall.
    let power_h = (58.0 * s).round();
    let power_extra = if power.is_some() { 2.0 * row_gap + power_h } else { 0.0 };
    let mut sc = Scene { width, height: 2.0 * pad + rows_h + power_extra, ..Default::default() };
    frame(&mut sc, m);
    let inner = width - 2.0 * pad;
    let mut y = pad;
    for r in rows {
        let b = Bounds { x: pad, y, w: inner, h: line };
        sc.items.push(text(b, &r.label, m.font_px, Weight::Regular, Align::Start, Paint::Muted));
        sc.items.push(text(b, &r.value, m.font_px, Weight::Bold, Align::End, Paint::Primary));
        y += line;
        if let Some((frac, paint)) = r.meter {
            y += meter_gap;
            let track = Bounds { x: pad, y, w: inner, h: meter_h };
            sc.items.push(Item::Fill { bounds: track, radius: meter_h / 2.0, paint: Paint::Hover, alpha: 1.0 });
            let w = (inner * frac.clamp(0.0, 1.0)).round();
            if w > 0.0 {
                let bar = Bounds { w: w.max(meter_h), ..track };
                sc.items.push(Item::Fill { bounds: bar, radius: meter_h / 2.0, paint, alpha: 1.0 });
            }
            y += meter_h;
        }
        y += row_gap;
    }
    if let Some(p) = power {
        let gap = (4.0 * s).round();
        let h = power_h;
        let r = (m.radius * 0.6).round();
        let line = s.round().max(1.0);
        sc.items.push(Item::Fill { bounds: Bounds { x: pad, y, w: inner, h: line }, radius: 0.0, paint: Paint::Border, alpha: 1.0 });
        y += row_gap;
        let n = p.buttons.len().max(1) as f32;
        let w = ((inner - gap * (n - 1.0)) / n).floor();
        for (k, (kind, label)) in p.buttons.iter().enumerate() {
            let kind = *kind;
            let b = Bounds { x: pad + k as f32 * (w + gap), y, w, h };
            let armed = p.armed == Some(kind);
            let fill = if armed { Paint::Danger } else if hover == Some(Action::Power(kind)) { Paint::Active } else { Paint::Hover };
            sc.items.push(Item::Fill { bounds: b, radius: r, paint: fill, alpha: 1.0 });
            let ink = if armed { Paint::OnAccent } else { Paint::Primary };
            sc.items.push(Item::Text { bounds: Bounds { h: (h * 0.58).round(), ..b }, text: kind.glyph().to_string(), font: Font::Icons,
                size_px: (m.font_px * 1.15).round(), weight: Weight::Regular, align: Align::Center, paint: ink });
            let label = if armed { &p.confirm } else { label };
            let lb = Bounds { x: b.x + (2.0 * s).round(), y: b.y + (h * 0.52).round(), w: b.w - (4.0 * s).round(), h: (h * 0.4).round() };
            sc.items.push(text(lb, label, (m.font_px * 0.78).round(), Weight::Regular, Align::Center, ink));
            sc.hits.push((b, Action::Power(kind)));
        }
    }
    sc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::Cell;

/// The cell of `grid` holding today, if this month's grid shows it (for tests and callers).
fn today_index(grid: &[Cell; 42], today: (i32, u32, u32)) -> Option<usize> {
    grid.iter().position(|c| (c.year, c.month, c.day) == today)
}

    fn metrics() -> Metrics {
        Metrics { scale: 1.0, font_px: 13.0, radius: 12.0, border_px: 1.0 }
    }

    fn december() -> CalendarView {
        CalendarView {
            year: 2026,
            month: 12,
            today: (2026, 12, 19),
            first_weekday: 0,
            title: "December 2026".into(),
            weekday_names: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].map(String::from),
        }
    }

    #[test]
    fn pills_open_their_flyouts() {
        assert_eq!(for_module(ModuleKind::Clock), Some(FlyoutKind::Calendar));
        assert_eq!(for_module(ModuleKind::Date), Some(FlyoutKind::Calendar));
        assert_eq!(for_module(ModuleKind::Memory), Some(FlyoutKind::System));
        assert_eq!(for_module(ModuleKind::Launcher), Some(FlyoutKind::Launcher));
        assert_eq!(for_module(ModuleKind::Tray), Some(FlyoutKind::TrayOverflow));
        assert_eq!(for_module(ModuleKind::Volume), Some(FlyoutKind::Quick));
        assert_eq!(for_module(ModuleKind::Network), Some(FlyoutKind::Quick));
    }

    #[test]
    fn placed_under_the_pill_and_inside_the_monitor() {
        let mon = Bounds { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 };
        let pill = Bounds { x: 900.0, y: 8.0, w: 120.0, h: 40.0 };
        assert_eq!(place(pill, 300.0, 200.0, mon, 8.0), (810.0, 56.0));
        // at the right edge it slides left
        let right = Bounds { x: 1850.0, ..pill };
        assert_eq!(place(right, 300.0, 200.0, mon, 8.0), (1612.0, 56.0));
        // at the left edge it slides right
        let left = Bounds { x: 10.0, ..pill };
        assert_eq!(place(left, 300.0, 200.0, mon, 8.0).0, 8.0);
        // a second monitor at negative coordinates
        let mon2 = Bounds { x: -1280.0, y: 0.0, w: 1280.0, h: 1024.0 };
        let p2 = Bounds { x: -1270.0, ..pill };
        assert_eq!(place(p2, 300.0, 200.0, mon2, 8.0).0, -1272.0);
    }

    #[test]
    fn calendar_shows_the_month() {
        let sc = calendar_scene(&december(), &metrics(), None);
        assert_eq!((sc.width, sc.height), (24.0 + 7.0 * 36.0, 24.0 + 36.0 + 26.0 + 6.0 * 36.0));
        let t = sc.texts();
        assert_eq!(&t[..3], ["December 2026", "‹", "›"]);
        assert_eq!(&t[3..10], ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]);
        assert_eq!(t[10], "30", "a November day leads the grid");
        assert_eq!(t[11], "1");
        assert_eq!(t.len(), 3 + 7 + 42);
    }

    #[test]
    fn today_is_marked() {
        let v = december();
        let sc = calendar_scene(&v, &metrics(), None);
        let circles: Vec<_> = sc.items.iter().filter(|i| matches!(i, Item::Circle { paint: Paint::Accent, .. })).collect();
        assert_eq!(circles.len(), 1);
        assert!(sc.items.iter().any(|i| matches!(i, Item::Text { text, paint: Paint::OnAccent, .. } if text == "19")));
        assert_eq!(today_index(&calendar::month_grid(2026, 12, 0), v.today), Some(19));
        // another month: no mark
        let nov = CalendarView { month: 11, ..v };
        assert!(!calendar_scene(&nov, &metrics(), None).items.iter().any(|i| matches!(i, Item::Circle { .. })));
    }

    #[test]
    fn sunday_first_rotates_names() {
        let v = CalendarView { first_weekday: 6, ..december() };
        let sc = calendar_scene(&v, &metrics(), None);
        assert_eq!(&sc.texts()[3..5], ["Su", "Mo"]);
    }

    #[test]
    fn header_buttons_and_hover() {
        let sc = calendar_scene(&december(), &metrics(), Some(Action::NextMonth));
        let (pad, cell) = (12.0, 36.0);
        assert_eq!(sc.hit(pad + 6.5 * cell, pad + 10.0), Some(Action::NextMonth));
        assert_eq!(sc.hit(pad + 5.5 * cell, pad + 10.0), Some(Action::PrevMonth));
        assert_eq!(sc.hit(pad + 10.0, pad + 10.0), Some(Action::ThisMonth));
        assert_eq!(sc.hit(pad + 10.0, 200.0), None, "days do nothing");
        assert!(sc.items.iter().any(|i| matches!(i, Item::Fill { paint: Paint::Hover, .. })));
    }

    fn launcher(rows: &[&str], query: &str) -> LauncherView {
        LauncherView {
            query: query.into(),
            query_width: 7.0 * query.chars().count() as f32,
            placeholder: "Search apps".into(),
            rows: rows.iter().map(|r| r.to_string()).collect(),
            images: Vec::new(),
            glyphs: Vec::new(),
            selected: 0,
            empty: "No apps found".into(),
            grid: false,
            first: 0,
            total: rows.len(),
            toggle_label: "Show all apps".into(),
        }
    }

    #[test]
    fn the_footer_switches_to_a_grid_of_all_apps() {
        let names: Vec<String> = (0..30).map(|i| format!("App {i}")).collect();
        let refs: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
        let list = launcher_scene(&launcher(&refs[..8], ""), &metrics(), None);
        let (fb, _) = list.hits.iter().find(|(_, a)| *a == Action::ToggleGrid).unwrap();
        assert!(fb.bottom() <= list.height);
        // the grid shows a window of 20 from app 5 on: hits are app indexes, not cell numbers
        let mut v = launcher(&refs[5..25], "");
        v.grid = true;
        v.first = 5;
        v.total = 30;
        v.selected = 7;
        let sc = launcher_scene(&v, &metrics(), None);
        let launches: Vec<usize> = sc.hits.iter().filter_map(|(_, a)| if let Action::Launch(i) = a { Some(*i) } else { None }).collect();
        assert_eq!(launches.len(), crate::launcher::GRID_COLS * crate::launcher::GRID_ROWS);
        assert_eq!((launches[0], *launches.last().unwrap()), (5, 24));
        let top = 10.0 + 38.0 + 8.0;
        let cell = (360.0f32 / crate::launcher::GRID_COLS as f32).floor();
        assert_eq!(sc.hit(10.0 + cell * 1.5, top + 84.0 + 10.0), Some(Action::Launch(5 + crate::launcher::GRID_COLS + 1)));
        assert!(sc.hits.iter().any(|(_, a)| *a == Action::ToggleGrid));
        assert!(sc.height > list.height, "four rows of icons are taller than the list");
        assert!(sc.texts().contains(&"App 5"));
    }

    #[test]
    fn tooltip_box_fits_the_text() {
        let s = tip_scene("Wi-Fi", 40.0, 13.0, 1.0, 4.0, 1.0);
        assert_eq!((s.width, s.height), (60.0, 26.0));
        assert_eq!(s.texts(), ["Wi-Fi"]);
    }

    #[test]
    fn tray_overflow_grid() {
        let sc = tray_scene(&[1, 2, 3, 4, 5, 6, 7], &metrics(), Some(6));
        assert_eq!((sc.width, sc.height), (16.0 + 6.0 * 36.0, 16.0 + 2.0 * 36.0));
        assert_eq!(sc.hit(8.0 + 36.0 + 10.0, 8.0 + 10.0), Some(Action::TrayIcon(1)));
        assert_eq!(sc.hit(8.0 + 10.0, 8.0 + 36.0 + 10.0), Some(Action::TrayIcon(6)));
        assert!(sc.items.iter().any(|i| matches!(i, Item::Fill { paint: Paint::Hover, .. })));
    }

    #[test]
    fn launcher_rows_show_app_icons() {
        let mut v = launcher(&["Edge", "Calculator"], "");
        v.images = vec![42, 0];
        let sc = launcher_scene(&v, &metrics(), None);
        let images: Vec<u64> = sc.items.iter().filter_map(|i| if let Item::Image { image, .. } = i { Some(*image) } else { None }).collect();
        assert_eq!(images, [42], "a row without an icon keeps the glyph");
        assert!(sc.items.iter().any(|i| matches!(i, Item::Text { text, .. } if text == APP_GLYPH)));
    }

    #[test]
    fn launcher_lists_rows_under_the_field() {
        let sc = launcher_scene(&launcher(&["Visual Studio Code", "Calculator"], "c"), &metrics(), None);
        assert_eq!(sc.width, 380.0);
        assert_eq!(sc.height, 20.0 + 38.0 + 8.0 + 8.0 * 34.0 + 8.0 + 34.0, "room for every row and the footer, whatever the count");
        let t = sc.texts();
        assert!(t.contains(&"c") && t.contains(&"Visual Studio Code") && t.contains(&"Calculator"));
        assert!(!t.contains(&"Search apps"), "no placeholder once typed");
        assert_eq!(sc.hit(100.0, 10.0 + 38.0 + 8.0 + 17.0), Some(Action::Launch(0)));
        assert_eq!(sc.hit(100.0, 10.0 + 38.0 + 8.0 + 34.0 + 17.0), Some(Action::Launch(1)));
        assert_eq!(sc.hit(100.0, 10.0 + 38.0 + 8.0 + 2.0 * 34.0 + 17.0), None, "no third row");
        assert_eq!(sc.hit(100.0, 20.0), None, "the field is not a button");
    }

    #[test]
    fn launcher_selection_hover_and_caret() {
        let mut v = launcher(&["A", "B", "C"], "ab");
        v.selected = 1;
        let sc = launcher_scene(&v, &metrics(), Some(2));
        let fills: Vec<Paint> = sc
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Fill { paint, .. } => Some(*paint),
                _ => None,
            })
            .collect();
        // surface, field, caret, then the selected row and the hovered one
        assert_eq!(fills, [Paint::Panel, Paint::Hover, Paint::Accent, Paint::Active, Paint::Hover]);
        let caret = sc.items.iter().find_map(|i| match i {
            Item::Fill { bounds, paint: Paint::Accent, .. } => Some(*bounds),
            _ => None,
        });
        let text_x = sc.items.iter().find_map(|i| match i {
            Item::Text { bounds, text, .. } if text == "ab" => Some(bounds.x),
            _ => None,
        });
        assert_eq!(caret.map(|c| c.x), text_x.map(|x| x + 14.0));
    }

    #[test]
    fn launcher_empty_states() {
        let sc = launcher_scene(&launcher(&[], ""), &metrics(), None);
        let t = sc.texts();
        assert!(t.contains(&"Search apps") && t.contains(&"No apps found"));
        assert!(sc.hits.iter().all(|(_, a)| *a == Action::ToggleGrid), "only the footer");
    }

    #[test]
    fn system_rows_and_meters() {
        let rows = [
            SystemRow { label: "CPU".into(), value: "23%".into(), meter: Some((0.23, Paint::Success)) },
            SystemRow { label: "Memory".into(), value: "7.9 / 16.0 GB".into(), meter: Some((0.9, Paint::Danger)) },
            SystemRow { label: "Uptime".into(), value: "3 d 4 h".into(), meter: None },
        ];
        let sc = system_scene(&rows, &metrics(), None, None);
        assert_eq!(sc.width, 280.0);
        assert_eq!(sc.height, 28.0 + 3.0 * 22.0 + 2.0 * (6.0 + 4.0) + 2.0 * 12.0);
        assert_eq!(sc.texts(), ["CPU", "23%", "Memory", "7.9 / 16.0 GB", "Uptime", "3 d 4 h"]);
        let meter_widths: Vec<f32> = sc
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Fill { bounds, paint: Paint::Success | Paint::Danger, .. } => Some(bounds.w),
                _ => None,
            })
            .collect();
        assert_eq!(meter_widths, [(252.0f32 * 0.23).round(), (252.0f32 * 0.9).round()]);
    }

    #[test]
    fn power_buttons_under_the_rows() {
        let rows = [SystemRow { label: "CPU".into(), value: "23%".into(), meter: None }];
        let labels = ["Lock", "Sleep", "Sign out", "Restart", "Shut down"];
        let buttons = Power::ALL.into_iter().zip(labels).map(|(p, l)| (p, l.to_string())).collect();
        let p = PowerView { buttons, armed: Some(Power::Restart), confirm: "Confirm".into() };
        let sc = system_scene(&rows, &metrics(), Some(&p), None);
        let kinds: Vec<Action> = sc.hits.iter().map(|(_, a)| *a).collect();
        assert_eq!(kinds, Power::ALL.map(Action::Power));
        for (b, _) in &sc.hits {
            assert!(b.right() <= sc.width && b.bottom() <= sc.height, "{b:?}");
        }
        assert!(sc.texts().contains(&"Confirm") && !sc.texts().contains(&"Restart"), "the armed button asks again");
        assert!(sc.items.iter().any(|i| matches!(i, Item::Fill { paint: Paint::Danger, .. })));
        match sc.items.first() {
            Some(Item::Fill { bounds, .. }) => assert_eq!(bounds.h, sc.height, "the surface covers the buttons"),
            other => panic!("{other:?}"),
        }
        assert!(Power::ShutDown.needs_confirm() && !Power::Lock.needs_confirm() && !Power::Sleep.needs_confirm());
    }

    #[test]
    fn a_pc_that_cannot_sleep_has_no_sleep_button() {
        let buttons = [Power::Lock, Power::SignOut, Power::Restart, Power::ShutDown].map(|p| (p, format!("{p:?}"))).to_vec();
        let p = PowerView { buttons, armed: None, confirm: "Confirm".into() };
        let sc = system_scene(&[], &metrics(), Some(&p), None);
        assert_eq!(sc.hits.len(), 4);
        assert!(!sc.hits.iter().any(|(_, a)| *a == Action::Power(Power::Sleep)));
        let last = sc.hits.last().map(|(b, _)| b.right()).unwrap_or(0.0);
        assert!(last <= sc.width - 14.0 && last > sc.width - 14.0 - 4.0, "the four buttons fill the row: {last}");
    }
}
