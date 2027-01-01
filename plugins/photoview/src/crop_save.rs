//! Rotated bilinear crop sampling and WIC image encoding.
use crate::{APP, BG, decode::{self, Img}, wide};
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::GENERIC_WRITE,
        Graphics::Imaging::*,
        System::Com::*,
    },
    core::*,
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Controls::Dialogs::{GetSaveFileNameW, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW},
        WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW},
    },
};
use winrust_common::{tr, trf};

/// Crop rectangle in image-pixel coordinates, rotated clockwise by `angle` radians around `(cx, cy)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct CropRect {
    pub(crate) cx: f64,
    pub(crate) cy: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
    pub(crate) angle: f64,
}

impl CropRect {
    /// Four corners in image-pixel coordinates: NW, NE, SE, SW.
    pub(crate) fn corners(self) -> [(f64, f64); 4] {
        let (c, s) = (self.angle.cos(), self.angle.sin());
        let (hw, hh) = (self.w * 0.5, self.h * 0.5);
        [
            (self.cx - hw * c + hh * s, self.cy - hw * s - hh * c),
            (self.cx + hw * c + hh * s, self.cy + hw * s - hh * c),
            (self.cx + hw * c - hh * s, self.cy + hw * s + hh * c),
            (self.cx - hw * c - hh * s, self.cy - hw * s + hh * c),
        ]
    }

    /// Maps an image point into crop-local coordinates `(lx, ly)` centered at `(0, 0)`.
    pub(crate) fn to_local(self, ix: f64, iy: f64) -> (f64, f64) {
        let (dx, dy) = (ix - self.cx, iy - self.cy);
        let (c, s) = (self.angle.cos(), self.angle.sin());
        (dx * c + dy * s, -dx * s + dy * c)
    }

    /// Clips an axis-aligned rectangle to `[0, img_w] x [0, img_h]`; rotated rectangles are kept as drawn.
    pub(crate) fn normalized(self, img_w: i32, img_h: i32) -> Option<Self> {
        if !self.cx.is_finite() || !self.cy.is_finite() || !self.w.is_finite() || !self.h.is_finite() || !self.angle.is_finite() || self.w < 1.0 || self.h < 1.0 || img_w <= 0 || img_h <= 0 {
            return None;
        }
        if self.angle.abs() < 1e-4 {
            let x0 = (self.cx - self.w * 0.5).clamp(0.0, img_w as f64);
            let y0 = (self.cy - self.h * 0.5).clamp(0.0, img_h as f64);
            let x1 = (self.cx + self.w * 0.5).clamp(0.0, img_w as f64);
            let y1 = (self.cy + self.h * 0.5).clamp(0.0, img_h as f64);
            let (w, h) = (x1 - x0, y1 - y0);
            if w < 1.0 || h < 1.0 {
                return None;
            }
            return Some(Self { cx: (x0 + x1) * 0.5, cy: (y0 + y1) * 0.5, w, h, angle: 0.0 });
        }
        Some(self)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SaveFormat {
    Png,
    Jpeg,
    Bmp,
    Tiff,
}

impl SaveFormat {
    pub(crate) fn from_path(path: &Path) -> Self {
        match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("jpg" | "jpeg") => Self::Jpeg,
            Some("bmp") => Self::Bmp,
            Some("tif" | "tiff") => Self::Tiff,
            _ => Self::Png,
        }
    }

    pub(crate) const fn supports_alpha(self) -> bool {
        matches!(self, Self::Png | Self::Tiff)
    }

    const fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Bmp => "bmp",
            Self::Tiff => "tif",
        }
    }

    const fn filter_index(self) -> u32 {
        match self {
            Self::Png => 1,
            Self::Jpeg => 2,
            Self::Bmp => 3,
            Self::Tiff => 4,
        }
    }

    fn container_guid(self) -> GUID {
        match self {
            Self::Png => GUID_ContainerFormatPng,
            Self::Jpeg => GUID_ContainerFormatJpeg,
            Self::Bmp => GUID_ContainerFormatBmp,
            Self::Tiff => GUID_ContainerFormatTiff,
        }
    }
}

/// Samples `rect` from `src` (top-down BGRA or PBGRA) using bilinear interpolation.
/// Out-of-bounds pixels become transparent when `keep_alpha` is true, or opaque `fill_bgr` otherwise.
pub(crate) fn sample_rotated(src: &Img, rect: CropRect, keep_alpha: bool, fill_bgr: [u8; 3]) -> Option<Img> {
    let norm = rect.normalized(src.w, src.h)?;
    let out_w = (norm.w.round() as i32).max(1);
    let out_h = (norm.h.round() as i32).max(1);
    if (out_w as u64) * (out_h as u64) > decode::MAX_PIXELS {
        return None;
    }
    let (cos_a, sin_a) = (norm.angle.cos(), norm.angle.sin());
    let (hw, hh) = (out_w as f64 * 0.5, out_h as f64 * 0.5);
    let (sw, sh) = (src.w as usize, src.h as usize);
    let mut out = vec![0u8; out_w as usize * out_h as usize * 4];
    let oob = if keep_alpha { [0, 0, 0, 0] } else { [fill_bgr[0], fill_bgr[1], fill_bgr[2], 255] };

    for dy in 0..out_h as usize {
        let ly = (dy as f64 + 0.5) - hh;
        for dx in 0..out_w as usize {
            let lx = (dx as f64 + 0.5) - hw;
            let sx = norm.cx + lx * cos_a - ly * sin_a - 0.5;
            let sy = norm.cy + lx * sin_a + ly * cos_a - 0.5;
            let dst = (dy * out_w as usize + dx) * 4;
            if sx < -0.5 || sy < -0.5 || sx > src.w as f64 - 0.5 || sy > src.h as f64 - 0.5 {
                out[dst..dst + 4].copy_from_slice(&oob);
                continue;
            }
            let cx = sx.clamp(0.0, (src.w - 1) as f64);
            let cy = sy.clamp(0.0, (src.h - 1) as f64);
            let x0 = cx.floor() as usize;
            let y0 = cy.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let y1 = (y0 + 1).min(sh - 1);
            let fx = cx - x0 as f64;
            let fy = cy - y0 as f64;
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;
            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;
            for c in 0..4 {
                let v = src.bgra[i00 + c] as f64 * w00
                    + src.bgra[i10 + c] as f64 * w10
                    + src.bgra[i01 + c] as f64 * w01
                    + src.bgra[i11 + c] as f64 * w11;
                out[dst + c] = v.round().clamp(0.0, 255.0) as u8;
            }
            if !keep_alpha {
                out[dst + 3] = 255;
            }
        }
    }
    Some(Img { w: out_w, h: out_h, bgra: out })
}

/// Suggests a default save path like `<stem>_crop.<ext>` in the same folder.
pub(crate) fn suggested_path(source: &Path) -> PathBuf {
    let fmt = SaveFormat::from_path(source);
    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let file_name = format!("{stem}_crop.{}", fmt.ext());
    source.parent().map_or_else(|| PathBuf::from(&file_name), |d| d.join(&file_name))
}

fn choose_save_path(owner: HWND, source: &Path) -> Option<PathBuf> {
    let suggested = suggested_path(source);
    let fmt = SaveFormat::from_path(source);
    let mut buf = vec![0u16; 32768];
    let init = suggested.to_string_lossy();
    for (d, s) in buf.iter_mut().zip(init.encode_utf16().take(32000)) {
        *d = s;
    }
    let filter = wide("PNG (*.png)\0*.png\0JPEG (*.jpg;*.jpeg)\0*.jpg;*.jpeg\0BMP (*.bmp)\0*.bmp\0TIFF (*.tif;*.tiff)\0*.tif;*.tiff\0");
    let def_ext = wide(fmt.ext());
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = fmt.filter_index();
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrDefExt = def_ext.as_ptr();
    ofn.Flags = OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST;
    if unsafe { GetSaveFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..end])))
}

/// Encodes `img` (top-down 32bpp BGRA or PBGRA) to `dest` using WIC.
fn encode_wic(img: &Img, dest: &Path, fmt: SaveFormat, premultiplied: bool) -> Result<()> {
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(dest.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&fmt.container_guid(), std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
        frame.Initialize(None)?;
        frame.SetSize(img.w as u32, img.h as u32)?;
        let mut pixel_fmt = if premultiplied && fmt.supports_alpha() {
            GUID_WICPixelFormat32bppPBGRA
        } else {
            GUID_WICPixelFormat32bppBGRA
        };
        frame.SetPixelFormat(&mut pixel_fmt)?;
        let stride = (img.w as u32).checked_mul(4).ok_or_else(|| Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG))?;
        let src_fmt = if premultiplied { GUID_WICPixelFormat32bppPBGRA } else { GUID_WICPixelFormat32bppBGRA };
        if pixel_fmt == src_fmt {
            frame.WritePixels(img.h as u32, stride, &img.bgra)?;
        } else {
            let bmp = factory.CreateBitmapFromMemory(img.w as u32, img.h as u32, &src_fmt, stride, &img.bgra)?;
            let conv = factory.CreateFormatConverter()?;
            conv.Initialize(&bmp, &pixel_fmt, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            frame.WriteSource(&conv, std::ptr::null())?;
        }
        frame.Commit()?;
        encoder.Commit()?;
        Ok(())
    }
}

/// Prompts for a save location, renders the cropped image, writes it via WIC, and opens the result.
pub(crate) fn save_crop(hwnd: HWND, rect: CropRect) -> bool {
    let Some((source_path, img, has_alpha, turns)) = APP.with_borrow(|a| {
        let p = a.files.get(a.idx)?.clone();
        let i = a.img.clone()?;
        Some((p, i, a.has_alpha, a.turns))
    }) else {
        return false;
    };
    let Some(dest) = choose_save_path(hwnd, &source_path) else {
        return false;
    };
    let fmt = SaveFormat::from_path(&dest);
    let keep_alpha = fmt.supports_alpha();
    // Re-decode uncomposited premultiplied pixels when saving alpha-capable output from a translucent source.
    let (src_owned, premultiplied) = if keep_alpha && has_alpha {
        match decode::decode_pbgra(&source_path.to_string_lossy()) {
            Ok(mut pimg) => {
                for _ in 0..turns {
                    pimg = decode::turned(&pimg, true);
                }
                (Some(pimg), true)
            }
            Err(_) => (None, false),
        }
    } else {
        (None, false)
    };
    let src_ref: &Img = src_owned.as_ref().unwrap_or(&img);
    let Some(cropped) = sample_rotated(src_ref, rect, keep_alpha, BG) else {
        return false;
    };
    // Write to a sibling temp file first so a failed encode cannot corrupt an existing file.
    let base = dest.file_name().and_then(|n| n.to_str()).unwrap_or("crop");
    let tmp = dest.with_file_name(format!("{base}.photoview-tmp-{}.{}", std::process::id(), fmt.ext()));
    let res = encode_wic(&cropped, &tmp, fmt, premultiplied).and_then(|()| {
        std::fs::rename(&tmp, &dest).map_err(|e| Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))
    });
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        let msg = trf!("photoview.crop.save_failed", e.message());
        unsafe { MessageBoxW(hwnd, wide(&msg).as_ptr(), wide(tr!("photoview.crop.title")).as_ptr(), MB_OK | MB_ICONWARNING) };
        return false;
    }
    crate::open(hwnd, &dest);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_solid(w: i32, h: i32, px: [u8; 4]) -> Img {
        Img { w, h, bgra: px.repeat((w * h) as usize) }
    }

    #[test]
    fn unrotated_crop_clips_overshoot_to_image_bounds() {
        let r = CropRect { cx: 80.0, cy: 50.0, w: 80.0, h: 40.0, angle: 0.0 };
        let norm = r.normalized(100, 100).expect("clipped rect");
        assert_eq!((norm.w, norm.h), (60.0, 40.0));
        assert_eq!((norm.cx, norm.cy), (70.0, 50.0));
    }

    #[test]
    fn rotated_crop_uses_transparency_for_png_and_bg_for_opaque() {
        let src = make_solid(10, 10, [10, 20, 200, 255]);
        let r = CropRect { cx: 5.0, cy: 5.0, w: 14.0, h: 14.0, angle: std::f64::consts::FRAC_PI_4 };
        let png = sample_rotated(&src, r, true, BG).expect("png crop");
        assert_eq!(&png.bgra[0..4], &[0, 0, 0, 0], "out-of-bounds corner stays transparent for PNG");
        let mid = ((png.h / 2) * png.w + (png.w / 2)) as usize * 4;
        assert_eq!(&png.bgra[mid..mid + 4], &[10, 20, 200, 255]);

        let jpg = sample_rotated(&src, r, false, BG).expect("jpg crop");
        assert_eq!(&jpg.bgra[0..4], &[BG[0], BG[1], BG[2], 255], "out-of-bounds corner fills with BG for JPEG");
    }

    #[test]
    fn suggested_path_appends_crop_suffix_and_defaults_unknown_to_png() {
        assert_eq!(suggested_path(Path::new(r"C:\pics\cat.jpg")), PathBuf::from(r"C:\pics\cat_crop.jpg"));
        assert_eq!(suggested_path(Path::new(r"C:\pics\hero.webp")), PathBuf::from(r"C:\pics\hero_crop.png"));
    }
}
