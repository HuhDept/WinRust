//! Live Windows desktop wallpaper loader & 6-level 4x4 Gaussian tent mipmap pyramid.
//! Decodes the user's wallpaper via built-in Windows GDI+ matching exact WallpaperStyle fit.

use crate::gdi::{ensure_gdip, wide};
use std::fs;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::result::Result::Ok;
use std::sync::{Arc, Mutex, OnceLock};
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SPI_GETDESKWALLPAPER, SystemParametersInfoW,
};

const PIXEL_FORMAT_24BPP_RGB: i32 = 0x0002_1808;

pub struct MipLevel {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

pub struct WallpaperPyramid {
    pub vx: i32,
    pub vy: i32,
    pub vw: usize,
    pub vh: usize,
    pub levels: Vec<MipLevel>,
}

struct Cache {
    sig: String,
    pyramid: Option<Arc<WallpaperPyramid>>,
}

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

fn cache() -> &'static Mutex<Cache> {
    CACHE.get_or_init(|| Mutex::new(Cache { sig: String::new(), pyramid: None }))
}

pub fn current_pyramid() -> Arc<WallpaperPyramid> {
    let sig = wallpaper_signature();
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    if guard.sig == sig {
        if let Some(p) = guard.pyramid.as_ref() {
            return p.clone();
        }
    }
    let p = Arc::new(build_pyramid());
    guard.sig = sig;
    guard.pyramid = Some(p.clone());
    p
}

pub fn check_changed() -> bool {
    let sig = wallpaper_signature();
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    if guard.pyramid.is_some() && guard.sig == sig {
        return false;
    }
    guard.pyramid = Some(Arc::new(build_pyramid()));
    guard.sig = sig;
    true
}

fn reg_sz(subkey: &str, name: &str) -> String {
    let sk = wide(subkey);
    let vn = wide(name);
    let mut buf = [0u16; 520];
    let mut bytes = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sk.as_ptr(),
            vn.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if rc != 0 {
        return String::new();
    }
    let len = ((bytes as usize) / 2).saturating_sub(1);
    String::from_utf16_lossy(&buf[..len]).trim_end_matches('\0').to_string()
}

fn resolve_wallpaper_path() -> String {
    let mut buf = [0u16; 520];
    let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr().cast(), 0) };
    if ok != 0 {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let p = String::from_utf16_lossy(&buf[..end]);
        if !p.is_empty() && PathBuf::from(&p).is_file() {
            return p;
        }
    }
    let reg = reg_sz(r"Control Panel\Desktop", "WallPaper");
    if !reg.is_empty() && PathBuf::from(&reg).is_file() {
        return reg;
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let tc = PathBuf::from(appdata).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
        if tc.is_file() {
            return tc.to_string_lossy().into_owned();
        }
    }
    String::new()
}

fn wallpaper_signature() -> String {
    let path = resolve_wallpaper_path();
    let style = reg_sz(r"Control Panel\Desktop", "WallpaperStyle");
    let tile = reg_sz(r"Control Panel\Desktop", "TileWallpaper");
    let bg = reg_sz(r"Control Panel\Colors", "Background");
    let mtime = fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let (vx, vy, vw, vh) = virtual_bounds();
    format!("{path}|{mtime}|{style}|{tile}|{bg}|{vx},{vy},{vw}x{vh}")
}

fn virtual_bounds() -> (i32, i32, usize, usize) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(64) as usize;
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(64) as usize;
        (vx, vy, vw, vh)
    }
}

fn parse_bg_color() -> u32 {
    let s = reg_sz(r"Control Panel\Colors", "Background");
    let nums: Vec<u8> = s.split_whitespace().filter_map(|p| p.parse::<u8>().ok()).collect();
    if nums.len() >= 3 {
        0xFF00_0000 | ((nums[0] as u32) << 16) | ((nums[1] as u32) << 8) | (nums[2] as u32)
    } else {
        0xFF0C_0E14
    }
}

fn build_pyramid() -> WallpaperPyramid {
    ensure_gdip();
    let (vx, vy, vw, vh) = virtual_bounds();
    let style = reg_sz(r"Control Panel\Desktop", "WallpaperStyle");
    let tile = reg_sz(r"Control Panel\Desktop", "TileWallpaper");
    let path = resolve_wallpaper_path();
    let bg_argb = parse_bg_color();

    let mut rgb0 = vec![0u8; vw * vh * 3];
    let (br, bg, bb) = (((bg_argb >> 16) & 255) as u8, ((bg_argb >> 8) & 255) as u8, (bg_argb & 255) as u8);
    for px in rgb0.chunks_exact_mut(3) {
        px[0] = br;
        px[1] = bg;
        px[2] = bb;
    }

    unsafe {
        let mut canvas: *mut GpBitmap = null_mut();
        if GdipCreateBitmapFromScan0(vw as i32, vh as i32, 0, PIXEL_FORMAT_24BPP_RGB, null_mut(), &mut canvas) == 0
            && !canvas.is_null()
        {
            let mut g: *mut GpGraphics = null_mut();
            if GdipGetImageGraphicsContext(canvas.cast(), &mut g) == 0 && !g.is_null() {
                GdipGraphicsClear(g, bg_argb);
                GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);

                if !path.is_empty() {
                    let wp = wide(&path);
                    let mut img: *mut GpImage = null_mut();
                    if GdipLoadImageFromFile(wp.as_ptr(), &mut img) == 0 && !img.is_null() {
                        let (mut iw, mut ih) = (0u32, 0u32);
                        GdipGetImageWidth(img, &mut iw);
                        GdipGetImageHeight(img, &mut ih);
                        if iw > 0 && ih > 0 {
                            draw_fitted(g, img, iw as f32, ih as f32, vw as f32, vh as f32, &style, &tile);
                        }
                        GdipDisposeImage(img);
                    }
                }
                GdipDeleteGraphics(g);
            }

            let rect = Rect { X: 0, Y: 0, Width: vw as i32, Height: vh as i32 };
            let mut bd: BitmapData = std::mem::zeroed();
            if GdipBitmapLockBits(canvas, &rect, ImageLockModeRead as u32, PIXEL_FORMAT_24BPP_RGB, &mut bd) == 0 {
                let stride = bd.Stride.unsigned_abs() as usize;
                let scan0 = bd.Scan0 as *const u8;
                if !scan0.is_null() {
                    for y in 0..vh {
                        let srow = std::slice::from_raw_parts(scan0.add(y * stride), vw * 3);
                        let drow = &mut rgb0[y * vw * 3..(y + 1) * vw * 3];
                        for x in 0..vw {
                            let i = x * 3;
                            drow[i] = srow[i + 2];
                            drow[i + 1] = srow[i + 1];
                            drow[i + 2] = srow[i];
                        }
                    }
                }
                GdipBitmapUnlockBits(canvas, &mut bd);
            }
            GdipDisposeImage(canvas.cast());
        }
    }

    let mut levels = Vec::with_capacity(6);
    levels.push(MipLevel { w: vw, h: vh, rgb: rgb0 });
    for _ in 1..6 {
        let next = downsample_tent(levels.last().unwrap());
        levels.push(next);
    }
    WallpaperPyramid { vx, vy, vw, vh, levels }
}

unsafe fn draw_fitted(
    g: *mut GpGraphics,
    img: *mut GpImage,
    iw: f32,
    ih: f32,
    dw: f32,
    dh: f32,
    style: &str,
    tile: &str,
) {
    let (rx, ry, rw, rh) = match style {
        "2" => (0.0, 0.0, dw, dh),
        "6" => {
            let sc = (dw / iw).min(dh / ih);
            let (rw, rh) = (iw * sc, ih * sc);
            ((dw - rw) * 0.5, (dh - rh) * 0.5, rw, rh)
        }
        "0" if tile != "1" => ((dw - iw) * 0.5, (dh - ih) * 0.5, iw, ih),
        _ => {
            let sc = (dw / iw).max(dh / ih);
            let (rw, rh) = (iw * sc, ih * sc);
            ((dw - rw) * 0.5, (dh - rh) * 0.5, rw, rh)
        }
    };
    unsafe {
        GdipDrawImageRectRect(g, img, rx, ry, rw, rh, 0.0, 0.0, iw, ih, UnitPixel, null(), 0, null_mut());
    }
}

fn downsample_tent(src: &MipLevel) -> MipLevel {
    let (sw, sh) = (src.w, src.h);
    let dw = (sw / 2).max(1);
    let dh = (sh / 2).max(1);
    let mut dst = vec![0u8; dw * dh * 3];
    let s = &src.rgb;

    for y in 0..dh {
        let sy = y * 2;
        let ys = [
            sy.saturating_sub(1),
            sy.min(sh - 1),
            (sy + 1).min(sh - 1),
            (sy + 2).min(sh - 1),
        ];
        let wy = [1u32, 3, 3, 1];
        for x in 0..dw {
            let sx = x * 2;
            let xs = [
                sx.saturating_sub(1),
                sx.min(sw - 1),
                (sx + 1).min(sw - 1),
                (sx + 2).min(sw - 1),
            ];
            let wx = [1u32, 3, 3, 1];
            let mut acc = [0u32; 3];
            for (ry, &yy) in ys.iter().enumerate() {
                let row = yy * sw;
                for (rx, &xx) in xs.iter().enumerate() {
                    let w = wy[ry] * wx[rx];
                    let idx = (row + xx) * 3;
                    acc[0] += s[idx] as u32 * w;
                    acc[1] += s[idx + 1] as u32 * w;
                    acc[2] += s[idx + 2] as u32 * w;
                }
            }
            let di = (y * dw + x) * 3;
            dst[di] = ((acc[0] + 32) >> 6) as u8;
            dst[di + 1] = ((acc[1] + 32) >> 6) as u8;
            dst[di + 2] = ((acc[2] + 32) >> 6) as u8;
        }
    }
    MipLevel { w: dw, h: dh, rgb: dst }
}
