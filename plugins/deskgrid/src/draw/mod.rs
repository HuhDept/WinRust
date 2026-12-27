//! macOS-style desktop widget drawing dispatcher, shared primitives, and click hit-targets.

pub mod clock_cal;
pub mod system;
pub mod weather;

use crate::config::{DeskGridConfig, WidgetInstance};
use crate::gfx::{Align, Gfx};
use crate::glass::GlassTint;
use crate::grid::WidgetSize;
use crate::telemetry::TelemetrySnapshot;
use crate::theme::{DeskTheme, Rgb};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Debug)]
pub enum HitAction {
    Remove,
    SetSize(WidgetSize),
    Configure,
    ToggleFocus,
    ToggleTask(usize),
    AddTask,
    Launch(usize),
}

#[derive(Clone, Debug)]
pub struct HitRegion {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: HitAction,
}

impl HitRegion {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub struct FocusTimer {
    pub duration_secs: i32,
    pub remaining_secs: i32,
    pub running: bool,
}

impl Default for FocusTimer {
    fn default() -> Self {
        Self { duration_secs: 25 * 60, remaining_secs: 25 * 60, running: false }
    }
}

impl FocusTimer {
    pub fn tick(&mut self) {
        if self.running && self.remaining_secs > 0 {
            self.remaining_secs -= 1;
            if self.remaining_secs == 0 {
                self.running = false;
            }
        }
    }

    pub fn toggle(&mut self) {
        if self.remaining_secs <= 0 {
            self.remaining_secs = self.duration_secs;
        }
        self.running = !self.running;
    }
}

pub fn local_time() -> SYSTEMTIME {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    st
}

pub fn card_glass_tint(inst: &WidgetInstance, theme: &DeskTheme, snap: &TelemetrySnapshot) -> Option<GlassTint> {
    if !inst.kind.eq_ignore_ascii_case("weather") {
        return None;
    }
    let st = local_time();
    let is_night = st.wHour < 6 || st.wHour >= 19;
    let code = snap.weather.code;
    let tf = theme.tint as f32 / 100.0;
    let alpha = if theme.liquid { 0.16 + tf * 0.42 } else { 0.48 + tf * 0.36 };
    let (c1, c2) = if code >= 51 {
        (Rgb::new(42, 60, 88), Rgb::new(24, 36, 58))
    } else if is_night {
        (Rgb::new(20, 36, 76), Rgb::new(38, 58, 108))
    } else if code <= 1 {
        (Rgb::new(24, 112, 212), Rgb::new(72, 160, 240))
    } else {
        (Rgb::new(44, 106, 182), Rgb::new(78, 134, 198))
    };
    Some(GlassTint::from_rgb(c1, c2, alpha, 0.88))
}

pub fn paint_widget(
    g: &Gfx,
    inst: &WidgetInstance,
    cfg: &DeskGridConfig,
    theme: &DeskTheme,
    snap: &TelemetrySnapshot,
    focus: &FocusTimer,
    w: f32,
    h: f32,
    s: f32,
    edit_mode: bool,
    hits: &mut Vec<HitRegion>,
) {
    match inst.kind.as_str() {
        "clock" => clock_cal::draw_clock(g, inst.size, theme, focus, w, h, s, hits),
        "calendar" => clock_cal::draw_calendar(g, inst.size, theme, w, h, s),
        "weather" => weather::draw_weather(g, inst, cfg, theme, snap, w, h, s),
        "battery" => system::draw_batteries(g, inst.size, theme, snap, w, h, s),
        "reminders" => system::draw_reminders(g, cfg, inst.size, theme, w, h, s, hits),
        "activity" => system::draw_activity(g, inst.size, theme, snap, w, h, s),
        "shortcuts" => system::draw_shortcuts(g, cfg, inst.size, theme, w, h, s, hits),
        _ => weather::draw_weather(g, inst, cfg, theme, snap, w, h, s),
    }

    if edit_mode {
        hits.clear();
        draw_edit_capsule(g, inst, theme, w, h, s, hits);
    }
}

fn draw_edit_capsule(
    g: &Gfx,
    inst: &WidgetInstance,
    theme: &DeskTheme,
    w: f32,
    h: f32,
    s: f32,
    hits: &mut Vec<HitRegion>,
) {
    let compact = inst.size == WidgetSize::Small;
    let btn = (if compact { 22.0 } else { 26.0 }) * s;
    let pad_x = (if compact { 5.0 } else { 7.0 }) * s;
    let pad_y = 4.0 * s;
    let gap = 3.0 * s;
    let div_gap = (if compact { 9.0 } else { 13.0 }) * s;
    let has_cfg = matches!(inst.kind.as_str(), "weather" | "reminders" | "shortcuts");

    let mut total_w = pad_x * 2.0 + btn + div_gap + btn * 3.0 + gap * 2.0;
    if has_cfg {
        total_w += div_gap + btn;
    }
    let pill_h = btn + pad_y * 2.0;
    let px = (w - total_w) * 0.5;
    let py = (h - pill_h) * 0.5;

    g.fill_round_rect(px, py, total_w, pill_h, pill_h * 0.5, 0xD816_161C);
    g.stroke_round_rect(px, py, total_w, pill_h, pill_h * 0.5, 1.0 * s, 0x60FF_FFFF);

    let mut cx = px + pad_x;
    let cy = py + pad_y;

    // Minus button
    g.fill_circle(cx + btn * 0.5, cy + btn * 0.5, btn * 0.5, 0xE6EC_ECF2);
    g.text("\u{2212}", &theme.font_name, (if compact { 14.0 } else { 16.0 }) * s, true, 0xFF14_1418, RectF { X: cx, Y: cy - 1.0 * s, Width: btn, Height: btn }, Align::Center, Align::Center);
    hits.push(HitRegion { x: cx, y: cy, w: btn, h: btn, action: HitAction::Remove });
    cx += btn;

    // Divider
    let dx = cx + div_gap * 0.5;
    g.line(dx, py + 7.0 * s, dx, py + pill_h - 7.0 * s, 1.0 * s, 0x38FF_FFFF);
    cx += div_gap;

    // S / M / L buttons
    let sizes = [("S", WidgetSize::Small), ("M", WidgetSize::Medium), ("L", WidgetSize::Large)];
    for (i, &(lbl, sz)) in sizes.iter().enumerate() {
        let active = inst.size == sz;
        if active {
            g.fill_circle(cx + btn * 0.5, cy + btn * 0.5, btn * 0.5, theme.accent.argb(255));
        }
        let fg = if active { 0xFFFF_FFFF } else { 0xE0FF_FFFF };
        g.text(lbl, &theme.font_name, (if compact { 10.5 } else { 11.5 }) * s, true, fg, RectF { X: cx, Y: cy, Width: btn, Height: btn }, Align::Center, Align::Center);
        hits.push(HitRegion { x: cx, y: cy, w: btn, h: btn, action: HitAction::SetSize(sz) });
        cx += btn + if i < 2 { gap } else { 0.0 };
    }

    if has_cfg {
        let dx2 = cx + div_gap * 0.5;
        g.line(dx2, py + 7.0 * s, dx2, py + pill_h - 7.0 * s, 1.0 * s, 0x38FF_FFFF);
        cx += div_gap;
        g.fill_circle(cx + btn * 0.5, cy + btn * 0.5, btn * 0.5, 0x28FF_FFFF);
        g.text("\u{E713}", "Segoe MDL2 Assets", (if compact { 10.5 } else { 12.0 }) * s, false, 0xFFFF_FFFF, RectF { X: cx, Y: cy, Width: btn, Height: btn }, Align::Center, Align::Center);
        hits.push(HitRegion {
            x: cx, y: cy, w: btn, h: btn,
            action: if inst.kind == "reminders" { HitAction::AddTask } else { HitAction::Configure },
        });
    }
}

pub fn draw_apple_ring(g: &Gfx, cx: f32, cy: f32, diam: f32, stroke: f32, pct: f64, color: u32, glyph: &str, theme: &DeskTheme) {
    let r = (diam - stroke) * 0.5;
    g.stroke_circle(cx, cy, r, stroke, theme.ring_track());
    let sweep = (pct.clamp(0.0, 100.0) as f32 / 100.0) * 359.5;
    if sweep > 1.0 {
        g.stroke_arc(cx, cy, r, -90.0, sweep, stroke, color);
    }
    let ic_sz = diam * 0.34;
    g.text(glyph, "Segoe MDL2 Assets", ic_sz, false, theme.text_primary(), RectF { X: cx - diam * 0.4, Y: cy - diam * 0.4, Width: diam * 0.8, Height: diam * 0.8 }, Align::Center, Align::Center);
}
