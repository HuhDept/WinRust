//! Win11-style popup menus, drawn with DirectComposition + Direct2D instead of by the system menu window.
//!
//! Why: an owner-drawn `HMENU` can be rounded by DWM and given the right colours, but its surface is opaque GDI — no
//! acrylic behind it and no soft shadow of its own. Here the popup is a composition swap chain with premultiplied alpha:
//! the acrylic accent blurs the desktop behind it, the shadow is drawn in D2D, and a hover only re-renders that popup.
//!
//! The callers do not change: they still `CreatePopupMenu()` + `item`/`submenu`/`sep` and call `track`, which returns the
//! picked id (0: none). The HMENU is only a key into the item tree — nothing is ever inserted into the real menu.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::ui::{pal, sc, ui_face};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::{Interface, Result as WResult};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, ClientToScreen, EndPaint, GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---------- metrics (logical px, scaled by sc()) ----------

const ROW: i32 = 32;
const SEPH: i32 = 9;
const PAD: i32 = 4; // above the first row and below the last
const ICON_L: i32 = 10; // glyph column
const TEXT_L: i32 = 42; // label and submenu title
const MARK_R: i32 = 30; // check mark / chevron gutter
const MIN_W: i32 = 168;
const RADIUS: f32 = 8.0;
const SHADOW: i32 = 14; // room around the body for the shadow

// ---------- the item tree a caller builds ----------

#[derive(Clone)]
struct Node {
    glyph: &'static str,
    label: String,
    id: usize,
    checked: bool,
    enabled: bool,
    sep: bool,
    sub: Option<isize>,
}

thread_local! {
    // an HMENU is a key for the list a caller filled; nothing is inserted into the real menu
    static TREES: RefCell<HashMap<isize, Vec<Node>>> = RefCell::new(HashMap::new());
}

fn push(m: HMENU, n: Node) {
    TREES.with_borrow_mut(|t| t.entry(m as isize).or_default().push(n));
}

pub unsafe fn item(m: HMENU, id: usize, glyph: &'static str, label: &str, checked: bool) {
    push(m, Node { glyph, label: label.to_string(), id, checked, enabled: true, sep: false, sub: None });
}

/// A row that is shown but cannot be picked (「粘贴」 with an empty clipboard, as Windows greys it out).
pub unsafe fn item_state(m: HMENU, id: usize, glyph: &'static str, label: &str, checked: bool, enabled: bool) {
    push(m, Node { glyph, label: label.to_string(), id, checked, enabled, sep: false, sub: None });
}

pub unsafe fn sep(m: HMENU) {
    push(m, Node { glyph: "", label: String::new(), id: 0, checked: false, enabled: false, sep: true, sub: None });
}

pub unsafe fn submenu(m: HMENU, glyph: &'static str, label: &str, sub: HMENU) {
    push(m, Node { glyph, label: label.to_string(), id: 0, checked: false, enabled: true, sep: false, sub: Some(sub as isize) });
}

/// Nothing is owner-drawn through the system menu any more; kept so the window procedure's arms still compile.
pub unsafe fn message(_h: HWND, _msg: u32, _lp: LPARAM) -> bool {
    false
}

fn row_h(n: &Node) -> i32 {
    if n.sep { sc(SEPH) } else { sc(ROW) }
}

fn body_h(nodes: &[Node]) -> i32 {
    nodes.iter().map(row_h).sum::<i32>() + 2 * sc(PAD)
}

/// Where each row starts, in body coordinates.
fn row_tops(nodes: &[Node]) -> Vec<i32> {
    let mut v = Vec::with_capacity(nodes.len());
    let mut y = sc(PAD);
    for n in nodes {
        v.push(y);
        y += row_h(n);
    }
    v
}

// ---------- the shared device ----------

#[derive(Clone)]
struct Gfx {
    d3d: ID3D11Device,
    factory: IDXGIFactory2,
    d2d: ID2D1Device,
    dcomp: IDCompositionDevice,
    dwrite: IDWriteFactory,
}

thread_local! {
    static GFX: RefCell<Option<Gfx>> = const { RefCell::new(None) };
    static CLASS: Cell<bool> = const { Cell::new(false) };
    static ST: RefCell<State> = const { RefCell::new(State::new()) };
}

unsafe fn gfx() -> WResult<Gfx> {
    if let Some(g) = GFX.with_borrow(|g| g.clone()) {
        return Ok(g);
    }
    {
        let mut dev: Option<ID3D11Device> = None;
        let mut ctx: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
        let d3d = dev.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
        let d2d = D2D1CreateDevice(&dxgi, None)?;
        let dcomp = DCompositionCreateDevice(&dxgi)?;
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let g = Gfx { d3d, factory, d2d, dcomp, dwrite };
        GFX.with_borrow_mut(|s| *s = Some(g.clone()));
        Ok(g)
    }
}

// ---------- one popup ----------

struct Popup {
    hwnd: HWND,
    nodes: Vec<Node>,
    x: i32, // body origin on screen
    y: i32,
    w: i32,
    h: i32,
    parent: usize, // index in State::pops, usize::MAX for the root
    sub: Option<isize>, // the HMENU key this popup shows (None for the root): lets open_child see it is already open
    hot: i32,
    alpha: f64, // surface opacity: translucent when the acrylic accent took, opaque otherwise
    swap: IDXGISwapChain1,
    ctx: ID2D1DeviceContext,
    _visual: IDCompositionVisual, // kept alive: the visual is what the swap chain is shown through
    _target: IDCompositionTarget,
    f_txt: IDWriteTextFormat,
    f_glyph: IDWriteTextFormat,
    f_mark: IDWriteTextFormat,
}

impl Popup {
    fn row_at(&self, bx: i32, by: i32) -> i32 {
        if bx < 0 || by < 0 || bx >= self.w || by >= self.h {
            return -1;
        }
        let tops = row_tops(&self.nodes);
        for (i, n) in self.nodes.iter().enumerate() {
            let y = tops[i];
            if by >= y && by < y + row_h(n) {
                return if n.sep { -1 } else { i as i32 };
            }
        }
        -1
    }
}

struct State {
    pops: Vec<Box<Popup>>,
    cur: usize, // the popup the keyboard is in
    done: bool,
    picked: i32,
}

impl State {
    const fn new() -> State {
        State { pops: Vec::new(), cur: 0, done: false, picked: 0 }
    }
}

// ---------- windows ----------

const CLASS_NAME: &[u16] = &[b'W' as u16, b'R' as u16, b'M' as u16, b'e' as u16, b'n' as u16, b'u' as u16, 0];

unsafe fn register_class() {
    CLASS.with(|r| {
        if r.get() {
            return;
        }
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = GetModuleHandleW(std::ptr::null());
        wc.lpszClassName = CLASS_NAME.as_ptr();
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        RegisterClassExW(&wc);
        r.set(true);
    });
}

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWCP_DONOTROUND: i32 = 1;
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE; // "no border" for DWMWA_BORDER_COLOR

unsafe fn round_window(h: HWND) {
    if winrust_common::style::style().square() {
        return; // the terminal and tiling styles ask for square corners
    }
    let set = |attr: u32, v: i32| {
        DwmSetWindowAttribute(h, attr, &v as *const _ as _, 4);
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, !winrust_common::style::style().light() as i32);
    // The body already has its own rounded alpha and its own shadow: a DWM corner would clip it, and DWM also draws a
    // 1 px frame in the accent colour — that frame is what read as "what is this border".
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND);
    set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE as i32);
}

#[repr(C)]
struct AccentPolicy {
    state: i32,
    flags: u32,
    gradient: u32,
    anim: u32,
}

#[repr(C)]
struct CompAttr {
    attr: u32,
    data: *mut c_void,
    size: usize,
}

/// The acrylic accent (user32!SetWindowCompositionAttribute, undocumented): blurs the desktop behind the transparent
/// parts of the swap chain. False: no such export, so the surface is painted solid instead.
unsafe fn acrylic(h: HWND) -> bool {
    let user32: Vec<u16> = "user32\0".encode_utf16().collect();
    let module = GetModuleHandleW(user32.as_ptr());
    if module.is_null() {
        return false;
    }
    let name: Vec<u16> = "SetWindowCompositionAttribute\0".encode_utf16().collect();
    let Some(f) = GetProcAddress(module, name.as_ptr() as *const u8) else { return false };
    let f: unsafe extern "system" fn(HWND, *mut CompAttr) -> i32 = std::mem::transmute(f);
    // AABBGGRR tint in the palette's surface colour, so a light theme stays light behind the blur
    let (r, g, b) = (pal().bg & 255, (pal().bg >> 8) & 255, (pal().bg >> 16) & 255);
    let mut p = AccentPolicy { state: 4, flags: 2, gradient: 0x66 << 24 | b << 16 | g << 8 | r, anim: 0 };
    let mut d = CompAttr { attr: 19, data: &mut p as *mut _ as _, size: size_of::<AccentPolicy>() };
    f(h, &mut d) != 0
}

unsafe fn open_popup(nodes: Vec<Node>, x: i32, y: i32, parent: usize, sub: Option<isize>) -> Option<usize> {
    register_class();
    let g = gfx().ok()?;
    let f_txt = g.dwrite.CreateTextFormat(&windows::core::HSTRING::from(ui_face()), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, sc(13) as f32, &windows::core::HSTRING::from("")).ok()?;
    f_txt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP).ok()?;
    f_txt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER).ok()?;
    let f_glyph = g.dwrite.CreateTextFormat(&windows::core::HSTRING::from(winrust_common::style::icon_face()), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, sc(16) as f32, &windows::core::HSTRING::from("")).ok()?;
    f_glyph.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER).ok()?;
    f_glyph.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER).ok()?;
    f_glyph.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP).ok()?;
    let f_mark = g.dwrite.CreateTextFormat(&windows::core::HSTRING::from(winrust_common::style::icon_face()), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, sc(12) as f32, &windows::core::HSTRING::from("")).ok()?;
    f_mark.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER).ok()?;
    f_mark.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER).ok()?;
    let mut w = sc(MIN_W);
    for n in &nodes {
        if n.sep {
            continue;
        }
        let u: Vec<u16> = n.label.encode_utf16().collect();
        let lay = g.dwrite.CreateTextLayout(&u, &f_txt, 4000.0, 100.0).ok()?;
        let mut tm: DWRITE_TEXT_METRICS = std::mem::zeroed();
        lay.GetMetrics(&mut tm).ok()?;
        w = w.max(tm.width as i32 + sc(TEXT_L) + sc(MARK_R) + sc(12));
    }
    let h = body_h(&nodes);
    let (x, y) = clamp(x, y, w, h);
    let (ww, wh) = ((w + 2 * sc(SHADOW)) as u32, (h + 2 * sc(SHADOW)) as u32);
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
        CLASS_NAME.as_ptr(),
        std::ptr::null(),
        WS_POPUP,
        x - sc(SHADOW),
        y - sc(SHADOW),
        ww as i32,
        wh as i32,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        GetModuleHandleW(std::ptr::null()),
        std::ptr::null_mut(),
    );
    if hwnd.is_null() {
        return None;
    }
    let whwnd = windows::Win32::Foundation::HWND(hwnd as *mut c_void);
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: ww,
        Height: wh,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        ..Default::default()
    };
    let swap = g.factory.CreateSwapChainForComposition(&g.d3d.cast::<windows::core::IUnknown>().ok()?, &desc, None).ok()?;
    let target = g.dcomp.CreateTargetForHwnd(whwnd, true).ok()?;
    let visual = g.dcomp.CreateVisual().ok()?;
    visual.SetContent(&swap.cast::<windows::core::IUnknown>().ok()?).ok()?;
    target.SetRoot(&visual).ok()?;
    g.dcomp.Commit().ok()?;
    let ctx = g.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).ok()?;
    ctx.SetDpi(96.0, 96.0);
    let surf: IDXGISurface = swap.GetBuffer(0).ok()?;
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    let bmp = ctx.CreateBitmapFromDxgiSurface(&surf, Some(&props)).ok()?;
    ctx.SetTarget(&bmp);
    let alpha = if acrylic(hwnd) { 0.86 } else { 1.0 };
    let p = Popup { hwnd, nodes, x, y, w, h, parent, sub, hot: -1, alpha, swap, ctx, _visual: visual, _target: target, f_txt, f_glyph, f_mark };
    let idx = ST.with_borrow(|s| s.pops.len());
    ST.with_borrow_mut(|s| s.pops.push(Box::new(p)));
    round_window(hwnd);
    draw(idx);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    // rust-explorer's desktop window is topmost itself: without this the menu opened behind it and only "worked" blind
    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    Some(idx)
}

/// Destroys the popup at `idx` and every popup above it (its submenus).
unsafe fn close_from(idx: usize) {
    ST.with_borrow_mut(|s| {
        while s.pops.len() > idx {
            if let Some(p) = s.pops.pop() {
                if !p.hwnd.is_null() {
                    DestroyWindow(p.hwnd);
                }
            }
        }
        if s.cur >= s.pops.len() {
            s.cur = s.pops.len().saturating_sub(1);
        }
        if s.pops.is_empty() {
            s.done = true;
        }
    });
}

fn monitor_work(x: i32, y: i32) -> RECT {
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut info) != 0 {
            info.rcWork
        } else {
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 }
        }
    }
}

/// Keeps the body inside the monitor's work area, flipping it to the other side of the pointer when it would not fit.
fn clamp(x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
    let wa = monitor_work(x, y);
    let x = if x + w > wa.right { x - w } else { x };
    let y = if y + h > wa.bottom { y - h } else { y };
    (x.min(wa.right - w).max(wa.left), y.min(wa.bottom - h).max(wa.top))
}

// ---------- painting ----------

fn col(c: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: (c & 255) as f32 / 255.0, g: ((c >> 8) & 255) as f32 / 255.0, b: ((c >> 16) & 255) as f32 / 255.0, a }
}

unsafe fn draw(idx: usize) {
    let Some((hwnd, w, h, hot, alpha, nodes)) = ST.with_borrow(|s| {
        let p = s.pops.get(idx)?;
        Some((p.hwnd, p.w, p.h, p.hot, p.alpha, p.nodes.clone()))
    }) else {
        return;
    };
    if hwnd.is_null() {
        return;
    }
    let _ = ST.with_borrow(|s| -> WResult<()> {
        let p = &s.pops[idx];
        let ctx = &p.ctx;
        ctx.BeginDraw();
        ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        let s0 = sc(SHADOW) as f32;
        // our own shadow: a composition-only popup gets none from DWM. Hairlines, not filled plates: four filled rings
        // showed as steps around the body, which looked like a second border.
        let shade = ctx.CreateSolidColorBrush(&col(0x000000, 0.06), None)?;
        let steps = sc(10).max(6) as i32;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32; // 0 next to the body, 1 at the outer edge
            let d = (s0 * t).max(0.5);
            shade.SetColor(&col(0x000000, 0.085 * (1.0 - t) * (1.0 - t)));
            let r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: s0 - d, top: s0 - d + 2.0, right: s0 + w as f32 + d, bottom: s0 + h as f32 + d + 2.0 },
                radiusX: RADIUS + d,
                radiusY: RADIUS + d,
            };
            ctx.DrawRoundedRectangle(&r, &shade, 1.0, None);
        }
        let body = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: s0, top: s0, right: s0 + w as f32, bottom: s0 + h as f32 }, radiusX: RADIUS, radiusY: RADIUS };
        let surface = ctx.CreateSolidColorBrush(&col(pal().bg, alpha as f32), None)?;
        ctx.FillRoundedRectangle(&body, &surface);
        let hover = ctx.CreateSolidColorBrush(&col(pal().hover, 1.0), None)?;
        let ink = ctx.CreateSolidColorBrush(&col(pal().text, 1.0), None)?;
        let dim = ctx.CreateSolidColorBrush(&col(pal().dim, 1.0), None)?;
        let accent = ctx.CreateSolidColorBrush(&col(pal().accent, 1.0), None)?;
        let line = ctx.CreateSolidColorBrush(&col(pal().line, 1.0), None)?;
        let tops = row_tops(&nodes);
        for (i, n) in nodes.iter().enumerate() {
            let y = s0 + tops[i] as f32;
            let rh = row_h(n) as f32;
            if n.sep {
                let mid = (y + rh / 2.0).round();
                let rc = D2D_RECT_F { left: s0 + sc(12) as f32, top: mid, right: s0 + (w - sc(12)) as f32, bottom: mid + 1.0 };
                ctx.FillRectangle(&rc, &line);
                continue;
            }
            if hot == i as i32 && n.enabled {
                let pill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: s0 + sc(4) as f32, top: y + sc(2) as f32, right: s0 + (w - sc(4)) as f32, bottom: y + rh - sc(2) as f32 },
                    radiusX: 6.0,
                    radiusY: 6.0,
                };
                ctx.FillRoundedRectangle(&pill, &hover);
            }
            // a disabled row keeps its glyph and label but loses contrast, the way Windows 11 shows one
            let (ink, mark) = if n.enabled { (&ink, &dim) } else { (&dim, &line) };
            let g: Vec<u16> = n.glyph.encode_utf16().collect();
            let gr = D2D_RECT_F { left: s0 + sc(ICON_L) as f32, top: y, right: s0 + sc(34) as f32, bottom: y + rh };
            ctx.DrawText(&g, &p.f_glyph, &gr, mark, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            let lbl: Vec<u16> = n.label.encode_utf16().collect();
            let tr = D2D_RECT_F { left: s0 + sc(TEXT_L) as f32, top: y, right: s0 + (w - sc(MARK_R)) as f32, bottom: y + rh };
            ctx.DrawText(&lbl, &p.f_txt, &tr, ink, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            let mr = D2D_RECT_F { left: s0 + (w - sc(28)) as f32, top: y, right: s0 + (w - sc(8)) as f32, bottom: y + rh };
            if n.checked {
                let c: Vec<u16> = "\u{E73E}".encode_utf16().collect();
                ctx.DrawText(&c, &p.f_mark, &mr, &accent, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
            if n.sub.is_some() {
                let c: Vec<u16> = "\u{E76C}".encode_utf16().collect();
                ctx.DrawText(&c, &p.f_mark, &mr, mark, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
        }
        ctx.EndDraw(None, None)?;
        let _ = p.swap.Present(0, DXGI_PRESENT(0));
        Ok(())
    });
}

// ---------- input ----------

/// Which popup is under a screen point, topmost first.
fn popup_at(sx: i32, sy: i32) -> Option<usize> {
    ST.with_borrow(|s| {
        (0..s.pops.len()).rev().find(|&i| {
            let p = &s.pops[i];
            !p.hwnd.is_null() && sx >= p.x && sy >= p.y && sx < p.x + p.w && sy < p.y + p.h
        })
    })
}

unsafe fn open_child(parent: usize, row: usize) {
    let (sub, x, y) = ST.with_borrow(|s| {
        let p = &s.pops[parent];
        let n = &p.nodes[row];
        let tops = row_tops(&p.nodes);
        (n.sub, p.x + p.w - sc(6), p.y + tops[row] - sc(PAD))
    });
    let Some(key) = sub else { return };
    // already showing this row's submenu: rebuilding it on every motion event made it flicker and stole the hover
    let shown = ST.with_borrow(|s| s.pops.get(parent + 1).is_some_and(|p| p.sub == Some(key)));
    if shown {
        return;
    }
    // cloned, not removed: a submenu that was opened once must open again (it came up empty the second time)
    let nodes = TREES.with_borrow(|t| t.get(&key).cloned()).unwrap_or_default();
    if nodes.is_empty() {
        return;
    }
    close_from(parent + 1);
    if let Some(idx) = open_popup(nodes, x, y, parent, Some(key)) {
        ST.with_borrow_mut(|s| s.cur = idx);
    }
}

unsafe fn on_motion(sx: i32, sy: i32) {
    let Some(t) = popup_at(sx, sy) else {
        // outside every popup: the open submenus stay, their highlight goes
        let n = ST.with_borrow(|s| s.pops.len());
        for i in 0..n {
            let changed = ST.with_borrow_mut(|s| {
                let p = &mut s.pops[i];
                let c = p.hot != -1;
                p.hot = -1;
                c
            });
            if changed {
                draw(i);
            }
        }
        return;
    };
    // hovering a popup above the current one closes the ones below it
    let above = ST.with_borrow(|s| t < s.cur);
    if above {
        close_from(t + 1);
        ST.with_borrow_mut(|s| s.cur = t);
    }
    let (hot, sub) = ST.with_borrow(|s| {
        let p = &s.pops[t];
        let h = p.row_at(sx - p.x, sy - p.y);
        (h, if h >= 0 { p.nodes[h as usize].sub.is_some() && p.nodes[h as usize].enabled } else { false })
    });
    let changed = ST.with_borrow_mut(|s| {
        let p = &mut s.pops[t];
        let c = p.hot != hot;
        p.hot = hot;
        c
    });
    if changed {
        draw(t);
    }
    if sub && hot >= 0 {
        open_child(t, hot as usize);
    }
}

unsafe fn pick(idx: usize, row: usize) {
    let (has_sub, id, enabled) = ST.with_borrow(|s| {
        let n = &s.pops[idx].nodes[row];
        (n.sub.is_some(), n.id, n.enabled)
    });
    if !enabled {
        return;
    }
    if has_sub {
        open_child(idx, row);
        return;
    }
    ST.with_borrow_mut(|s| {
        s.picked = id as i32;
        s.done = true;
    });
    close_from(0);
}

unsafe fn key(vk: usize) {
    let v = vk as u32;
    let (cur, len, hot) = ST.with_borrow(|s| (s.cur, s.pops[s.cur].nodes.len(), s.pops[s.cur].hot));
    if v == VK_ESCAPE as u32 {
        close_from(0);
    } else if v == VK_RETURN as u32 {
        if hot >= 0 {
            pick(cur, hot as usize);
        }
    } else if v == VK_DOWN as u32 || v == VK_UP as u32 {
        let step = if v == VK_DOWN as u32 { 1 } else { -1 };
        let mut i = hot;
        for _ in 0..len {
            i = (i + step + len as i32) % len as i32;
            let sep = ST.with_borrow(|s| s.pops[cur].nodes[i as usize].sep);
            if !sep {
                break;
            }
        }
        ST.with_borrow_mut(|s| s.pops[cur].hot = i);
        draw(cur);
    } else if v == VK_RIGHT as u32 {
        if hot >= 0 {
            let sub = ST.with_borrow(|s| s.pops[cur].nodes[hot as usize].sub.is_some());
            if sub {
                open_child(cur, hot as usize);
            }
        }
    } else if v == VK_LEFT as u32 {
        if cur > 0 {
            let parent = ST.with_borrow(|s| s.pops[cur].parent);
            close_from(cur);
            ST.with_borrow_mut(|s| s.cur = parent.min(s.pops.len().saturating_sub(1)));
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            BeginPaint(hwnd, &mut ps);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            let mut pt = POINT { x: (lp & 0xffff) as i16 as i32, y: (lp >> 16) as i16 as i32 };
            ClientToScreen(hwnd, &mut pt);
            on_motion(pt.x, pt.y);
            0
        }
        // the root popup holds the capture: every click lands there and is routed by screen point
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let mut pt = POINT { x: (lp & 0xffff) as i16 as i32, y: (lp >> 16) as i16 as i32 };
            ClientToScreen(hwnd, &mut pt);
            match popup_at(pt.x, pt.y).and_then(|i| {
                let row = ST.with_borrow(|s| s.pops[i].row_at(pt.x - s.pops[i].x, pt.y - s.pops[i].y));
                (row >= 0).then_some((i, row as usize))
            }) {
                Some((i, row)) => pick(i, row),
                None => close_from(0),
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            key(wp);
            0
        }
        WM_CAPTURECHANGED => {
            // the capture is the menu's: losing it means a click went elsewhere, or the app lost the foreground
            close_from(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Shows the menu at the pointer, blocks until a row is picked or the menu is dismissed, and returns the picked id
/// (0: none).
pub unsafe fn track(owner: HWND, m: HMENU) -> i32 {
    let nodes = TREES.with_borrow_mut(|t| t.remove(&(m as isize))).unwrap_or_default();
    if nodes.is_empty() {
        DestroyMenu(m);
        return 0;
    }
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    ST.with_borrow_mut(|s| *s = State::new());
    if open_popup(nodes, pt.x, pt.y, usize::MAX, None).is_none() {
        DestroyMenu(m);
        return 0;
    }
    let root = ST.with_borrow(|s| s.pops[0].hwnd);
    SetForegroundWindow(root);
    SetCapture(root);
    let mut msg: MSG = std::mem::zeroed();
    while !ST.with_borrow(|s| s.done) {
        if GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) <= 0 {
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    ReleaseCapture();
    close_from(0);
    let picked = ST.with_borrow(|s| s.picked);
    if !owner.is_null() {
        SetForegroundWindow(owner);
    }
    DestroyMenu(m);
    TREES.with_borrow_mut(|t| t.clear()); // submenus the user never opened leave their lists behind
    picked
}
