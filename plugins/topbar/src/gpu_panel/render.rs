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

/// Renders the commands off screen and alpha-over blits the strip `[y0, y1)` into the frame DIB `bits`
/// (premultiplied BGRA). Returns false when there is no GPU: the caller paints with GDI.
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
        let frame = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
        for row in y0.max(0)..y1.min(h) {
            let srow = (row * w) as usize * 4;
            let drow = (row * w) as usize;
            for (i, d) in frame[drow..drow + w as usize].iter_mut().enumerate() {
                let a = rgba[srow + i * 4 + 3] as u32;
                let inv = 255 - a;
                let sr = (rgba[srow + i * 4] as u32 * a / 255) + ((*d >> 16 & 255) * inv / 255);
                let sg = (rgba[srow + i * 4 + 1] as u32 * a / 255) + ((*d >> 8 & 255) * inv / 255);
                let sb = (rgba[srow + i * 4 + 2] as u32 * a / 255) + ((*d & 255) * inv / 255);
                let sa = a + ((*d >> 24 & 255) * inv / 255);
                *d = (sa << 24) | (sr << 16) | (sg << 8) | sb;
            }
        }
        true
    })
}
