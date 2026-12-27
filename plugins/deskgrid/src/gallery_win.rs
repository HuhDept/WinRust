//! macOS Sonoma/Tahoe-style horizontal Edit Widgets Gallery sheet (Oxid Liquid Glass).

use crate::desktop_menu;
use crate::drop_preview::draw_preview_tile;
use crate::gdi::{DibCanvas, wide};
use crate::gfx::Align;
use crate::glass::{self, GlassParams};
use crate::grid::{WidgetSize, system_dpi_scale, work_area_logical};
use crate::telemetry::TelemetrySnapshot;
use crate::theme::{DeskTheme, Rgb};
use crate::wallpaper;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Once;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::GetStockObject;
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug)]
pub enum GalleryEvent {
    AddWidget(String, WidgetSize),
    AlignAll,
    ResetLayout,
    Done,
    Redraw,
}

thread_local! {
    static G_EVENTS: RefCell<Vec<GalleryEvent>> = const { RefCell::new(Vec::new()) };
}

pub fn drain_gallery_events() -> Vec<GalleryEvent> {
    G_EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

fn push_ge(ev: GalleryEvent) {
    G_EVENTS.with(|q| q.borrow_mut().push(ev));
}

#[derive(Clone)]
enum GHit {
    Cat(&'static str),
    Size(WidgetSize),
    Add(&'static str, WidgetSize),
    Oxid,
    AutoStart,
    Align,
    Reset,
    Done,
}

struct HitBox { x: f32, y: f32, w: f32, h: f32, act: GHit }

const CATS: [(&str, &str, &str, Rgb); 8] = [
    ("all", "All Widgets", "\u{E80A}", Rgb::new(0x0A, 0x84, 0xFF)),
    ("weather", "Weather", "\u{E753}", Rgb::new(0x5A, 0xC8, 0xFA)),
    ("clock", "Clock", "\u{E823}", Rgb::new(0xFF, 0x9F, 0x0A)),
    ("calendar", "Calendar", "\u{E787}", Rgb::new(0xFF, 0x45, 0x3A)),
    ("battery", "Batteries", "\u{E83F}", Rgb::new(0x30, 0xD1, 0x58)),
    ("reminders", "Reminders", "\u{E73A}", Rgb::new(0xBF, 0x5A, 0xF2)),
    ("activity", "Activity", "\u{E9D9}", Rgb::new(0x64, 0xD2, 0xFF)),
    ("shortcuts", "Shortcuts", "\u{E80F}", Rgb::new(0xFF, 0x37, 0x5F)),
];

pub struct GalleryWindow {
    pub hwnd: HWND,
    pub visible: bool,
    x: f64, y: f64, w: f64, h: f64,
    cat: &'static str,
    preview_size: WidgetSize,
    canvas: Option<DibCanvas>,
    hits: Vec<HitBox>,
}

static REG_GALLERY: Once = Once::new();

impl GalleryWindow {
    pub fn create() -> Box<Self> {
        REG_GALLERY.call_once(|| unsafe {
            let cls = wide("DeskGridGalleryWnd");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(gallery_proc),
                cbClsExtra: 0, cbWndExtra: 0,
                hInstance: GetModuleHandleW(null()),
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(0),
                lpszMenuName: null(),
                lpszClassName: cls.as_ptr(),
            };
            RegisterClassW(&wc);
        });

        let (wl, wt, ww, wh, _) = work_area_logical();
        let w = (ww - 40.0).clamp(660.0, 780.0);
        let h = (wh - 70.0).clamp(380.0, 450.0);
        let x = wl + ww - w - 20.0;
        let y = wt + wh - h - 64.0;

        let mut bx = Box::new(Self {
            hwnd: null_mut(), visible: false, x, y, w, h,
            cat: "all", preview_size: WidgetSize::Small, canvas: None, hits: Vec::new(),
        });
        let ptr: *mut GalleryWindow = &mut *bx;
        let dpi = system_dpi_scale();
        let cls = wide("DeskGridGalleryWnd");
        unsafe {
            bx.hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                cls.as_ptr(), null(), WS_POPUP,
                (x * dpi).round() as i32, (y * dpi).round() as i32,
                (w * dpi).round() as i32, (h * dpi).round() as i32,
                null_mut(), null_mut(), GetModuleHandleW(null()), ptr.cast(),
            );
        }
        bx
    }

    pub fn set_visible(&mut self, show: bool) {
        self.visible = show;
        unsafe {
            ShowWindow(self.hwnd, if show { SW_SHOW } else { SW_HIDE });
            if show { SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE); }
        }
    }

    pub fn render(&mut self, theme: &DeskTheme, snap: &TelemetrySnapshot) {
        if !self.visible { return; }
        let dpi = system_dpi_scale();
        let (pw, ph) = ((self.w * dpi).round() as i32, (self.h * dpi).round() as i32);
        if self.canvas.as_ref().is_none_or(|c| c.w != pw || c.h != ph) {
            self.canvas = DibCanvas::new(pw, ph);
        }
        let Some(canvas) = self.canvas.as_mut() else { return };
        let pyr = wallpaper::current_pyramid();
        glass::render_glass(&pyr, &GlassParams {
            logical_x: self.x, logical_y: self.y, logical_w: self.w, logical_h: self.h,
            dpi, theme, is_panel: true, color_tint: None, edit_highlight: false,
        }, pw as usize, ph as usize, canvas.bytes_mut());

        self.hits.clear();
        let (hits, s, active_cat, prev_sz) = (&mut self.hits, dpi as f32, self.cat, self.preview_size);
        canvas.paint_gdip(|g| {
            let (side_w, w_px, h_px) = (192.0 * s, pw as f32, ph as f32);
            let mut cy = 16.0 * s;
            for &(id, name, glyph, col) in &CATS {
                let active = id == active_cat;
                let (rx, rw, rh) = (12.0 * s, side_w - 24.0 * s, 30.0 * s);
                if active { g.fill_round_rect(rx, cy, rw, rh, 8.0 * s, theme.accent.argb(255)); }
                g.fill_round_rect(rx + 8.0 * s, cy + 5.0 * s, 20.0 * s, 20.0 * s, 5.0 * s, if active { 0x42FF_FFFF } else { col.argb(255) });
                g.text(glyph, "Segoe MDL2 Assets", 11.0 * s, false, 0xFFFF_FFFF, RectF { X: rx + 8.0 * s, Y: cy + 5.0 * s, Width: 20.0 * s, Height: 20.0 * s }, Align::Center, Align::Center);
                g.text(name, &theme.font_name, 12.5 * s, active, if active { 0xFFFF_FFFF } else { theme.text_primary() }, RectF { X: rx + 36.0 * s, Y: cy, Width: rw - 42.0 * s, Height: rh }, Align::Near, Align::Center);
                hits.push(HitBox { x: rx, y: cy, w: rw, h: rh, act: GHit::Cat(id) });
                cy += 33.0 * s;
            }
            let (ox_y, rx, rw) = (h_px - 104.0 * s, 12.0 * s, side_w - 24.0 * s);
            g.line(rx, ox_y - 10.0 * s, rx + rw, ox_y - 10.0 * s, 1.0 * s, theme.hairline());
            g.fill_round_rect(rx, ox_y, rw, 60.0 * s, 10.0 * s, theme.subtle_fill());
            g.text("Synced with Oxid", &theme.font_name, 11.5 * s, true, theme.text_primary(), RectF { X: rx + 10.0 * s, Y: ox_y + 6.0 * s, Width: rw - 20.0 * s, Height: 16.0 * s }, Align::Near, Align::Center);
            g.text(&format!("Tint {}%  \u{00B7}  Clarity {}%", theme.tint, theme.clarity), &theme.font_name, 10.0 * s, false, theme.text_tertiary(), RectF { X: rx + 10.0 * s, Y: ox_y + 22.0 * s, Width: rw - 20.0 * s, Height: 14.0 * s }, Align::Near, Align::Center);
            g.text("Open Oxid Settings \u{2192}", &theme.font_name, 10.5 * s, true, theme.accent.argb(255), RectF { X: rx + 10.0 * s, Y: ox_y + 39.0 * s, Width: rw - 20.0 * s, Height: 16.0 * s }, Align::Near, Align::Center);
            hits.push(HitBox { x: rx, y: ox_y, w: rw, h: 60.0 * s, act: GHit::Oxid });

            let fy = h_px - 32.0 * s;
            let auto_on = desktop_menu::is_startup_enabled();
            g.text(if auto_on { "\u{2713} Auto-start" } else { "Auto-start off" }, &theme.font_name, 10.0 * s, false, if auto_on { DeskTheme::APPLE_GREEN.argb(255) } else { theme.text_tertiary() }, RectF { X: rx + 2.0 * s, Y: fy, Width: 78.0 * s, Height: 20.0 * s }, Align::Near, Align::Center);
            hits.push(HitBox { x: rx, y: fy, w: 78.0 * s, h: 20.0 * s, act: GHit::AutoStart });
            g.text("Align", &theme.font_name, 10.0 * s, true, theme.accent.argb(255), RectF { X: rx + rw - 72.0 * s, Y: fy, Width: 34.0 * s, Height: 20.0 * s }, Align::Far, Align::Center);
            hits.push(HitBox { x: rx + rw - 72.0 * s, y: fy, w: 34.0 * s, h: 20.0 * s, act: GHit::Align });
            g.text("Reset", &theme.font_name, 10.0 * s, false, theme.text_tertiary(), RectF { X: rx + rw - 36.0 * s, Y: fy, Width: 36.0 * s, Height: 20.0 * s }, Align::Far, Align::Center);
            hits.push(HitBox { x: rx + rw - 36.0 * s, y: fy, w: 36.0 * s, h: 20.0 * s, act: GHit::Reset });

            g.line(side_w, 0.0, side_w, h_px, 1.0 * s, theme.hairline());
            let rx0 = side_w + 18.0 * s;
            let title = CATS.iter().find(|c| c.0 == active_cat).map_or("All Widgets", |c| c.1);
            g.text(title, &theme.font_name, 18.0 * s, true, theme.text_primary(), RectF { X: rx0, Y: 14.0 * s, Width: 260.0 * s, Height: 28.0 * s }, Align::Near, Align::Center);

            let (done_w, done_x) = (64.0 * s, w_px - 18.0 * s - 64.0 * s);
            g.fill_round_rect(done_x, 16.0 * s, done_w, 26.0 * s, 13.0 * s, theme.accent.argb(255));
            g.text("Done", &theme.font_name, 12.0 * s, true, 0xFFFF_FFFF, RectF { X: done_x, Y: 16.0 * s, Width: done_w, Height: 26.0 * s }, Align::Center, Align::Center);
            hits.push(HitBox { x: done_x, y: 16.0 * s, w: done_w, h: 26.0 * s, act: GHit::Done });

            let (seg_w, seg_x) = (90.0 * s, done_x - 100.0 * s);
            g.fill_round_rect(seg_x, 15.0 * s, seg_w, 28.0 * s, 14.0 * s, theme.subtle_fill());
            for (i, &(lbl, sz)) in [("S", WidgetSize::Small), ("M", WidgetSize::Medium), ("L", WidgetSize::Large)].iter().enumerate() {
                let bx = seg_x + 3.0 * s + i as f32 * 28.0 * s;
                let active = sz == prev_sz;
                if active { g.fill_round_rect(bx, 18.0 * s, 28.0 * s, 22.0 * s, 11.0 * s, theme.accent.argb(255)); }
                g.text(lbl, &theme.font_name, 11.0 * s, true, if active { 0xFFFF_FFFF } else { theme.text_secondary() }, RectF { X: bx, Y: 18.0 * s, Width: 28.0 * s, Height: 22.0 * s }, Align::Center, Align::Center);
                hits.push(HitBox { x: bx, y: 18.0 * s, w: 28.0 * s, h: 22.0 * s, act: GHit::Size(sz) });
            }

            let tiles: Vec<(&'static str, &'static str, WidgetSize)> = if active_cat == "all" {
                CATS.iter().skip(1).map(|c| (c.0, c.1, prev_sz)).collect()
            } else {
                vec![(active_cat, "Small", WidgetSize::Small), (active_cat, "Medium", WidgetSize::Medium), (active_cat, "Large", WidgetSize::Large)]
            };
            let (mut tx, mut ty, max_x, mut row_h) = (rx0, 58.0 * s, w_px - 18.0 * s, 0.0_f32);
            for (kind, label, sz) in tiles {
                let tw = match sz { WidgetSize::Small => 126.0, WidgetSize::Medium => 232.0, WidgetSize::Large => 170.0 } * s;
                let th = match sz { WidgetSize::Small => 126.0, WidgetSize::Medium => 116.0, WidgetSize::Large => 170.0 } * s;
                if tx + tw > max_x && tx > rx0 { tx = rx0; ty += row_h + 30.0 * s; row_h = 0.0; }
                if ty + th + 20.0 * s > h_px - 8.0 * s { break; }
                draw_preview_tile(g, kind, label, sz, theme, snap, tx, ty, tw, th, s);
                hits.push(HitBox { x: tx, y: ty, w: tw, h: th + 18.0 * s, act: GHit::Add(kind, sz) });
                tx += tw + 14.0 * s;
                row_h = row_h.max(th);
            }
        });
        canvas.present(self.hwnd, (self.x * dpi).round() as i32, (self.y * dpi).round() as i32);
    }
}

unsafe extern "system" fn gallery_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = unsafe { &*(lparam as *const CREATESTRUCTW) };
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize) };
        return 1;
    }
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut GalleryWindow;
    if ptr.is_null() { return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }; }
    let this = unsafe { &mut *ptr };
    match msg {
        WM_KEYDOWN if wparam == 0x1B => { push_ge(GalleryEvent::Done); 0 }
        WM_LBUTTONDOWN => {
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            if let Some(hit) = this.hits.iter().find(|b| lx >= b.x && lx <= b.x + b.w && ly >= b.y && ly <= b.y + b.h) {
                match hit.act.clone() {
                    GHit::Cat(c) => { this.cat = c; push_ge(GalleryEvent::Redraw); }
                    GHit::Size(sz) => { this.preview_size = sz; push_ge(GalleryEvent::Redraw); }
                    GHit::Add(k, sz) => push_ge(GalleryEvent::AddWidget(k.into(), sz)),
                    GHit::Align => push_ge(GalleryEvent::AlignAll),
                    GHit::Reset => push_ge(GalleryEvent::ResetLayout),
                    GHit::Done => push_ge(GalleryEvent::Done),
                    GHit::AutoStart => { desktop_menu::set_startup_enabled(!desktop_menu::is_startup_enabled()); push_ge(GalleryEvent::Redraw); }
                    GHit::Oxid => {
                        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
                        let oxid = wide(&format!(r"{pf}\topbar\oxid-settings.exe"));
                        let open = wide("open");
                        unsafe { ShellExecuteW(null_mut(), open.as_ptr(), oxid.as_ptr(), null(), null(), SW_SHOWNORMAL) };
                    }
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
