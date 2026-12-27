//! Click-through aligned drop-slot preview overlay and Gallery preview tile renderer.

use crate::gdi::{DibCanvas, wide};
use crate::gfx::{Align, Gfx};
use crate::grid::{GridSlot, WidgetSize, system_dpi_scale};
use crate::telemetry::TelemetrySnapshot;
use crate::theme::{DeskTheme, Rgb};
use std::ptr::{null, null_mut};
use std::sync::Once;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn draw_preview_tile(
    g: &Gfx,
    kind: &str,
    label: &str,
    sz: WidgetSize,
    theme: &DeskTheme,
    snap: &TelemetrySnapshot,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: f32,
) {
    let rad = (theme.corner_radius * 0.72) * s;
    let card_bg = if kind == "weather" {
        0x7828_5C9E
    } else if theme.is_light {
        0x88F8_FAFF
    } else {
        0x7814_161C
    };
    g.fill_round_rect(x, y, w, h, rad, card_bg);
    g.stroke_round_rect(x, y, w, h, rad, 1.0 * s, 0x68FF_FFFF);

    let (title, sub, glyph, accent) = match kind {
        "weather" => (snap.weather.city.as_str(), "Live forecast", "\u{E753}", Rgb::new(0x5A, 0xC8, 0xFA)),
        "clock" => ("Clock", "Analog & Focus", "\u{E823}", DeskTheme::APPLE_ORANGE),
        "calendar" => ("Calendar", "Today & Month", "\u{E787}", DeskTheme::APPLE_RED),
        "battery" => ("Batteries", "4-Ring System", "\u{E83F}", DeskTheme::APPLE_GREEN),
        "reminders" => ("Reminders", "Interactive list", "\u{E73A}", theme.accent),
        "activity" => ("Activity", "CPU & WARP Net", "\u{E9D9}", DeskTheme::APPLE_CYAN),
        _ => ("Shortcuts", "Quick launcher", "\u{E80F}", Rgb::new(0xFF, 0x37, 0x5F)),
    };
    g.fill_round_rect(x + 12.0 * s, y + 12.0 * s, 28.0 * s, 28.0 * s, 8.0 * s, accent.argb(235));
    g.text(glyph, "Segoe MDL2 Assets", 14.0 * s, false, 0xFFFF_FFFF, RectF { X: x + 12.0 * s, Y: y + 12.0 * s, Width: 28.0 * s, Height: 28.0 * s }, Align::Center, Align::Center);
    g.text(title, &theme.font_name, 13.0 * s, true, 0xFFFF_FFFF, RectF { X: x + 12.0 * s, Y: y + h - 42.0 * s, Width: w - 24.0 * s, Height: 18.0 * s }, Align::Near, Align::Center);
    g.text(sub, &theme.font_name, 10.5 * s, false, 0xB8FF_FFFF, RectF { X: x + 12.0 * s, Y: y + h - 24.0 * s, Width: w - 24.0 * s, Height: 15.0 * s }, Align::Near, Align::Center);

    g.fill_circle(x + w - 12.0 * s, y + 12.0 * s, 10.0 * s, DeskTheme::APPLE_GREEN.argb(255));
    g.text("+", &theme.font_name, 14.0 * s, true, 0xFFFF_FFFF, RectF { X: x + w - 22.0 * s, Y: y + 1.0 * s, Width: 20.0 * s, Height: 20.0 * s }, Align::Center, Align::Center);

    let sz_tag = match sz { WidgetSize::Small => "S", WidgetSize::Medium => "M", WidgetSize::Large => "L" };
    g.text(&format!("{label} ({sz_tag})"), &theme.font_name, 10.5 * s, false, theme.text_secondary(), RectF { X: x, Y: y + h + 3.0 * s, Width: w, Height: 16.0 * s }, Align::Center, Align::Center);
}

pub struct DropPreview {
    hwnd: HWND,
    canvas: Option<DibCanvas>,
    visible: bool,
}

static REG_DROP: Once = Once::new();

impl DropPreview {
    pub fn create() -> Self {
        REG_DROP.call_once(|| unsafe {
            let cls = wide("DeskGridDropSlot");
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(DefWindowProcW),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(null()),
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: cls.as_ptr(),
            };
            RegisterClassW(&wc);
        });
        let cls = wide("DeskGridDropSlot");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST,
                cls.as_ptr(), null(), WS_POPUP, 0, 0, 10, 10, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
            )
        };
        Self { hwnd, canvas: None, visible: false }
    }

    pub fn show_slot(&mut self, slot: GridSlot, theme: &DeskTheme) {
        let dpi = system_dpi_scale();
        let pw = (slot.width * dpi).round().max(2.0) as i32;
        let ph = (slot.height * dpi).round().max(2.0) as i32;
        if self.canvas.as_ref().is_none_or(|c| c.w != pw || c.h != ph) {
            self.canvas = DibCanvas::new(pw, ph);
        }
        if let Some(c) = self.canvas.as_mut() {
            c.clear();
            let s = dpi as f32;
            let rad = theme.corner_radius * s;
            let acc = theme.accent;
            c.paint_gdip(|g| {
                g.fill_round_rect(1.0 * s, 1.0 * s, pw as f32 - 2.0 * s, ph as f32 - 2.0 * s, rad, acc.argb(38));
                g.stroke_round_rect(1.0 * s, 1.0 * s, pw as f32 - 2.0 * s, ph as f32 - 2.0 * s, rad, 1.6 * s, acc.argb(195));
            });
            if !self.visible {
                unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
                self.visible = true;
            }
            c.present(self.hwnd, (slot.x * dpi).round() as i32, (slot.y * dpi).round() as i32);
        }
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            self.visible = false;
        }
    }
}
