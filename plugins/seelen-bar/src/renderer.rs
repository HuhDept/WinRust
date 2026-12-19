//! Direct3D 11 + DXGI composition swap chain + Direct2D + DirectWrite + DirectComposition.
//! Every COM call of the program is in this file, each wrapped in a small function; colors come only from `Palette`.

use crate::layout::{BarLayout, Bounds};
use crate::palette::{Color, Palette};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, E_FAIL, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEBUG_LEVEL_NONE,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_OPTIONS,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory,
    ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, ID2D1Image,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2,
    IDXGISurface, IDXGISwapChain1,
};
use windows_numerics::Vector2;
use windows::core::{Error, HSTRING, Interface, Result, w};

/// What one pill shows: an optional colored dot, then a line of text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PillContent {
    pub text: String,
    pub dot: Option<Color>,
    /// Text in `text.muted` instead of `text.primary`.
    pub muted: bool,
    /// Measure this text instead of `text`, so a changing value (the clock) does not resize its pill.
    pub width_template: Option<String>,
}

/// Pointer state the pills reflect.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
}

/// Whether a frame reached the screen.
#[derive(Debug, PartialEq)]
pub enum Frame {
    Shown,
    /// The GPU device was removed or reset: drop this renderer and create a new one.
    DeviceLost,
}

/// GPU and text resources of one bar window. Fields drop in order: the target bitmap first, DirectComposition last
/// but one, so nothing is released while something still uses it. The DirectComposition objects live as long as this.
pub struct Renderer {
    target: Option<ID2D1Bitmap1>,
    dc: ID2D1DeviceContext,
    _d2d_device: ID2D1Device,
    swap_chain: IDXGISwapChain1,
    _visual: IDCompositionVisual,
    _comp_target: IDCompositionTarget,
    dcomp: IDCompositionDevice,
    _d3d: ID3D11Device,
    dwrite: IDWriteFactory,
    format: IDWriteTextFormat,
    scale: f32,
}

impl Renderer {
    /// Builds everything for `hwnd`, a `WS_EX_NOREDIRECTIONBITMAP` window of `width` x `height` pixels.
    /// Only one renderer per window can exist: drop the old one first.
    pub fn new(hwnd: HWND, width: u32, height: u32, palette: &Palette, scale: f32) -> Result<Renderer> {
        let d3d = create_d3d_device()?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        let swap_chain = create_swap_chain(&d3d, &dxgi, width.max(1), height.max(1))?;
        let (d2d_device, dc) = create_d2d(&dxgi)?;
        let target = create_target(&dc, &swap_chain)?;
        let (dcomp, comp_target, visual) = create_composition(&dxgi, hwnd, &swap_chain)?;
        let dwrite = create_dwrite()?;
        let format = create_text_format(&dwrite, &palette.text.font_family, palette.text.font_size * scale)?;
        Ok(Renderer {
            target: Some(target),
            dc,
            _d2d_device: d2d_device,
            swap_chain,
            _visual: visual,
            _comp_target: comp_target,
            dcomp,
            _d3d: d3d,
            dwrite,
            format,
            scale,
        })
    }

    fn dot_space(&self) -> (f32, f32) {
        let radius = (3.0 * self.scale).round();
        (radius, 2.0 * radius + (6.0 * self.scale).round())
    }

    /// Width of a pill's content in pixels (dot included), without the pill's padding.
    pub fn content_width(&self, item: &PillContent) -> Result<f32> {
        let mut w = measure(&self.dwrite, &self.format, &item.text)?;
        if let Some(t) = &item.width_template {
            w = w.max(measure(&self.dwrite, &self.format, t)?);
        }
        if item.dot.is_some() {
            w += self.dot_space().1;
        }
        Ok(w.ceil())
    }

    /// Draws the three pills and presents. A lost device is reported as `Frame::DeviceLost`, not as an error.
    pub fn draw(&self, layout: &BarLayout, palette: &Palette, items: &[PillContent; 3], ptr: Pointer) -> Result<Frame> {
        let Some(target) = &self.target else { return Err(Error::from(E_FAIL)) };
        let s = &palette.surface;
        let fill = self.brush(s.bar_bg)?;
        let hover = self.brush(s.item_hover)?;
        let active = self.brush(s.item_active)?;
        let border = self.brush(s.border)?;
        let primary = self.brush(palette.text.primary)?;
        let muted = self.brush(palette.text.muted)?;
        let stroke = (palette.layout.border_width * self.scale).max(0.0);
        let (dot_r, dot_w) = self.dot_space();

        begin(&self.dc, target);
        for (i, (b, item)) in layout.pills.iter().zip(items).enumerate() {
            fill_rounded(&self.dc, *b, layout.radius, &fill);
            if ptr.pressed == Some(i) {
                fill_rounded(&self.dc, *b, layout.radius, &active);
            } else if ptr.hover == Some(i) {
                fill_rounded(&self.dc, *b, layout.radius, &hover);
            }
            if stroke > 0.0 {
                // Half the stroke inside: a 1px line lands on pixel centres (x + 0.5) and stays crisp.
                let h = stroke / 2.0;
                let inner = Bounds { x: b.x + h, y: b.y + h, w: b.w - stroke, h: b.h - stroke };
                stroke_rounded(&self.dc, inner, (layout.radius - h).max(0.0), &border, stroke);
            }
            let content_w = self.content_width(item)?;
            let mut x = b.x + ((b.w - content_w) / 2.0).max(layout.pad_x.min(b.w / 2.0)).round();
            if let Some(c) = item.dot {
                let dot = self.brush(c)?;
                fill_circle(&self.dc, x + dot_r, b.y + b.h / 2.0, dot_r, &dot);
                x += dot_w;
            }
            let rect = D2D_RECT_F { left: x, top: b.y, right: b.right(), bottom: b.bottom() };
            draw_text(&self.dc, &self.format, &item.text, rect, if item.muted { &muted } else { &primary });
        }
        if let Err(e) = end(&self.dc) {
            if e.code() == D2DERR_RECREATE_TARGET {
                return Ok(Frame::DeviceLost);
            }
            return Err(e);
        }
        let hr = present(&self.swap_chain);
        if hr == DXGI_ERROR_DEVICE_REMOVED || hr == DXGI_ERROR_DEVICE_RESET {
            return Ok(Frame::DeviceLost);
        }
        hr.ok()?;
        commit(&self.dcomp)?;
        Ok(Frame::Shown)
    }

    fn brush(&self, c: Color) -> Result<ID2D1SolidColorBrush> {
        // SAFETY: a live device context; the color is plain data.
        unsafe { self.dc.CreateSolidColorBrush(&d2d_color(c), None) }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // SAFETY: release the swap chain buffer from the context before the swap chain goes.
        unsafe { self.dc.SetTarget(None::<&ID2D1Image>) };
        self.target = None;
    }
}

fn d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}

fn rounded(b: Bounds, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left: b.x, top: b.y, right: b.right(), bottom: b.bottom() },
        radiusX: radius,
        radiusY: radius,
    }
}

/// Hardware first, then WARP (software), so the bar also runs in VMs and on machines without a usable GPU.
fn create_d3d_device() -> Result<ID3D11Device> {
    let mut last = Error::from(E_FAIL);
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        match d3d_device(driver) {
            Ok(d) => return Ok(d),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn d3d_device(driver: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut device = None;
    // SAFETY: out pointer to a local Option; no adapter, default feature levels.
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }
    device.ok_or_else(|| Error::from(E_FAIL))
}

fn create_swap_chain(d3d: &ID3D11Device, dxgi: &IDXGIDevice, width: u32, height: u32) -> Result<IDXGISwapChain1> {
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    // SAFETY: the factory of the device's own adapter; desc outlives the call.
    unsafe {
        let adapter: IDXGIAdapter = dxgi.GetAdapter()?;
        let factory: IDXGIFactory2 = adapter.GetParent()?;
        factory.CreateSwapChainForComposition(d3d, &desc, None)
    }
}

fn create_d2d(dxgi: &IDXGIDevice) -> Result<(ID2D1Device, ID2D1DeviceContext)> {
    let options = D2D1_FACTORY_OPTIONS { debugLevel: D2D1_DEBUG_LEVEL_NONE };
    // SAFETY: plain factory and device creation on a live DXGI device.
    unsafe {
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, Some(&options))?;
        let device = factory.CreateDevice(dxgi)?;
        let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        // Layout is in physical pixels: draw 1 unit = 1 pixel.
        dc.SetDpi(96.0, 96.0);
        // ClearType needs an opaque target; this one is transparent, so grayscale.
        dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        Ok((device, dc))
    }
}

/// Binds the swap chain's back buffer as the context's target.
fn create_target(dc: &ID2D1DeviceContext, swap_chain: &IDXGISwapChain1) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        ..Default::default()
    };
    // SAFETY: buffer 0 of a live swap chain; props outlive the call.
    unsafe {
        let surface: IDXGISurface = swap_chain.GetBuffer(0)?;
        let bitmap = dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
        dc.SetTarget(&bitmap);
        Ok(bitmap)
    }
}

fn create_composition(
    dxgi: &IDXGIDevice,
    hwnd: HWND,
    swap_chain: &IDXGISwapChain1,
) -> Result<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)> {
    // SAFETY: a live window of this thread; the returned objects are kept by the caller for the window's lifetime.
    unsafe {
        let dcomp: IDCompositionDevice = DCompositionCreateDevice(dxgi)?;
        let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
        let visual = dcomp.CreateVisual()?;
        visual.SetContent(swap_chain)?;
        target.SetRoot(&visual)?;
        dcomp.Commit()?;
        Ok((dcomp, target, visual))
    }
}

fn create_dwrite() -> Result<IDWriteFactory> {
    // SAFETY: shared factory, no arguments to keep alive.
    unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
}

fn create_text_format(dwrite: &IDWriteFactory, family: &str, size_px: f32) -> Result<IDWriteTextFormat> {
    // SAFETY: the HSTRING and the literal outlive the call. A missing family falls back inside DirectWrite.
    unsafe {
        let format = dwrite.CreateTextFormat(
            &HSTRING::from(family),
            None,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size_px.max(1.0),
            w!(""),
        )?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(format)
    }
}

fn measure(dwrite: &IDWriteFactory, format: &IDWriteTextFormat, text: &str) -> Result<f32> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut m = DWRITE_TEXT_METRICS::default();
    // SAFETY: `wide` and `m` outlive the calls.
    unsafe {
        let layout = dwrite.CreateTextLayout(&wide, format, 100_000.0, 10_000.0)?;
        layout.GetMetrics(&mut m)?;
    }
    Ok(m.widthIncludingTrailingWhitespace)
}

fn begin(dc: &ID2D1DeviceContext, target: &ID2D1Bitmap1) {
    // SAFETY: the target belongs to this context; a transparent clear keeps the gaps see-through.
    unsafe {
        dc.SetTarget(target);
        dc.BeginDraw();
        dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
    }
}

fn end(dc: &ID2D1DeviceContext) -> Result<()> {
    // SAFETY: paired with `begin`.
    unsafe { dc.EndDraw(None, None) }
}

fn present(swap_chain: &IDXGISwapChain1) -> windows::core::HRESULT {
    // SAFETY: vsync'd present of the frame just drawn.
    unsafe { swap_chain.Present(1, DXGI_PRESENT(0)) }
}

fn commit(dcomp: &IDCompositionDevice) -> Result<()> {
    // SAFETY: a live composition device.
    unsafe { dcomp.Commit() }
}

fn fill_rounded(dc: &ID2D1DeviceContext, b: Bounds, radius: f32, brush: &ID2D1SolidColorBrush) {
    // SAFETY: inside BeginDraw/EndDraw; errors surface at EndDraw.
    unsafe { dc.FillRoundedRectangle(&rounded(b, radius), brush) }
}

fn stroke_rounded(dc: &ID2D1DeviceContext, b: Bounds, radius: f32, brush: &ID2D1SolidColorBrush, width: f32) {
    // SAFETY: inside BeginDraw/EndDraw; errors surface at EndDraw.
    unsafe { dc.DrawRoundedRectangle(&rounded(b, radius), brush, width, None) }
}

fn fill_circle(dc: &ID2D1DeviceContext, cx: f32, cy: f32, r: f32, brush: &ID2D1SolidColorBrush) {
    let e = D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r };
    // SAFETY: inside BeginDraw/EndDraw; errors surface at EndDraw.
    unsafe { dc.FillEllipse(&e, brush) }
}

fn draw_text(dc: &ID2D1DeviceContext, format: &IDWriteTextFormat, text: &str, rect: D2D_RECT_F, brush: &ID2D1SolidColorBrush) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: inside BeginDraw/EndDraw; `wide` outlives the call.
    unsafe {
        dc.DrawText(&wide, format, &rect, brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL)
    }
}
