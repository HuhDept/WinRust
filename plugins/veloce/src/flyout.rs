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
}

/// The flyout a module's pill opens, if any.
pub fn for_module(kind: ModuleKind) -> Option<FlyoutKind> {
    match kind {
        ModuleKind::Clock | ModuleKind::Date => Some(FlyoutKind::Calendar),
        ModuleKind::Cpu | ModuleKind::Memory => Some(FlyoutKind::System),
        ModuleKind::Launcher | ModuleKind::Network | ModuleKind::Volume | ModuleKind::Battery => None,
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
fn frame(s: &mut Scene, m: &Metrics) {
    let all = Bounds { x: 0.0, y: 0.0, w: s.width, h: s.height };
    s.items.push(Item::Fill { bounds: all, radius: m.radius, paint: Paint::Surface, alpha: 1.0 });
    if m.border_px > 0.0 {
        let (b, r) = inset_stroke(all, m.radius, m.border_px);
        s.items.push(Item::Stroke { bounds: b, radius: r, paint: Paint::Border, width: m.border_px });
    }
}

fn text(bounds: Bounds, t: &str, size_px: f32, weight: Weight, align: Align, paint: Paint) -> Item {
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

/// One line of the system flyout: label, value, and an optional meter (0..=1) in `meter_paint`.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemRow {
    pub label: String,
    pub value: String,
    pub meter: Option<(f32, Paint)>,
}

pub fn system_scene(rows: &[SystemRow], m: &Metrics) -> Scene {
    let s = m.scale;
    let pad = (14.0 * s).round();
    let width = (280.0 * s).round();
    let line = (22.0 * s).round();
    let meter_h = (4.0 * s).round().max(2.0);
    let meter_gap = (6.0 * s).round();
    let row_gap = (12.0 * s).round();
    let rows_h: f32 = rows
        .iter()
        .map(|r| line + if r.meter.is_some() { meter_gap + meter_h } else { 0.0 })
        .sum::<f32>()
        + row_gap * rows.len().saturating_sub(1) as f32;
    let mut sc = Scene { width, height: 2.0 * pad + rows_h, ..Default::default() };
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
        assert_eq!(for_module(ModuleKind::Launcher), None);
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

    #[test]
    fn system_rows_and_meters() {
        let rows = [
            SystemRow { label: "CPU".into(), value: "23%".into(), meter: Some((0.23, Paint::Success)) },
            SystemRow { label: "Memory".into(), value: "7.9 / 16.0 GB".into(), meter: Some((0.9, Paint::Danger)) },
            SystemRow { label: "Uptime".into(), value: "3 d 4 h".into(), meter: None },
        ];
        let sc = system_scene(&rows, &metrics());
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
}
