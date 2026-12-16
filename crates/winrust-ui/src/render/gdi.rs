//! RAII GDI: fonts with a per-DPI cache, and double-buffered painting.
//!
//! Every `HGDIOBJ` created here is owned: [`OwnedFont`] deletes its `HFONT` in `Drop`.
//! [`DpiFontCache`] keys fonts by `(role, dpi)` so a monitor change never reuses a bitmap-scaled
//! font; [`DoubleBufferedDc`] blits the finished frame in `Drop`, so a panic on the paint path
//! never shows a half-painted window.

use std::sync::{Arc, Mutex};

use windows_sys::Win32::Foundation::COLORREF;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush,
    DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE, DeleteDC, DeleteObject, DrawTextW, FillRect,
    GetStockObject, HBITMAP, HDC, HFONT, NULL_BRUSH, PS_SOLID, SRCCOPY, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::Graphics::Gdi::{FrameRect, HBRUSH, HGDIOBJ, HPEN};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreateSolidFill,
    GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipFillPath, GdipSetSmoothingMode,
    GpBrush, GpGraphics, GpPath, GpSolidFill,
};

use crate::dpi::DpiScale;
use crate::widgets::RectP;

/// The faces the UI needs. Sizes come from [`FontRole::height_px`] at the monitor's DPI, never
/// scaled after the fact.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FontRole {
    /// Body text and lists.
    Ui,
    /// Page heads: slightly heavier.
    Head,
    /// Paths, hex dumps, `Terminal` flavour.
    Mono,
    /// The big digits of the progress page.
    Display,
}

impl FontRole {
    /// The em height in device pixels at `scale`.
    pub fn height_px(self, scale: DpiScale) -> i32 {
        let logical: f32 = match self {
            FontRole::Ui => 16.0,
            FontRole::Head => 22.0,
            FontRole::Mono => 14.0,
            FontRole::Display => 46.0,
        };
        (logical * scale.factor()).round() as i32
    }
    fn face(self) -> &'static str {
        match self {
            FontRole::Ui | FontRole::Head | FontRole::Display => "Segoe UI",
            FontRole::Mono => "Consolas",
        }
    }
    fn weight(self) -> i32 {
        match self {
            FontRole::Head => 600,
            FontRole::Display => 650,
            _ => 400,
        }
    }
}

/// A font Win32 owns through us: deleted exactly once, when the last reference dies.
pub struct OwnedFont {
    handle: HFONT,
}

// SAFETY: HFONT is an opaque process-wide ID; GDI objects may be selected from any thread
// (one DC at a time). We never dereference the handle in Rust.
unsafe impl Send for OwnedFont {}
unsafe impl Sync for OwnedFont {}

/// One cached `(role, dpi) -> font` entry.
type FontCacheEntry = ((FontRole, u32), std::sync::Arc<OwnedFont>);

impl OwnedFont {
    /// Takes ownership of a raw GDI font handle (the FFI wrappers' internal constructor).
    pub fn from_handle_unchecked(h: HFONT) -> OwnedFont {
        OwnedFont { handle: h }
    }

    pub fn create(role: FontRole, scale: DpiScale) -> OwnedFont {
        unsafe {
            let face = crate::text::WideStr::new(role.face());
            let h = CreateFontW(
                role.height_px(scale),
                0,
                0,
                0,
                role.weight(),
                0,
                0,
                0,
                0, // DEFAULT_CHARSET
                0, // OUT_DEFAULT_PRECIS
                0, // CLIP_DEFAULT_PRECIS
                4, // CLEARTYPE_QUALITY
                0, // DEFAULT_PITCH
                face.as_ptr(),
            );
            OwnedFont { handle: h }
        }
    }
    pub fn handle(&self) -> HFONT {
        self.handle
    }
}

impl Drop for OwnedFont {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.handle);
        }
    }
}

/// A font held selected into a `HDC` until this guard drops.
/// Selects a font into a DC and restores the previous one on drop.
pub struct FontSelection {
    hdc: HDC,
    prev: HGDIOBJ,
}
impl Drop for FontSelection {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.prev);
        }
    }
}
pub fn select_font(hdc: HDC, f: HFONT) -> FontSelection {
    unsafe {
        FontSelection {
            hdc,
            prev: SelectObject(hdc, f as HGDIOBJ),
        }
    }
}

pub struct SelectedFont<'a> {
    hdc: HDC,
    previous: HGDIOBJ,
    _font: Arc<OwnedFont>,
    _cache: std::marker::PhantomData<&'a DpiFontCache>,
}

impl Drop for SelectedFont<'_> {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.previous);
        }
    }
}

/// `(role, dpi)` -> font, at most [`DpiFontCache::CAP`] live entries.
pub struct DpiFontCache {
    entries: Mutex<Vec<FontCacheEntry>>,
    custom_entries: Mutex<Vec<CustomFontEntry>>,
}

/// `((face, height, weight), font)` for [`DpiFontCache::custom`].
pub type CustomFontEntry = ((String, i32, i32), Arc<OwnedFont>);

impl DpiFontCache {
    pub const CAP: usize = 16;

    pub fn new() -> DpiFontCache {
        DpiFontCache {
            entries: Mutex::new(Vec::new()),
            custom_entries: Mutex::new(Vec::new()),
        }
    }

    fn lookup(&self, role: FontRole, scale: DpiScale) -> Arc<OwnedFont> {
        let key = (role, scale.dpi);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = guard.iter().position(|(k, _)| *k == key) {
            let entry = guard.remove(i);
            guard.push(entry.clone()); // refresh LRU position
            return entry.1;
        }
        let font = Arc::new(OwnedFont::create(role, scale));
        if guard.len() >= Self::CAP {
            guard.remove(0); // oldest position
        }
        guard.push((key, font.clone()));
        font
    }

    /// Select the role's font at `scale` into `hdc` until the guard drops.
    /// A font by explicit (face, height, weight) — for the screens' text sizes beyond the fixed roles.
    pub fn custom(&self, hdc: HDC, face: &str, height_px: i32, weight: i32) -> FontSelection {
        let key = (face.to_string(), height_px, weight);
        let mut guard = self
            .custom_entries
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let font = match guard.iter().position(|(k, _)| *k == key) {
            Some(i) => {
                let entry = guard.remove(i);
                guard.push(entry.clone()); // refresh LRU position
                entry.1
            }
            None => {
                let face_w = crate::text::WideStr::new(face);
                let f = Arc::new(OwnedFont::from_handle_unchecked(unsafe {
                    CreateFontW(
                        -height_px,
                        0,
                        0,
                        0,
                        weight,
                        0,
                        0,
                        0,
                        1,
                        0,
                        0,
                        5,
                        0,
                        face_w.nul_ptr(),
                    )
                }));
                guard.push((key, f.clone()));
                if guard.len() > Self::CAP {
                    guard.remove(0);
                }
                f
            }
        };
        drop(guard);
        select_font(hdc, font.handle())
    }

    pub fn font_for<'a>(&'a self, hdc: HDC, role: FontRole, scale: DpiScale) -> SelectedFont<'a> {
        let font = self.lookup(role, scale);
        let previous = unsafe { SelectObject(hdc, font.handle()) };
        SelectedFont {
            hdc,
            previous,
            _font: font,
            _cache: std::marker::PhantomData,
        }
    }
}

impl Default for DpiFontCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Offscreen frame for one paint pass; `Drop` blits it over the window in one flicker-free step.
pub struct DoubleBufferedDc {
    memory: HDC,
    bitmap: HBITMAP,
    previous_bmp: HGDIOBJ,
    destination: HDC,
    rect: RectP,
    committed: bool,
}

impl DoubleBufferedDc {
    /// Create a compatible frame for `rect` (device pixels). Fills it with `background`.
    pub fn new(destination: HDC, rect: RectP, background: COLORREF) -> DoubleBufferedDc {
        unsafe {
            let memory = CreateCompatibleDC(destination);
            let bitmap = CreateCompatibleBitmap(
                destination,
                (rect.right - rect.left).max(1),
                (rect.bottom - rect.top).max(1),
            );
            let previous_bmp = SelectObject(memory, bitmap);
            let brush = CreateSolidBrush(background);
            let win_rect = windows_sys::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: rect.right - rect.left,
                bottom: rect.bottom - rect.top,
            };
            FillRect(memory, &win_rect, brush);
            DeleteObject(brush);
            SetBkMode(memory, TRANSPARENT as i32);
            DoubleBufferedDc {
                memory,
                bitmap,
                previous_bmp,
                destination,
                rect,
                committed: false,
            }
        }
    }
    /// The offscreen `HDC` to draw on; origin is the top-left of `rect`.
    pub fn dc(&self) -> HDC {
        self.memory
    }
    /// Blit the frame now (also happens automatically in `Drop`).
    pub fn commit(&mut self) {
        if !self.committed {
            unsafe {
                BitBlt(
                    self.destination,
                    self.rect.left,
                    self.rect.top,
                    self.rect.right - self.rect.left,
                    self.rect.bottom - self.rect.top,
                    self.memory,
                    0,
                    0,
                    SRCCOPY,
                );
            }
            self.committed = true;
        }
    }
}

impl Drop for DoubleBufferedDc {
    fn drop(&mut self) {
        unsafe {
            self.commit();
            SelectObject(self.memory, self.previous_bmp);
            DeleteObject(self.bitmap);
            DeleteDC(self.memory);
        }
    }
}

/// A solid `COLORREF` brush, deleted in `Drop`.
pub struct OwnedBrush {
    handle: HBRUSH,
}

impl OwnedBrush {
    pub fn new(color: COLORREF) -> OwnedBrush {
        OwnedBrush {
            handle: unsafe { CreateSolidBrush(color) },
        }
    }
    pub fn handle(&self) -> HBRUSH {
        self.handle
    }
}

impl Drop for OwnedBrush {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.handle);
        }
    }
}

/// A solid pen, deleted in `Drop`.
pub struct OwnedPen {
    handle: HPEN,
    previous: HGDIOBJ,
    previous_brush: HGDIOBJ,
    hdc: HDC,
}

impl OwnedPen {
    /// Create `width` px solid `color` pen and select it into `hdc` (NULL_BRUSH so
    /// `Rectangle` strokes instead of filling).
    pub fn select(hdc: HDC, width: i32, color: COLORREF) -> OwnedPen {
        unsafe {
            let handle = CreatePen(PS_SOLID, width, color);
            let previous = SelectObject(hdc, handle);
            let previous_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            OwnedPen {
                handle,
                previous,
                previous_brush,
                hdc,
            }
        }
    }
}

impl Drop for OwnedPen {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.previous_brush);
            SelectObject(self.hdc, self.previous);
            DeleteObject(self.handle);
        }
    }
}

/// Client rectangle of `hwnd` in device pixels.
pub fn client_rect(hwnd: HWND) -> RectP {
    unsafe {
        let mut r = windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut r) != 0 {
            RectP {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            }
        } else {
            RectP {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            }
        }
    }
}

/// Invalidate the whole window (single buffered repaint request).
pub fn invalidate(hwnd: HWND) {
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

// ---------- GDI+ helpers: the screens draw shapes through this RAII wrapper only ----------

/// GDI+ graphics bound to one `HDC` for the duration of a paint pass.
pub struct Gfx {
    g: *mut GpGraphics,
}

impl Gfx {
    /// `GdipCreateFromHDC`; `None` when GDI+ could not start (call sites fall back to plain GDI).
    pub fn from_dc(hdc: HDC) -> Option<Gfx> {
        unsafe {
            let mut g: *mut GpGraphics = std::ptr::null_mut();
            if GdipCreateFromHDC(hdc, &mut g) != 0 || g.is_null() {
                return None;
            }
            GdipSetSmoothingMode(g, 4); // SmoothingModeAntiAlias
            Some(Gfx { g })
        }
    }

    /// `0xAARRGGBB` as GDI+ expects it, from a `COLORREF` (`0x00BBGGRR`) plus alpha.
    pub const fn argb(color: u32, alpha: u32) -> u32 {
        (alpha << 24) | (color & 0xFF) << 16 | (color & 0xFF00) | ((color >> 16) & 0xFF)
    }

    /// Anti-aliased rounded box: arcs exactly like the old hand-written path builder.
    fn shape(&self, r: RectP, rad: f32, color_argb: u32) {
        unsafe {
            let (x, y) = (r.left as f32, r.top as f32);
            let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
            let d = (rad * 2.0).min(h).min(w).max(0.01);
            let mut path: *mut GpPath = std::ptr::null_mut();
            if GdipCreatePath(0, &mut path) != 0 || path.is_null() {
                return;
            }
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            let mut br: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(color_argb, &mut br) == 0 && !br.is_null() {
                GdipFillPath(self.g, br as *mut GpBrush, path);
                GdipDeleteBrush(br as *mut GpBrush);
            }
            GdipDeletePath(path);
        }
    }

    /// Solid box, square corners, plain `COLORREF`.
    pub fn fill(&self, r: RectP, color: u32) {
        self.shape(r, 0.0, Gfx::argb(color, 255));
    }

    /// Solid box from a raw ARGB colour.
    pub fn fill_argb(&self, r: RectP, color_argb: u32) {
        self.shape(r, 0.0, color_argb);
    }

    /// Anti-aliased rounded fill from a raw ARGB colour (`rad > 0` for corners).
    pub fn fill_round_argb(&self, r: RectP, rad: f32, color_argb: u32) {
        self.shape(r, rad, color_argb);
    }

    /// Rounded box with a 1 px outline (`line == fill` for none); plain `COLORREF`s.
    pub fn round_box(&self, r: RectP, rad: f32, fill: u32, line: u32) {
        self.round_box_argb(r, rad, Gfx::argb(fill, 255), Gfx::argb(line, 255));
    }

    /// Rounded box from raw ARGB colours.
    pub fn round_box_argb(&self, r: RectP, rad: f32, fill_argb: u32, line_argb: u32) {
        if line_argb != fill_argb {
            self.shape(r, rad, line_argb);
            self.shape(
                RectP {
                    left: r.left + 1,
                    top: r.top + 1,
                    right: r.right - 1,
                    bottom: r.bottom - 1,
                },
                (rad - 1.0).max(0.0),
                fill_argb,
            );
        } else {
            self.shape(r, rad, fill_argb);
        }
    }
}

impl Drop for Gfx {
    fn drop(&mut self) {
        if !self.g.is_null() {
            unsafe { GdipDeleteGraphics(self.g) };
        }
    }
}

/// Fill a rectangle with a solid `COLORREF`; brush lives exactly for the call.
pub fn fill_solid(hdc: HDC, r: RectP, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        let win = windows_sys::Win32::Foundation::RECT {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        };
        FillRect(hdc, &win, brush);
        DeleteObject(brush);
    }
}

/// 1 px outline of a rectangle.
pub fn frame_solid(hdc: HDC, r: RectP, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        let win = windows_sys::Win32::Foundation::RECT {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        };
        FrameRect(hdc, &win, brush);
        DeleteObject(brush);
    }
}

/// One-off font for ad-hoc text (RAII; prefer [`DpiFontCache`] in hot paths).
pub fn font_for(face: &str, height_px: i32, weight: i32) -> OwnedFont {
    let face_w = crate::text::WideStr::new(face);
    OwnedFont::from_handle_unchecked(unsafe {
        CreateFontW(
            -height_px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            face_w.nul_ptr(),
        )
    })
}

/// Draw `text` inside `rect` with the currently selected font, `COLORREF` colour, `DrawTextW` flags.
pub fn draw_text(hdc: HDC, r: RectP, text: &str, color: u32, flags: u32) {
    unsafe {
        let w = crate::text::WideStr::new(text);
        let mut win = windows_sys::Win32::Foundation::RECT {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        };
        SetTextColor(hdc, color);
        SetBkMode(hdc, TRANSPARENT as i32);
        DrawTextW(hdc, w.nul_ptr(), -1, &mut win, flags | DT_NOPREFIX);
    }
}

/// Width of `text` at the currently selected font, in device pixels.
pub fn text_width(hdc: HDC, text: &str) -> i32 {
    unsafe {
        let w = crate::text::WideStr::new(text);
        let mut win = windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        DrawTextW(
            hdc,
            w.nul_ptr(),
            -1,
            &mut win,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        win.right
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_heights_follow_dpi() {
        let s100 = DpiScale::new(96);
        let s200 = DpiScale::new(192);
        assert_eq!(FontRole::Ui.height_px(s100), 16);
        assert_eq!(FontRole::Ui.height_px(s200), 32);
        assert_eq!(FontRole::Display.height_px(s150_or(1.5)), 69); // 46 * 1.5
    }

    fn s150_or(f: f32) -> DpiScale {
        DpiScale::new((96.0 * f) as u32)
    }

    #[test]
    fn roles_have_faces() {
        assert!(!FontRole::Mono.face().is_empty());
        assert_ne!(FontRole::Mono.face(), FontRole::Ui.face());
        assert!(FontRole::Head.weight() > FontRole::Ui.weight());
    }
}
