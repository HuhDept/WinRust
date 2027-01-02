//! Embedded 54×162 Win7 Start-orb atlas and its state composition.
//!
//! The strip contains three 54×54 frames in the classic order: rest, hover and
//! pressed.  The raw RGBA atlas follows `status/system-icons.alpha`: generated
//! pixels are embedded, while all colour/state decisions stay in Rust.

use super::*;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipCreateFromHDC, GdipDeleteGraphics, GdipDisposeImage,
    GdipDrawImageRectI, GdipSetInterpolationMode, GdipSetPixelOffsetMode, GpBitmap, GpGraphics,
    InterpolationModeHighQualityBicubic, PixelOffsetModeHalf,
};

pub(crate) const FRAME_PX: i32 = 54;
pub(crate) const FRAME_COUNT: i32 = 3;
pub(crate) const SHEET_WIDTH: i32 = 54;
pub(crate) const SHEET_HEIGHT: i32 = 162;

const FRAME_AREA: usize = (FRAME_PX * FRAME_PX) as usize;
const SHEET_BYTES: usize = (SHEET_WIDTH * SHEET_HEIGHT * 4) as usize;
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

const ATLAS_RGBA: &[u8] = include_bytes!("../../assets/win7-orb.rgba");
const _: () = assert!(ATLAS_RGBA.len() == SHEET_BYTES);

/// Destination size of the complete vertical strip at a DPI scale.
///
/// The source strip is 54×162 at 96 DPI.  The handoff's verified Windows 7
/// raster steps are 66×198 at 125% and 81×243 at 150%; those are not a plain
/// `54 * scale` rounding at 125%, so the common DPI percentages are explicit.
pub(crate) fn sheet_size(scale: f32) -> (i32, i32) {
    let scale = scale.max(0.5);
    let percent = (scale * 100.0).round() as i32;
    let width = match percent {
        125 => 66,
        150 => 81,
        _ => (FRAME_PX as f32 * scale).round() as i32,
    };
    (width, width * FRAME_COUNT)
}

/// Destination side length of one square orb frame.
pub(crate) fn frame_side(scale: f32) -> i32 {
    sheet_size(scale).0
}

/// Centered destination rectangle for one scaled orb frame.
pub(crate) fn destination_rect(r: RECT, scale: f32) -> RECT {
    let side = frame_side(scale);
    let left = (r.left + r.right) / 2 - side / 2;
    let top = (r.top + r.bottom) / 2 - side / 2;
    RECT { left, top, right: left + side, bottom: top + side }
}

/// Cross-fade weights for `[rest, hover, pressed]`.
pub(crate) fn frame_weights(hover: f32, press: f32) -> [f32; FRAME_COUNT as usize] {
    let hover = hover.clamp(0.0, 1.0);
    let press = press.clamp(0.0, 1.0);
    let hover_part = hover * (1.0 - press);
    let rest_part = (1.0 - hover) * (1.0 - press);
    [rest_part, hover_part, press]
}

fn compose_frame(weights: [f32; FRAME_COUNT as usize]) -> Vec<u32> {
    let mut pixels = vec![0u32; FRAME_AREA];
    for i in 0..FRAME_AREA {
        let mut red = 0.0f32;
        let mut green = 0.0f32;
        let mut blue = 0.0f32;
        let mut alpha = 0.0f32;
        for frame in 0..FRAME_COUNT as usize {
            let weight = weights[frame];
            if weight <= 0.0 {
                continue;
            }
            let at = (frame * FRAME_AREA + i) * 4;
            let a = ATLAS_RGBA[at + 3] as f32 / 255.0;
            red += weight * ATLAS_RGBA[at] as f32 * a;
            green += weight * ATLAS_RGBA[at + 1] as f32 * a;
            blue += weight * ATLAS_RGBA[at + 2] as f32 * a;
            alpha += weight * a;
        }
        if alpha > 0.00001 {
            let r = (red / alpha).round().clamp(0.0, 255.0) as u32;
            let g = (green / alpha).round().clamp(0.0, 255.0) as u32;
            let b = (blue / alpha).round().clamp(0.0, 255.0) as u32;
            let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u32;
            pixels[i] = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }
    pixels
}

/// Draws the embedded orb at the current monitor scale, centered in `r`.
pub(crate) unsafe fn draw(dc: HDC, r: RECT, hover: f32, press: f32) -> bool {
    draw_scaled(dc, r, hover, press, display_scale())
}

unsafe fn draw_scaled(dc: HDC, r: RECT, hover: f32, press: f32, scale: f32) -> bool {
    if ATLAS_RGBA.len() != SHEET_BYTES {
        return false;
    }
    let side = frame_side(scale);
    if side <= 0 {
        return false;
    }

    let weights = frame_weights(hover, press);
    let pixels = compose_frame(weights);
    let mut bitmap: *mut GpBitmap = null_mut();
    let created = GdipCreateBitmapFromScan0(
        FRAME_PX,
        FRAME_PX,
        FRAME_PX * 4,
        PIXEL_FORMAT_32BPP_ARGB,
        pixels.as_ptr().cast::<u8>(),
        &mut bitmap,
    );
    if created != 0 || bitmap.is_null() {
        return false;
    }

    let mut graphics: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut graphics) != 0 || graphics.is_null() {
        GdipDisposeImage(bitmap.cast());
        return false;
    }
    GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
    GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);

    let dst = destination_rect(r, scale);
    let drawn = GdipDrawImageRectI(
        graphics,
        bitmap.cast(),
        dst.left,
        dst.top,
        dst.right - dst.left,
        dst.bottom - dst.top,
    );

    GdipDeleteGraphics(graphics);
    GdipDisposeImage(bitmap.cast());
    drawn == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_ATLAS: &[u8] = include_bytes!("../../assets/win7-orb.png");

    #[test]
    fn atlas_matches_54_by_162_three_frame_spec() {
        assert_eq!(ATLAS_RGBA.len(), 54 * 162 * 4);
        assert_eq!(SHEET_WIDTH, 54);
        assert_eq!(SHEET_HEIGHT, 162);
        assert_eq!(FRAME_PX * FRAME_COUNT, SHEET_HEIGHT);

        assert_eq!(&PNG_ATLAS[1..4], b"PNG");
        let width = u32::from_be_bytes([PNG_ATLAS[16], PNG_ATLAS[17], PNG_ATLAS[18], PNG_ATLAS[19]]);
        let height = u32::from_be_bytes([PNG_ATLAS[20], PNG_ATLAS[21], PNG_ATLAS[22], PNG_ATLAS[23]]);
        assert_eq!((width, height), (54, 162));
    }

    #[test]
    fn sheet_scales_use_verified_125_and_150_percent_sizes() {
        assert_eq!(sheet_size(1.0), (54, 162));
        assert_eq!(sheet_size(1.25), (66, 198));
        assert_eq!(sheet_size(1.5), (81, 243));
        assert_eq!(sheet_size(2.0), (108, 324));
        assert_eq!(frame_side(1.25), 66);
        assert_eq!(frame_side(1.5), 81);
    }

    #[test]
    fn destination_rect_centers_each_verified_scale_frame() {
        let slot = RECT { left: 6, top: 0, right: 46, bottom: 40 };
        for (scale, side) in [(1.0, 54), (1.25, 66), (1.5, 81)] {
            let dst = destination_rect(slot, scale);
            assert_eq!((dst.right - dst.left, dst.bottom - dst.top), (side, side));
            assert_eq!((dst.left + dst.right) / 2, (slot.left + slot.right) / 2);
            assert_eq!((dst.top + dst.bottom) / 2, (slot.top + slot.bottom) / 2);
        }
    }

    #[test]
    fn frame_weights_pick_rest_hover_and_pressed_states() {
        assert_eq!(frame_weights(0.0, 0.0), [1.0, 0.0, 0.0]);
        assert_eq!(frame_weights(1.0, 0.0), [0.0, 1.0, 0.0]);
        assert_eq!(frame_weights(0.0, 1.0), [0.0, 0.0, 1.0]);

        let mixed = frame_weights(0.5, 0.5);
        let sum: f32 = mixed.iter().sum();
        assert!((sum - 1.0).abs() < 0.00001);
        assert!(mixed[2] >= 0.5 && mixed[1] > 0.0 && mixed[0] > 0.0);
    }

    #[test]
    fn hover_frame_has_a_stronger_glow_than_rest() {
        let alpha_sum = |frame: usize| -> u64 {
            let start = frame * FRAME_AREA * 4;
            ATLAS_RGBA[start..start + FRAME_AREA * 4]
                .chunks_exact(4)
                .map(|pixel| pixel[3] as u64)
                .sum()
        };
        assert!(alpha_sum(1) > alpha_sum(0));
        assert!(alpha_sum(2) > 0);
    }

    #[test]
    fn draws_all_states_at_spec_sizes_on_a_memory_dc() {
        use windows_sys::Win32::Graphics::Gdi::{
            BLACKNESS, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
            GetPixel, PatBlt, ReleaseDC, SelectObject,
        };
        use windows_sys::Win32::Graphics::GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput};

        unsafe {
            let mut token = 0usize;
            let startup = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
            assert_eq!(GdiplusStartup(&mut token, &startup, null_mut()), 0);

            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, 96, 96);
            let old = SelectObject(dc, bitmap);
            PatBlt(dc, 0, 0, 96, 96, BLACKNESS);

            let rect = RECT { left: 0, top: 0, right: 96, bottom: 96 };
            assert!(draw_scaled(dc, rect, 0.0, 0.0, 1.0));
            assert!(draw_scaled(dc, rect, 1.0, 0.0, 1.25));
            assert!(draw_scaled(dc, rect, 0.0, 1.0, 1.5));
            assert_ne!(GetPixel(dc, 48, 62), 0);

            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
            GdiplusShutdown(token);
        }
    }
}
