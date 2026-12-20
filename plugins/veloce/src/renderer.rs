//! Direct3D 11 + DXGI composition swap chain + Direct2D + DirectWrite + DirectComposition.
//! Every COM call of the program is in this file, each wrapped in a small function; colors come only from `Palette`.

use crate::layout::Bounds;
use crate::palette::{Color, Palette};
use crate::scene::{Align, Font, Item, Paint, Scene, Weight};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, E_FAIL, GENERIC_READ, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEBUG_LEVEL_NONE,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_OPTIONS,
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
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2,
    IDXGISurface, IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapPaletteTypeMedianCut, WICBitmapUseAlpha, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows_numerics::{Matrix3x2, Vector2};
use windows::core::{Error, HSTRING, Interface, Result, w};

/// Whether a frame reached the screen.
#[derive(Debug, PartialEq)]
pub enum Frame {
    Shown,
    /// The GPU device was removed or reset: drop this renderer and create a new one.
    DeviceLost,
}

/// The GPU, Direct2D, DirectComposition and DirectWrite objects, shared by every window that draws with them (each
/// pill of the bar is a window of its own). Windows draw one after another on the UI thread, so one device context
/// serves them all: `begin` binds the window's target each time.
pub struct Gpu {
    dc: ID2D1DeviceContext,
    _d2d_device: ID2D1Device,
    dcomp: IDCompositionDevice,
    dxgi: IDXGIDevice,
    d3d: ID3D11Device,
    dwrite: IDWriteFactory,
    family: String,
    /// The installed icon font: Segoe Fluent Icons (Windows 11) or Segoe MDL2 Assets (Windows 10).
    icon_family: String,
    /// Text formats by (font, size in 1/100 px, weight); a window uses a handful.
    formats: RefCell<Vec<(Font, u32, Weight, IDWriteTextFormat)>>,
    /// Pictures by key (`Item::Image`): the dock's app icons.
    images: RefCell<HashMap<u64, ID2D1Bitmap1>>,
    wic: RefCell<Option<IWICImagingFactory>>,
}

impl Gpu {
    pub fn new(font_family: &str) -> Result<Rc<Gpu>> {
        let d3d = create_d3d_device()?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        let (d2d_device, dc) = create_d2d(&dxgi)?;
        // SAFETY: a composition device on a live DXGI device.
        let dcomp: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi)? };
        let dwrite = create_dwrite()?;
        let icon_family = icon_family(&dwrite);
        Ok(Rc::new(Gpu {
            dc,
            _d2d_device: d2d_device,
            dcomp,
            dxgi,
            d3d,
            dwrite,
            family: font_family.to_string(),
            icon_family,
            formats: RefCell::new(Vec::new()),
            images: RefCell::new(HashMap::new()),
            wic: RefCell::new(None),
        }))
    }

    fn format(&self, font: Font, size_px: f32, weight: Weight) -> Result<IDWriteTextFormat> {
        let key = (size_px.max(1.0) * 100.0).round() as u32;
        if let Ok(cache) = self.formats.try_borrow() {
            if let Some((.., f)) = cache.iter().find(|(fo, k, w, _)| *fo == font && *k == key && *w == weight) {
                return Ok(f.clone());
            }
        }
        let family = match font {
            Font::Ui => &self.family,
            Font::Icons => &self.icon_family,
        };
        let f = create_text_format(&self.dwrite, family, key as f32 / 100.0, weight)?;
        if let Ok(mut cache) = self.formats.try_borrow_mut() {
            cache.push((font, key, weight, f.clone()));
        }
        Ok(f)
    }

    /// Width of one line of text in pixels.
    pub fn measure(&self, text: &str, font: Font, size_px: f32, weight: Weight) -> Result<f32> {
        measure(&self.dwrite, &self.format(font, size_px, weight)?, text)
    }

    /// Forgets picture `key` (a tray icon that changed or went).
    pub fn remove_image(&self, key: u64) {
        if let Ok(mut m) = self.images.try_borrow_mut() {
            m.remove(&key);
        }
    }

    pub fn has_image(&self, key: u64) -> bool {
        self.images.try_borrow().is_ok_and(|m| m.contains_key(&key))
    }

    fn wic(&self) -> Result<IWICImagingFactory> {
        if let Some(f) = self.wic.try_borrow().ok().and_then(|w| w.clone()) {
            return Ok(f);
        }
        // SAFETY: an in-process COM object; COM is initialized on this (the UI) thread.
        let f: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
        if let Ok(mut w) = self.wic.try_borrow_mut() {
            *w = Some(f.clone());
        }
        Ok(f)
    }

    /// Keeps a 32-bit bitmap with alpha (what the shell's icon extraction gives) as picture `key`. The caller keeps
    /// owning `bitmap`.
    pub fn add_image_from_hbitmap(&self, key: u64, bitmap: HBITMAP) -> Result<()> {
        let wic = self.wic()?;
        // SAFETY: a live bitmap; WIC copies its pixels.
        let source: IWICBitmapSource = unsafe { wic.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapUseAlpha)?.cast()? };
        self.add_wic(key, &wic, &source)
    }

    /// Keeps a picture file (a Store app's PNG logo) as picture `key`.
    pub fn add_image_from_file(&self, key: u64, path: &std::path::Path) -> Result<()> {
        let wic = self.wic()?;
        // SAFETY: the path string outlives the call; WIC reads the first frame.
        let source: IWICBitmapSource = unsafe {
            let decoder = wic.CreateDecoderFromFilename(&HSTRING::from(path.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            decoder.GetFrame(0)?.cast()?
        };
        self.add_wic(key, &wic, &source)
    }

    /// Keeps an icon as picture `key`. The caller keeps owning `icon`.
    pub fn add_image_from_hicon(&self, key: u64, icon: HICON) -> Result<()> {
        let wic = self.wic()?;
        // SAFETY: a live icon; WIC copies its pixels.
        let source: IWICBitmapSource = unsafe { wic.CreateBitmapFromHICON(icon)?.cast()? };
        self.add_wic(key, &wic, &source)
    }

    fn add_wic(&self, key: u64, wic: &IWICImagingFactory, source: &IWICBitmapSource) -> Result<()> {
        // SAFETY: plain conversions of live WIC objects into a bitmap of this device.
        let bitmap = unsafe {
            let converter = wic.CreateFormatConverter()?;
            converter.Initialize(source, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            self.dc.CreateBitmapFromWicBitmap(&converter, Some(&props))?
        };
        if let Ok(mut m) = self.images.try_borrow_mut() {
            m.insert(key, bitmap);
        }
        Ok(())
    }
}

/// The swap chain and composition target of one window. Fields drop in order: the target bitmap first, the shared
/// GPU last, so nothing is released while something still uses it. The DirectComposition objects live as long as
/// this.
pub struct Renderer {
    target: Option<ID2D1Bitmap1>,
    swap_chain: IDXGISwapChain1,
    _visual: IDCompositionVisual,
    _comp_target: IDCompositionTarget,
    gpu: Rc<Gpu>,
}

impl Renderer {
    /// Builds the drawing surface of `hwnd`, a `WS_EX_NOREDIRECTIONBITMAP` window of `width` x `height` pixels.
    /// Only one renderer per window can exist: drop the old one first.
    pub fn new(gpu: &Rc<Gpu>, hwnd: HWND, width: u32, height: u32) -> Result<Renderer> {
        let swap_chain = create_swap_chain(&gpu.d3d, &gpu.dxgi, width.max(1), height.max(1))?;
        let target = create_target(&gpu.dc, &swap_chain)?;
        let (comp_target, visual) = create_composition(&gpu.dcomp, hwnd, &swap_chain)?;
        Ok(Renderer { target: Some(target), swap_chain, _visual: visual, _comp_target: comp_target, gpu: gpu.clone() })
    }

    /// A renderer with a GPU of its own (a flyout, which comes and goes).
    pub fn standalone(hwnd: HWND, width: u32, height: u32, font_family: &str) -> Result<Renderer> {
        Renderer::new(&Gpu::new(font_family)?, hwnd, width, height)
    }

    pub fn draw(&self, scene: &Scene, palette: &Palette, opacity: f32) -> Result<Frame> {
        self.draw_at(scene, palette, opacity, (0.0, 0.0))
    }

    /// Draws `scene` moved by `offset` (a pill window draws its part of the bar's scene), with every color's alpha
    /// times `opacity`, and presents. A lost device is reported as `Frame::DeviceLost`, not as an error.
    pub fn draw_at(&self, scene: &Scene, palette: &Palette, opacity: f32, offset: (f32, f32)) -> Result<Frame> {
        let Some(target) = &self.target else { return Err(Error::from(E_FAIL)) };
        let o = opacity.clamp(0.0, 1.0);
        let color = |p: Paint, alpha: f32| {
            let c = palette.paint(p);
            Color { a: c.a * alpha * o, ..c }
        };
        let dc = &self.gpu.dc;
        begin(dc, target, offset);
        let mut failed = None;
        for item in &scene.items {
            let r = match item {
                Item::Fill { bounds, radius, paint, alpha } => {
                    self.brush(color(*paint, *alpha)).map(|b| fill_rounded(dc, *bounds, *radius, &b))
                }
                Item::Stroke { bounds, radius, paint, width } => {
                    self.brush(color(*paint, 1.0)).map(|b| stroke_rounded(dc, *bounds, *radius, &b, *width))
                }
                Item::Circle { cx, cy, r, paint } => {
                    self.brush(color(*paint, 1.0)).map(|b| fill_circle(dc, *cx, *cy, *r, &b))
                }
                Item::Image { bounds, image } => {
                    if let Some(b) = self.gpu.images.try_borrow().ok().and_then(|m| m.get(image).cloned()) {
                        let rect = D2D_RECT_F { left: bounds.x, top: bounds.y, right: bounds.right(), bottom: bounds.bottom() };
                        // SAFETY: inside BeginDraw/EndDraw; a bitmap of this device.
                        unsafe { dc.DrawBitmap(&b, Some(&rect), o, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) };
                    }
                    Ok(())
                }
                Item::Text { bounds, text, font, size_px, weight, align, paint } => self.gpu.format(*font, *size_px, *weight).and_then(|f| {
                    let b = self.brush(color(*paint, 1.0))?;
                    let rect = D2D_RECT_F { left: bounds.x, top: bounds.y, right: bounds.right(), bottom: bounds.bottom() };
                    draw_text(dc, &f, text, rect, *align, &b)
                }),
            };
            if let Err(e) = r {
                failed = Some(e);
                break;
            }
        }
        // EndDraw always, even after a failed item, so the context is not left mid-frame.
        let ended = end(dc);
        if let Some(e) = failed {
            return Err(e);
        }
        if let Err(e) = ended {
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
        commit(&self.gpu.dcomp)?;
        Ok(Frame::Shown)
    }

    fn brush(&self, c: Color) -> Result<ID2D1SolidColorBrush> {
        // SAFETY: a live device context; the color is plain data.
        unsafe { self.gpu.dc.CreateSolidColorBrush(&d2d_color(c), None) }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // SAFETY: release the swap chain buffer from the context before the swap chain goes.
        unsafe { self.gpu.dc.SetTarget(None::<&ID2D1Image>) };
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
    dcomp: &IDCompositionDevice,
    hwnd: HWND,
    swap_chain: &IDXGISwapChain1,
) -> Result<(IDCompositionTarget, IDCompositionVisual)> {
    // SAFETY: a live window of this thread; the returned objects are kept by the caller for the window's lifetime.
    unsafe {
        let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
        let visual = dcomp.CreateVisual()?;
        visual.SetContent(swap_chain)?;
        target.SetRoot(&visual)?;
        dcomp.Commit()?;
        Ok((target, visual))
    }
}

/// The first installed of the Windows icon fonts; their code points for the bar's glyphs are the same.
fn icon_family(dwrite: &IDWriteFactory) -> String {
    const FAMILIES: [&str; 2] = ["Segoe Fluent Icons", "Segoe MDL2 Assets"];
    let mut collection = None;
    // SAFETY: out pointer to a local Option; no update check.
    if unsafe { dwrite.GetSystemFontCollection(&mut collection, false) }.is_ok() {
        if let Some(c) = collection {
            for name in FAMILIES {
                let (mut index, mut exists) = (0u32, false.into());
                // SAFETY: the HSTRING and the out values outlive the call.
                if unsafe { c.FindFamilyName(&HSTRING::from(name), &mut index, &mut exists) }.is_ok() && exists.as_bool() {
                    return name.to_string();
                }
            }
        }
    }
    FAMILIES[1].to_string()
}

fn create_dwrite() -> Result<IDWriteFactory> {
    // SAFETY: shared factory, no arguments to keep alive.
    unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
}

fn create_text_format(dwrite: &IDWriteFactory, family: &str, size_px: f32, weight: Weight) -> Result<IDWriteTextFormat> {
    // SAFETY: the HSTRING and the literal outlive the call. A missing family falls back inside DirectWrite.
    unsafe {
        let format = dwrite.CreateTextFormat(
            &HSTRING::from(family),
            None,
            if weight == Weight::Bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_MEDIUM },
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size_px.max(1.0),
            w!(""),
        )?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        // Text longer than its box ends in "…" (app names in the launcher grid, network names) instead of running on.
        let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
        let sign = dwrite.CreateEllipsisTrimmingSign(&format)?;
        format.SetTrimming(&trimming, &sign)?;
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

fn begin(dc: &ID2D1DeviceContext, target: &ID2D1Bitmap1, offset: (f32, f32)) {
    // SAFETY: the target belongs to this context's device; a transparent clear keeps the corners see-through.
    unsafe {
        dc.SetTarget(target);
        dc.BeginDraw();
        dc.SetTransform(&Matrix3x2::translation(offset.0, offset.1));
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

fn draw_text(
    dc: &ID2D1DeviceContext,
    format: &IDWriteTextFormat,
    text: &str,
    rect: D2D_RECT_F,
    align: Align,
    brush: &ID2D1SolidColorBrush,
) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let a = match align {
        Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
        Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
        Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
    };
    // SAFETY: inside BeginDraw/EndDraw; `wide` outlives the call. Formats are shared, so set the alignment each time.
    unsafe {
        format.SetTextAlignment(a)?;
        dc.DrawText(&wide, format, &rect, brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
    }
    Ok(())
}
