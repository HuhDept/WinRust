//! Start panel GPU renderer: thread-local Headless, readback alpha-blit and a remembered fallback state.

use super::paint::Panel;
use super::*;
use rust_glass::headless::Headless;

thread_local! {
    static GPU: std::cell::RefCell<Option<Headless>> = const { std::cell::RefCell::new(None) };
    static ICONS: std::cell::RefCell<HashMap<String, (isize, ImageId)>> = std::cell::RefCell::new(HashMap::new());
    static UNAVAILABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// One line to the optional trace file only when WINRUST_GLASS_TRACE is set.
fn trace(line: &str) {
    let Some(path) = std::env::var_os("WINRUST_GLASS_TRACE") else { return };
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// The graphics cards without the software adapter Windows always lists.
unsafe fn cards() -> usize {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return 0 };
    (0..).map_while(|i| unsafe { factory.EnumAdapters1(i) }.ok())
        .filter(|a| unsafe { a.GetDesc1() }.is_ok_and(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0))
        .count()
}

fn unavailable(reason: &str) {
    if !UNAVAILABLE.replace(true) { trace(reason); }
}

/// Composite a premultiplied rust-glass readback pixel over an opaque DIB pixel. The readback already has
/// color scaled by alpha, so do not multiply `r/g/b` by alpha again (that produced alpha^2 fringes).
#[inline]
fn over_premultiplied(d: u32, r: u8, g: u8, b: u8, a: u8) -> u32 {
    let a = a as u32;
    let inv = 255 - a;
    let out_r = (r as u32 + ((d >> 16 & 255) * inv) / 255).min(255);
    let out_g = (g as u32 + ((d >> 8 & 255) * inv) / 255).min(255);
    let out_b = (b as u32 + ((d & 255) * inv) / 255).min(255);
    let out_a = (a + ((d >> 24 & 255) * inv) / 255).min(255);
    (out_a << 24) | (out_r << 16) | (out_g << 8) | out_b
}

/// Renders the commands off screen and alpha-over blits the strip `[y0, y1)` into the frame DIB `bits`
/// (straight BGRA DIB readback with premultiplied scene pixels). Returns false when there is no GPU: the caller paints with GDI.
pub(crate) unsafe fn draw(cmds: &[Cmd], bits: *mut u32, w: i32, h: i32, y0: i32, y1: i32, clip: Option<(usize, usize, [i32; 4])>) -> bool {
    if bits.is_null() || w <= 0 || h <= 0 || y1 <= y0 { return false; }
    GPU.with_borrow_mut(|gpu| {
        if UNAVAILABLE.get() { return false; }
        if gpu.is_none() {
            if winrust_common::vulkan::avoid() { rust_glass::avoid_vulkan(); }
            if unsafe { cards() } == 1 { rust_glass::one_card(); }
            match Headless::new(w as u32, h as u32, 1.0) {
                Ok(hl) => *gpu = Some(hl),
                Err(e) => { unavailable(&format!("gpu-panel: no adapter, staying on gdi: {e}")); return false; }
            }
        }
        let hl = gpu.as_mut().unwrap();
        hl.resize(w as u32, h as u32, 1.0);
        hl.set_full_redraw(true); // the list moves as a whole under the wheel: worst case every frame
        let mut app = Panel { cmds: cmds.to_vec(), icons: ICONS.with_borrow(|m| m.clone()), clip };
        hl.step(&mut app, 1.0 / 60.0, &[]);
        if hl.is_lost() {
            app.icons.clear(); // image ids belong to the lost device; upload them again after recovery
            if let Err(e) = hl.recover() {
                unavailable(&format!("gpu-panel: recover failed, staying on gdi: {e}"));
                *gpu = None;
                return false;
            }
            hl.step(&mut app, 1.0 / 60.0, &[]);
            if hl.is_lost() {
                unavailable("gpu-panel: device still lost after recovery, staying on gdi");
                *gpu = None;
                return false;
            }
        }
        let rgba = hl.pixels();
        let expected = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4));
        if expected != Some(rgba.len()) {
            unavailable(&format!("gpu-panel: invalid readback ({} bytes), staying on gdi", rgba.len()));
            *gpu = None;
            return false;
        }
        ICONS.with_borrow_mut(|m| *m = app.icons.clone()); // new icons are reused, not re-extracted, next frame
        // GDI/GDI+ draws are batched: flush the themed backdrop into the DIB before reading its pixels for the blend.
        GdiFlush();
        let frame = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
        for row in y0.max(0)..y1.min(h) {
            let srow = (row * w) as usize * 4;
            let drow = (row * w) as usize;
            for (i, d) in frame[drow..drow + w as usize].iter_mut().enumerate() {
                let p = srow + i * 4;
                *d = over_premultiplied(*d, rgba[p], rgba[p + 1], rgba[p + 2], rgba[p + 3]);
            }
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::over_premultiplied;

    #[test]
    fn premultiplied_source_is_not_scaled_by_alpha_twice() {
        assert_eq!(over_premultiplied(0, 128, 0, 0, 128), 0x8080_0000);
        assert_eq!(over_premultiplied(0, 255, 255, 255, 255), 0xFFFF_FFFF);
        assert_eq!(over_premultiplied(0x0011_2233, 0, 0, 0, 0), 0x0011_2233);
    }
}
