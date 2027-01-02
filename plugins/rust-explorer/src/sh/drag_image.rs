//! Explorer-style translucent drag preview bitmaps for `IDragSourceHelper::InitializeFromBitmap`.
//!
//! `rust-explorer` uses a virtual (`LVS_OWNERDATA`), custom-drawn `SysListView32`, so `SysListView32`'s
//! built-in `DI_GETDRAGIMAGE` path returns nothing or an empty bitmap. Building a 32-bit premultiplied
//! ARGB `SHDRAGIMAGE` directly from high-DPI shell icons (or cached thumbnails) with a multi-item stack
//! and accent count badge ensures every OLE drag displays a crisp Windows Explorer-style ghost icon.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, path::{Path, PathBuf}, ptr, result::Result::Ok, sync::Once};
use windows::{
    core::{Interface, PCWSTR},
    Win32::{
        Foundation::{COLORREF, POINT, SIZE},
        Graphics::Gdi::HBITMAP,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject},
        UI::Shell::{
            CLSID_DragDropHelper, DSH_ALLOWDROPDESCRIPTIONTEXT, IDragSourceHelper, IDragSourceHelper2,
            IShellItemImageFactory, SHCreateItemFromParsingName, SHDRAGIMAGE, SIIGBF_INCACHEONLY,
            SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY,
        },
    },
};
use windows_sys::Win32::{
    Graphics::{Gdi::*, GdiPlus::*},
    Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL},
    UI::Shell::{SHFILEINFOW, SHGFI_LARGEICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW},
};
use crate::{desk_icons::{PX_ARGB, PX_PARGB, argb}, w};

/// Sentinel color key never emitted by icons, cards, or text so `CDragDropHelper` preserves all
/// opaque black/white pixels and renders pure 32-bit per-pixel alpha transparency.
const DRAG_COLOR_KEY: u32 = 0x00FE_01FE;

static GDIP_INIT: Once = Once::new();

fn ensure_gdiplus() {
    GDIP_INIT.call_once(crate::ui::gdiplus_start);
}

/// Square drag tile size in pixels at the active window DPI (92 DIP, clamped to 72..=184 px).
pub(crate) fn tile_px() -> i32 {
    crate::ui::sc(92).clamp(72, 184)
}

/// Cursor hotspot inside a `size x size` drag tile: centered horizontally, near the lower third
/// vertically so the dragged icon floats clearly above the cursor tip and drop-description pill.
pub(crate) fn hotspot_for(size: i32) -> (i32, i32) {
    (size / 2, (size * 3) / 4)
}

fn sys_icon_index(path: &Path) -> Option<i32> {
    let mut fi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let wide = w(&path.to_string_lossy());
    if unsafe { SHGetFileInfoW(wide.as_ptr(), 0, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_LARGEICON) } != 0 {
        return Some(fi.iIcon);
    }
    let attr = if path.is_dir() { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let fallback = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let wide_fb = w(&fallback);
    if unsafe { SHGetFileInfoW(wide_fb.as_ptr(), attr, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES) } != 0 {
        Some(fi.iIcon)
    } else {
        None
    }
}

/// Cache-only thumbnail lookup for single image files (`SIIGBF_INCACHEONLY` never blocks on slow disk decode).
unsafe fn cached_thumb_pixels(path: &Path, target: i32) -> Option<(i32, i32, Vec<u32>)> {
    if path.is_dir() || !crate::is_pic(path) { return None; }
    let norm = path.to_string_lossy().replace('/', "\\");
    let wide = w(&norm);
    let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
    let hbmp = factory.GetImage(
        SIZE { cx: target, cy: target },
        SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY | SIIGBF_RESIZETOFIT,
    ).ok()?;
    let raw = hbmp.0 as windows_sys::Win32::Graphics::Gdi::HBITMAP;
    let out = extract_dib_argb(raw);
    DeleteObject(raw as HGDIOBJ);
    out
}

unsafe fn extract_dib_argb(hbmp: windows_sys::Win32::Graphics::Gdi::HBITMAP) -> Option<(i32, i32, Vec<u32>)> {
    if hbmp.is_null() { return None; }
    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(hbmp as HGDIOBJ, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _) == 0 { return None; }
    let (bw, bh) = (bm.bmWidth, bm.bmHeight.abs());
    if bw <= 0 || bh <= 0 || bw > 1024 || bh > 1024 { return None; }
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: bw,
        biHeight: -bh,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..std::mem::zeroed()
    };
    let mut px = vec![0u32; (bw as usize) * (bh as usize)];
    let scr = GetDC(ptr::null_mut());
    let ok = GetDIBits(scr, hbmp, 0, bh as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
    ReleaseDC(ptr::null_mut(), scr);
    if ok == 0 { return None; }
    if !px.iter().any(|&p| (p >> 24) != 0) {
        for p in &mut px { *p |= 0xFF00_0000; }
    }
    Some((bw, bh, px))
}

/// Draws a top-down 32-bit pixel buffer (`fmt`: `PX_PARGB` or `PX_ARGB`) fitted cleanly into `(x, y, dw, dh)`.
unsafe fn draw_pixels_fit(g: *mut GpGraphics, sw: i32, sh: i32, fmt: i32, src_px: &mut [u32], x: i32, y: i32, dw: i32, dh: i32) {
    if sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 { return; }
    let mut bmp: *mut GpBitmap = ptr::null_mut();
    if GdipCreateBitmapFromScan0(sw, sh, sw * 4, fmt, src_px.as_mut_ptr() as *mut u8, &mut bmp) != 0 || bmp.is_null() {
        return;
    }
    let scale = (dw as f32 / sw as f32).min(dh as f32 / sh as f32);
    let rw = ((sw as f32 * scale).round() as i32).max(1);
    let rh = ((sh as f32 * scale).round() as i32).max(1);
    let rx = x + (dw - rw) / 2;
    let ry = y + (dh - rh) / 2;
    GdipDrawImageRectI(g, bmp as *mut GpImage, rx, ry, rw, rh);
    GdipDisposeImage(bmp as *mut GpImage);
}

unsafe fn draw_count_badge(g: *mut GpGraphics, count: usize, size: i32, accent: u32) {
    let label = count.to_string();
    let badge_h = (size * 22 / 92).max(18);
    let font_px = (badge_h as f32 * 0.62).max(11.0);
    let min_w = badge_h + (size * 6 / 92);
    let badge_w = (min_w + (label.len().saturating_sub(1) as i32) * (badge_h * 45 / 100)).min(size - 10);
    let bx = (size - badge_w) / 2;
    let by = size - badge_h - (size * 6 / 92).max(4);
    let br = windows_sys::Win32::Foundation::RECT { left: bx, top: by, right: bx + badge_w, bottom: by + badge_h };
    let border = argb(230, winrust_common::style::rgb(255, 255, 255));
    crate::desk_icons::draw_rounded_rect(g, br, badge_h as f32 * 0.5, argb(245, accent), Some((border, 1.2)));

    let mut fam: *mut GpFontFamily = ptr::null_mut();
    let face = w(crate::ui::ui_face());
    if GdipCreateFontFamilyFromName(face.as_ptr(), ptr::null_mut(), &mut fam) != 0 || fam.is_null() {
        let fallback = w("Segoe UI");
        if GdipCreateFontFamilyFromName(fallback.as_ptr(), ptr::null_mut(), &mut fam) != 0 || fam.is_null() {
            return;
        }
    }
    let mut font: *mut GpFont = ptr::null_mut();
    let mut fmt: *mut GpStringFormat = ptr::null_mut();
    let mut brush: *mut GpSolidFill = ptr::null_mut();
    let lum = ((accent & 0xFF) * 299 + ((accent >> 8) & 0xFF) * 587 + ((accent >> 16) & 0xFF) * 114) / 1000;
    let fg = if lum > 165 { 0xFF14_1414 } else { 0xFFFF_FFFF };
    if GdipCreateFont(fam, font_px, FontStyleBold, UnitPixel, &mut font) == 0 && !font.is_null()
        && GdipCreateStringFormat(0, 0, &mut fmt) == 0 && !fmt.is_null()
        && GdipCreateSolidFill(fg, &mut brush) == 0 && !brush.is_null()
    {
        GdipSetStringFormatAlign(fmt, StringAlignmentCenter);
        GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
        let wide: Vec<u16> = label.encode_utf16().collect();
        let rect = RectF { X: bx as f32, Y: by as f32, Width: badge_w as f32, Height: badge_h as f32 };
        GdipDrawString(g, wide.as_ptr(), wide.len() as i32, font, &rect, fmt, brush as *mut GpBrush);
    }
    if !brush.is_null() { GdipDeleteBrush(brush as *mut GpBrush); }
    if !fmt.is_null() { GdipDeleteStringFormat(fmt); }
    if !font.is_null() { GdipDeleteFont(font); }
    GdipDeleteFontFamily(fam);
}

/// Renders a top-down `size x size` 32-bit premultiplied BGRA drag preview buffer for `paths`.
pub(crate) unsafe fn render_drag_pixels(paths: &[PathBuf], size: i32) -> Option<Vec<u32>> {
    if paths.is_empty() || size < 32 { return None; }
    ensure_gdiplus();
    let mut buf = vec![0u32; (size as usize) * (size as usize)];
    let mut canvas: *mut GpBitmap = ptr::null_mut();
    if GdipCreateBitmapFromScan0(size, size, size * 4, PX_PARGB, buf.as_mut_ptr() as *mut u8, &mut canvas) != 0 || canvas.is_null() {
        return None;
    }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipGetImageGraphicsContext(canvas as *mut GpImage, &mut g) != 0 || g.is_null() {
        GdipDisposeImage(canvas as *mut GpImage);
        return None;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
    GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);

    let light = winrust_common::style::style().light();
    let accent = crate::ui::pal().accent;
    let margin = (size * 4 / 92).max(2);
    let card = windows_sys::Win32::Foundation::RECT { left: margin, top: margin, right: size - margin, bottom: size - margin };
    let (card_fill, card_border) = if light {
        (argb(215, winrust_common::style::rgb(252, 252, 252)), argb(125, winrust_common::style::rgb(138, 152, 170)))
    } else {
        (argb(210, winrust_common::style::rgb(42, 42, 46)), argb(135, winrust_common::style::rgb(122, 126, 138)))
    };
    crate::desk_icons::draw_rounded_rect(g, card, (size as f32 * 0.11).max(6.0), card_fill, Some((card_border, 1.0)));

    let icon_px = (size * 64 / 92).max(32);
    let mut drew_any = false;
    if paths.len() == 1 {
        let pad = (size - icon_px) / 2;
        if let Some((tw, th, mut tpx)) = cached_thumb_pixels(&paths[0], icon_px + 8) {
            let box_pad = (size * 10 / 92).max(6);
            draw_pixels_fit(g, tw, th, PX_ARGB, &mut tpx, box_pad, box_pad, size - box_pad * 2, size - box_pad * 2);
            drew_any = true;
        } else if let Some(mut px) = sys_icon_index(&paths[0]).and_then(|idx| crate::desk_icons::icon_pixels(idx, icon_px)) {
            draw_pixels_fit(g, icon_px, icon_px, PX_PARGB, &mut px, pad, pad, icon_px, icon_px);
            drew_any = true;
        }
    } else {
        // Multi-file drag: subtle back icon offset up-left + primary front icon slightly lower-right + Explorer count pill.
        let back_px = (icon_px * 74 / 100).max(24);
        let front_px = (icon_px * 84 / 100).max(28);
        let back_x = (size - back_px) / 2 - (size * 7 / 92).max(4);
        let back_y = (size - back_px) / 2 - (size * 9 / 92).max(5);
        if let Some(mut bpx) = sys_icon_index(&paths[1]).and_then(|idx| crate::desk_icons::icon_pixels(idx, back_px)) {
            // Soften back icon slightly for visual depth.
            for p in &mut bpx {
                let a = ((*p >> 24) * 185) / 255;
                let r = (((*p >> 16) & 0xFF) * 185) / 255;
                let gv = (((*p >> 8) & 0xFF) * 185) / 255;
                let b = ((*p & 0xFF) * 185) / 255;
                *p = (a << 24) | (r << 16) | (gv << 8) | b;
            }
            draw_pixels_fit(g, back_px, back_px, PX_PARGB, &mut bpx, back_x, back_y, back_px, back_px);
            drew_any = true;
        }
        let front_x = (size - front_px) / 2 + (size * 5 / 92).max(3);
        let front_y = (size - front_px) / 2 - (size * 3 / 92).max(2);
        if let Some(mut fpx) = sys_icon_index(&paths[0]).and_then(|idx| crate::desk_icons::icon_pixels(idx, front_px)) {
            draw_pixels_fit(g, front_px, front_px, PX_PARGB, &mut fpx, front_x, front_y, front_px, front_px);
            drew_any = true;
        }
        draw_count_badge(g, paths.len(), size, accent);
    }

    GdipDeleteGraphics(g);
    GdipDisposeImage(canvas as *mut GpImage);
    drew_any.then_some(buf)
}

/// Converts a top-down `w x h` premultiplied BGRA pixel buffer into a standard bottom-up 32-bit DIB section
/// suitable for `SHDRAGIMAGE::hbmpDragImage`.
unsafe fn pixels_to_bottom_up_dib(buf: &[u32], w: i32, h: i32) -> windows_sys::Win32::Graphics::Gdi::HBITMAP {
    if w <= 0 || h <= 0 || buf.len() < (w as usize).saturating_mul(h as usize) { return ptr::null_mut(); }
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: h, // positive = standard bottom-up DIB expected by shell32!CDragDropHelper
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..std::mem::zeroed()
    };
    let mut bits: *mut core::ffi::c_void = ptr::null_mut();
    let dib = CreateDIBSection(ptr::null_mut(), &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if dib.is_null() || bits.is_null() { return ptr::null_mut(); }
    let dst = bits as *mut u32;
    let wu = w as usize;
    let hu = h as usize;
    for y in 0..hu {
        let src_row = buf.as_ptr().add(y * wu);
        let dst_row = dst.add((hu - 1 - y) * wu);
        ptr::copy_nonoverlapping(src_row, dst_row, wu);
    }
    dib
}

/// Attaches a crisp Explorer-style 32-bit drag ghost bitmap (and enables Windows drop-description tooltips)
/// to `data`. Returns `true` when `IDragSourceHelper::InitializeFromBitmap` succeeded.
pub(super) unsafe fn attach(data: &IDataObject, paths: &[PathBuf]) -> bool {
    if paths.is_empty() { return false; }
    let Ok(helper) = CoCreateInstance::<_, IDragSourceHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) else {
        return false;
    };
    if let Ok(helper2) = helper.cast::<IDragSourceHelper2>() {
        let _ = helper2.SetFlags(DSH_ALLOWDROPDESCRIPTIONTEXT.0 as u32);
    }
    let size = tile_px();
    let Some(buf) = render_drag_pixels(paths, size) else { return false; };
    let dib = pixels_to_bottom_up_dib(&buf, size, size);
    if dib.is_null() { return false; }
    let (hx, hy) = hotspot_for(size);
    let shdi = SHDRAGIMAGE {
        sizeDragImage: SIZE { cx: size, cy: size },
        ptOffset: POINT { x: hx, y: hy },
        hbmpDragImage: HBITMAP(dib as _),
        crColorKey: COLORREF(DRAG_COLOR_KEY),
    };
    if helper.InitializeFromBitmap(&shdi, data).is_ok() {
        true // IDragSourceHelper now owns `dib`
    } else {
        DeleteObject(dib as HGDIOBJ);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        Foundation::HWND,
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            DataExchange::RegisterClipboardFormatW,
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{OleInitialize, OleUninitialize, ReleaseStgMedium},
        },
    };
    use windows::core::w as win_w;

    #[test]
    fn drag_preview_renders_opaque_icon_pixels_and_distinct_multi_item_badge() {
        unsafe { let _ = OleInitialize(None); }
        let root = std::env::temp_dir().join(format!("wr-drag-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("alpha.txt");
        let b = root.join("beta.txt");
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();

        let single = unsafe { render_drag_pixels(std::slice::from_ref(&a), 92) }.expect("single item drag image");
        let multi = unsafe { render_drag_pixels(&[a.clone(), b.clone()], 92) }.expect("multi item drag image");
        assert_eq!(single.len(), 92 * 92);
        assert_eq!(multi.len(), 92 * 92);
        // Transparent outer corners stay alpha == 0, while center contains non-zero icon pixels.
        assert_eq!(single[0] >> 24, 0, "outer corner must stay transparent");
        let center_opaque = single.iter().filter(|&&p| (p >> 24) >= 180).count();
        assert!(center_opaque > 500, "expected crisp icon & card pixels, got {center_opaque}");
        assert_ne!(single, multi, "multi-item drag image must differ (stack + count badge)");

        // Verify real IDragSourceHelper::InitializeFromBitmap attaches DragImageBits onto a Shell IDataObject.
        let data = super::super::drop_util::drag_data_for_test(HWND::default(), &[a, b]).unwrap();
        assert!(unsafe { attach(&data, &[root.join("alpha.txt"), root.join("beta.txt")]) });
        let has_bits = unsafe {
            let cf = RegisterClipboardFormatW(win_w!("DragImageBits")) as u16;
            let fmt = FORMATETC { cfFormat: cf, ptd: ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            if let Ok(mut med) = data.GetData(&fmt) {
                let sz = GlobalSize(med.u.hGlobal);
                let ptr = GlobalLock(med.u.hGlobal) as *const SHDRAGIMAGE;
                let ok = !ptr.is_null() && sz >= size_of::<SHDRAGIMAGE>() && (*ptr).sizeDragImage.cx > 0 && (*ptr).sizeDragImage.cy > 0;
                let _ = GlobalUnlock(med.u.hGlobal);
                ReleaseStgMedium(&mut med);
                ok
            } else {
                false
            }
        };
        assert!(has_bits, "IDataObject must contain non-empty DragImageBits after attach()");

        let _ = std::fs::remove_dir_all(&root);
        unsafe { OleUninitialize(); }
    }
}
