use super::*;
use std::fs::File;
use std::io::{ErrorKind, Read};
use winrust_common::style::{self, Pal};
use winrust_common::taskbar_style::{Indicator, Layout as SurfaceLayout, Material, MAX_BYTES, TaskbarStyle, path};

thread_local! {
    static LOADED: Cell<Option<TaskbarStyle>> = const { Cell::new(None) };
    static PAINT: Cell<Option<(Pal, TaskbarStyle)>> = const { Cell::new(None) };
}

fn read() -> Option<TaskbarStyle> {
    let file = match File::open(path()?) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Some(TaskbarStyle::default()),
        Err(_) => return None,
    };
    let mut body = String::new();
    file.take(MAX_BYTES as u64 + 1).read_to_string(&mut body).ok()?;
    TaskbarStyle::decode(&body)
}

pub(super) fn poll() -> bool {
    read().is_some_and(|new| LOADED.replace(Some(new)).unwrap_or_default() != new)
}

pub(super) struct PaintScope(Option<(Pal, TaskbarStyle)>);

impl Drop for PaintScope {
    fn drop(&mut self) {
        PAINT.set(self.0);
    }
}

pub(super) fn current() -> TaskbarStyle {
    if LOADED.get().is_none() {
        LOADED.set(Some(read().unwrap_or_default()));
    }
    LOADED.get().unwrap_or_default()
}

pub(super) fn scope() -> PaintScope {
    let taskbar = current();
    let paint = (taskbar != TaskbarStyle::default()).then(|| (taskbar.palette(*style::pal()), taskbar));
    PaintScope(PAINT.replace(paint))
}

pub(super) fn pal() -> Pal {
    PAINT.get().map_or_else(|| *style::pal(), |(pal, _)| pal)
}

pub(super) fn button_diameter() -> i32 {
    sc(painting().button_radius().map_or(8, |radius| 2 * i32::from(radius)))
}

fn painting() -> TaskbarStyle {
    PAINT.get().map_or_else(TaskbarStyle::default, |(_, taskbar)| taskbar)
}

pub(super) fn decorator_active() -> bool {
    current().custom_surface()
}

pub(super) fn native_glass(taskbar: TaskbarStyle) -> bool {
    taskbar.material == Some(Material::LiquidGlass)
        && matches!(taskbar.layout, None | Some(SurfaceLayout::Full))
        && taskbar.bar_inset() == 0
}

pub(super) fn opacity() -> u8 {
    (u16::from(bar_alpha()) * u16::from(current().bar_opacity()) / 100) as u8
}

pub(super) fn masked(taskbar: TaskbarStyle) -> bool {
    taskbar.custom_surface() && !native_glass(taskbar)
        && (taskbar.bar_radius() > 0 || taskbar.bar_inset() > 0
            || !matches!(taskbar.layout, None | Some(SurfaceLayout::Full)))
}

pub(super) fn needs_layer() -> bool {
    let taskbar = current();
    opacity() < 255 || native_glass(taskbar) || masked(taskbar)
}

pub(super) const MASK_RGB: u32 = 0x0001_0203;
const MASK_COLOR: u32 = rgb(1, 2, 3);

pub(super) type Bands = [(i32, i32); 3];

pub(super) fn bands(l: &Layout, count: usize) -> Bands {
    let lead_width = if opt(Opt::NoGear) == 0 { sc(GEAR_X.1) } else { 0 };
    let left_start = i18n::style::start_left();
    let leading = if left_start {
        (l.gear_x.min(l.start_x), (l.gear_x + lead_width).max(l.start_x + l.bw))
    } else {
        (l.gear_x, l.gear_x + lead_width)
    };
    let n = count.saturating_sub(1) as i32;
    let apps = if n == 0 && left_start && l.lead == 0 {
        (0, 0)
    } else {
        let right = if n > 0 { l.btn_pos(n) + l.btn_width(n) }
            else { l.x0 + l.lead * (l.bw + l.gap) + if left_start { 0 } else { l.bw } };
        (l.x0, right.min(l.apps.0))
    };
    [leading, apps, (l.apps.0, l.clock.1)]
}

fn spans(mut bands: Bands, length: i32, pad: i32, layout: SurfaceLayout) -> impl Iterator<Item = (i32, i32)> {
    if layout == SurfaceLayout::Tiles { bands[1] = (0, 0); }
    if layout == SurfaceLayout::Dock && bands[1].1 > bands[1].0 && bands[2].1 > bands[2].0
        && bands[2].0 - bands[1].1 <= 3 * pad {
        bands[1].1 = bands[2].1;
        bands[2] = (0, 0);
    }
    let mut limit = 0;
    bands.into_iter().filter_map(move |(l, r)| {
        if l >= r { return None; }
        let start = (l - pad).clamp(limit.min(length), length);
        let end = (r + pad).clamp(0, length);
        if end <= start { return None; }
        limit = end + 1;
        Some((start, end))
    })
}

fn inset(r: RECT, n: i32) -> RECT {
    RECT { left: r.left + n, right: r.right - n, top: r.top + n, bottom: r.bottom - n }
}

pub(super) unsafe fn surface(dc: HDC, bounds: RECT, vertical: bool, bands: Bands) {
    let taskbar = painting();
    if masked(taskbar) { fill(dc, bounds, MASK_COLOR, 0); }
    let layout = taskbar.layout.unwrap_or(SurfaceLayout::Full);
    let pad = sc(i32::from(taskbar.bar_inset()));
    match layout {
        SurfaceLayout::Clear => {}
        SurfaceLayout::Full | SurfaceLayout::Inset => {
            let pad = if layout == SurfaceLayout::Inset { pad.max(sc(2)) } else { pad };
            panel(dc, inset(bounds, pad), vertical, taskbar);
        }
        SurfaceLayout::Dock | SurfaceLayout::Split | SurfaceLayout::Tiles => {
            let length = if vertical { bounds.bottom } else { bounds.right };
            for (start, end) in spans(bands, length, sc(if layout == SurfaceLayout::Dock { 8 } else { 3 }), layout) {
                let rect = if vertical {
                    RECT { left: pad, top: start, right: bounds.right - pad, bottom: end }
                } else {
                    RECT { left: start, top: pad, right: end, bottom: bounds.bottom - pad }
                };
                panel(dc, rect, vertical, taskbar);
            }
        }
    }
}

unsafe fn panel(dc: HDC, rect: RECT, vertical: bool, taskbar: TaskbarStyle) {
    let palette = pal();
    let diameter = sc(2 * i32::from(taskbar.bar_radius()));
    let rim = sc(i32::from(taskbar.border_width()));
    let inside = inset(rect, rim);
    if inside.left >= inside.right || inside.top >= inside.bottom { return; }
    if rim > 0 {
        fill(dc, rect, palette.line, diameter);
    }
    let inner_diameter = (diameter - 2 * rim).max(0);
    let end = taskbar.gradient_end().or_else(|| match taskbar.material {
        Some(Material::Gradient) => Some(mix(palette.bg, 0, 0.36)),
        Some(Material::Glass | Material::LiquidGlass) => Some(mix(palette.bg, palette.text, 0.16)),
        _ => None,
    });
    if let Some(end) = end {
        // Draw the gradient inside a rounded clip without allocating a bitmap per scanline.
        let clip = if inner_diameter > 0 {
            CreateRoundRectRgn(inside.left, inside.top, inside.right + 1, inside.bottom + 1, inner_diameter, inner_diameter)
        } else {
            null_mut()
        };
        let saved = SaveDC(dc);
        if saved != 0 && !clip.is_null() { ExtSelectClipRgn(dc, clip, RGN_AND); }
        let len = if vertical { inside.right - inside.left } else { inside.bottom - inside.top };
        for i in 0..len {
            let line = if vertical {
                RECT { left: inside.left + i, right: inside.left + i + 1, ..inside }
            } else {
                RECT { top: inside.top + i, bottom: inside.top + i + 1, ..inside }
            };
            fill(dc, line, mix(palette.bg, end, i as f32 / (len - 1).max(1) as f32), 0);
        }
        if saved != 0 { RestoreDC(dc, saved); }
        if !clip.is_null() { DeleteObject(clip); }
    } else {
        fill(dc, inside, palette.bg, inner_diameter);
    }
}

pub(super) fn pressed() -> u32 {
    painting().pressed().unwrap_or_else(|| pal().accent)
}

pub(super) fn attention() -> u32 {
    painting().attention().unwrap_or_else(|| mix(pal().bg, pal().accent, 0.4))
}

pub(super) unsafe fn button(dc: HDC, rect: RECT, color: Option<u32>) {
    let taskbar = painting();
    let inset_px = sc(i32::from(taskbar.button_inset()));
    let rect = inset(rect, inset_px);
    if rect.left >= rect.right || rect.top >= rect.bottom { return; }
    if let Some(color) = color.or(taskbar.button_background()) {
        let diameter = button_diameter();
        if let Some(border) = taskbar.button_border() {
            let rim = sc(1).max(1);
            fill(dc, rect, border, diameter);
            fill(dc, inset(rect, rim), color, (diameter - 2 * rim).max(0));
        } else {
            fill(dc, rect, color, diameter);
        }
    }
}

pub(super) fn indicator(default: u32) -> u32 {
    match painting().indicator {
        Some(Indicator::Pill) => 0,
        Some(Indicator::Dot) => 1,
        Some(Indicator::Line) => 2,
        Some(Indicator::None) => 3,
        None => default,
    }
}

pub(super) fn indicator_color(active: bool, color: u32) -> u32 {
    painting().indicator_color(active).unwrap_or(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_segments_keep_their_order_and_fit_the_bar() {
        let bands = [(-5, 8), (13, 50), (52, 91)];
        let split: Vec<_> = spans(bands, 90, 4, SurfaceLayout::Split).collect();
        assert_eq!(split.len(), 3);
        assert_eq!(split[0].0, 0);
        assert_eq!(split[2].1, 90);
        assert!(split.windows(2).all(|p| p[0].1 < p[1].0));
        assert_eq!(spans(bands, 90, 4, SurfaceLayout::Dock).count(), 2);
        assert_eq!(spans(bands, 90, 4, SurfaceLayout::Tiles).count(), 2);
    }
}
