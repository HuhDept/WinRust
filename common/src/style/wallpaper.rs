//! The Caelestia style's colours from the wallpaper (Material You). Any program showing the style makes them, so they
//! work without the bar. They have their own per-user files, so colors.txt is never touched.

use super::{Style, caelestia_ini, palette::parse_colors, write_atomic_bytes};
use material_colors::{color::Rgb, quantize::{Quantizer, QuantizerCelebi}, score::Score, theme::ThemeBuilder};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, Once, atomic::{AtomicBool, Ordering::Relaxed}};
use std::time::{Duration, Instant};
use windows_sys::Win32::Graphics::GdiPlus as gp;
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};

const COLORS: &str = "caelestia-colors.txt";
const STAMP: &str = "caelestia-wallpaper.txt";

static KEPT: Mutex<Option<(Instant, [u32; 8])>> = Mutex::new(None);

fn env_file(var: &str, rest: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(|d| PathBuf::from(d).join(rest))
}

fn read_colors() -> [u32; 8] {
    parse_colors(&env_file("LOCALAPPDATA", COLORS).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
}

fn is_light(bg: u32) -> bool {
    bg != u32::MAX && (bg & 255) + ((bg >> 8) & 255) + ((bg >> 16) & 255) > 382
}

/// The saved colours (COLORREF, u32::MAX = none), read again after a second or a `reload`.
pub(super) fn colors() -> [u32; 8] {
    watch();
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, c)) = *kept {
        if at.elapsed().as_millis() < 1000 { return c; }
    }
    let c = read_colors();
    *kept = Some((Instant::now(), c));
    c
}

pub(super) fn light() -> bool {
    is_light(colors()[0])
}

pub(super) fn invalidate() {
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The first call makes the colours at once, so the first paint has them. A thread then follows the wallpaper and
/// `mode=`, and tells every WinRust window when the colours change.
fn watch() {
    static ONCE: Once = Once::new();
    if cfg!(test) { return; }
    ONCE.call_once(|| {
        static CHANGED: AtomicBool = AtomicBool::new(false);
        CHANGED.store(refresh().is_some_and(|r| r.changed), Relaxed);
        std::thread::spawn(|| loop {
            // posted from here: `broadcast` reads the palette, which must not happen inside the first call
            if CHANGED.swap(false, Relaxed) {
                super::broadcast();
            }
            std::thread::sleep(Duration::from_secs(2));
            if super::style() == Style::Caelestia || super::caelestia() {
                CHANGED.store(refresh().is_some_and(|r| r.changed), Relaxed);
            }
        });
    });
}

/// What `refresh` found: `stamp` names the wallpaper and mode the saved colours were made from.
pub struct Scheme {
    pub stamp: String,
    pub light: bool,
    pub changed: bool,
}

/// Makes the colours again if the wallpaper or the mode changed. None = there is no readable wallpaper.
pub fn refresh() -> Option<Scheme> {
    static BUSY: Mutex<()> = Mutex::new(());
    let _busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: GDI+ and SystemParametersInfoW get buffers and handles owned here
    let path = unsafe { wallpaper() }?;
    let meta = std::fs::metadata(&path).ok()?;
    let mode = caelestia_ini::path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| caelestia_ini::value(&t, "mode"));
    let chosen = match mode.as_deref() { Some("light") => Some(true), Some("dark") => Some(false), _ => None };
    let stamp = format!("{}|{}|{:?}|{chosen:?}|m3", path.display(), meta.len(), meta.modified().ok());
    let seen = env_file("LOCALAPPDATA", STAMP)?;
    let file = env_file("LOCALAPPDATA", COLORS)?;
    if file.is_file() && std::fs::read_to_string(&seen).is_ok_and(|s| s == stamp) {
        return Some(Scheme { stamp, light: is_light(read_colors()[0]), changed: false });
    }
    let pixels = unsafe { sample(&path) }?;
    let (light, colors) = palette(&pixels, chosen);
    let names = ["bg", "line", "hover", "active", "accent", "text", "dim"];
    let text: String = names.iter().zip(colors).map(|(n, c)| format!("{n}={c:06X}\n")).collect();
    write_atomic_bytes(&file, text.as_bytes()).ok()?;
    let _ = write_atomic_bytes(&seen, stamp.as_bytes());
    invalidate();
    Some(Scheme { stamp, light, changed: true })
}

unsafe fn wallpaper() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr().cast(), 0) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let path = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
    if n > 0 && path.is_file() {
        return Some(path);
    }
    env_file("APPDATA", r"Microsoft\Windows\Themes\TranscodedWallpaper").filter(|p| p.is_file())
}

/// The picture shrunk to 64 x 64, as 0xAARRGGBB.
unsafe fn sample(path: &Path) -> Option<Vec<u32>> {
    static START: Once = Once::new();
    const ARGB32: i32 = 0x26200A;
    let name: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    unsafe {
        START.call_once(|| {
            let mut token = 0;
            let input = gp::GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
            gp::GdiplusStartup(&mut token, &input, null_mut());
        });
        let mut source: *mut gp::GpBitmap = null_mut();
        if gp::GdipCreateBitmapFromFile(name.as_ptr(), &mut source) != 0 {
            return None;
        }
        let mut small: *mut gp::GpBitmap = null_mut();
        let mut g: *mut gp::GpGraphics = null_mut();
        gp::GdipCreateBitmapFromScan0(64, 64, 0, ARGB32, null(), &mut small);
        gp::GdipGetImageGraphicsContext(small.cast(), &mut g);
        let drawn = gp::GdipDrawImageRectI(g, source.cast(), 0, 0, 64, 64) == 0;
        let mut pixels = vec![0u32; 64 * 64];
        for (i, p) in pixels.iter_mut().enumerate() {
            gp::GdipBitmapGetPixel(small, (i % 64) as i32, (i / 64) as i32, p);
        }
        gp::GdipDeleteGraphics(g);
        gp::GdipDisposeImage(small.cast());
        gp::GdipDisposeImage(source.cast());
        drawn.then_some(pixels)
    }
}

/// (light theme, [bg, line, hover, active, accent, text, dim] as 0xRRGGBB): Material You, as Caelestia does it.
fn palette(pixels: &[u32], chosen: Option<bool>) -> (bool, [u32; 7]) {
    let channel = |p: u32, s: u32| ((p >> s) & 255) as u8;
    let colours: Vec<Rgb> = pixels.iter().map(|&p| Rgb::new(channel(p, 16), channel(p, 8), channel(p, 0))).collect();
    let brightness: f32 = colours.iter().map(|c| 0.299 * f32::from(c.red) + 0.587 * f32::from(c.green) + 0.114 * f32::from(c.blue)).sum();
    let light = chosen.unwrap_or(brightness / (colours.len().max(1) as f32 * 255.0) > 0.55);
    let counted = QuantizerCelebi::quantize(&colours, 128).color_to_count;
    let source = Score::score(&counted, None, None, Some(false)).first().copied().unwrap_or(Rgb::new(0x42, 0x85, 0xF4));
    let schemes = ThemeBuilder::with_source(source).build().schemes;
    let s = if light { schemes.light } else { schemes.dark };
    let hex = |c: Rgb| u32::from(c.red) << 16 | u32::from(c.green) << 8 | u32::from(c.blue);
    (light, [s.surface, s.outline_variant, s.surface_container, s.surface_container_high, s.primary, s.on_surface, s.on_surface_variant].map(hex))
}
