//! Smooth UI transition timers (switches, checkmarks, hover-to-front) and cached desktop wallpaper.
use super::*;
use std::cell::RefCell;
use std::path::PathBuf;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateImageAttributes, GdipDisposeImage, GdipDisposeImageAttributes,
    GdipDrawImageRectRectI, GdipGetImageHeight, GdipGetImageWidth, GdipLoadImageFromFile,
    GdipSetImageAttributesWrapMode, GdipSetInterpolationMode, GpImage,
    InterpolationModeHighQualityBicubic,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    KillTimer, SPI_GETDESKWALLPAPER, SetTimer, SystemParametersInfoW,
};

pub(crate) const ANIM_TIMER: usize = 2;

struct AnimState {
    init: bool,
    pos: [f32; PLUGINS.len()],
    lift: [f32; PLUGINS.len()],
    front: Option<usize>,
    last_ms: u128,
    running: bool,
    wp_checked: bool,
    wp_img: *mut GpImage,
    wp_size: (i32, i32),
}

impl AnimState {
    const fn new() -> Self {
        Self {
            init: false,
            pos: [0.0; PLUGINS.len()],
            lift: [0.0; PLUGINS.len()],
            front: None,
            last_ms: 0,
            running: false,
            wp_checked: false,
            wp_img: null_mut(),
            wp_size: (0, 0),
        }
    }
}

thread_local! {
    static ANIM: RefCell<AnimState> = const { RefCell::new(AnimState::new()) };
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Start the 60fps transition timer immediately after a user toggle or hover change.
pub(crate) unsafe fn kick(hwnd: HWND) {
    ANIM.with_borrow_mut(|a| {
        a.last_ms = now_ms();
        if !a.running {
            SetTimer(hwnd, ANIM_TIMER, 16, None);
            a.running = true;
        }
    });
}

/// Advance all switch, checkmark, and preview hover-lift animations; stops the timer once settled.
pub(crate) unsafe fn step(hwnd: HWND, s: &State, hovered: Option<usize>) {
    let now = now_ms();
    ANIM.with_borrow_mut(|a| {
        if let Some(idx) = hovered
            && place(PLUGINS[idx].name).is_some()
        {
            a.front = Some(idx);
        }
        if !a.init {
            for i in 0..PLUGINS.len() {
                a.pos[i] = if s.look(i).on { 1.0 } else { 0.0 };
                a.lift[i] = if hovered == Some(i) { 1.0 } else { 0.0 };
            }
            a.init = true;
            a.last_ms = now;
            return;
        }
        let dt = ((now.saturating_sub(a.last_ms)) as f32 / 1000.0).clamp(0.008, 0.05);
        a.last_ms = now;
        let k_pos = 1.0 - (-dt * 24.0).exp();
        let k_lift = 1.0 - (-dt * 16.0).exp();
        let mut active = false;
        for i in 0..PLUGINS.len() {
            let target = if s.look(i).on { 1.0 } else { 0.0 };
            let diff = target - a.pos[i];
            if diff.abs() < 0.004 {
                a.pos[i] = target;
            } else {
                a.pos[i] += diff * k_pos;
                active = true;
            }
            let l_target = if hovered == Some(i) { 1.0 } else { 0.0 };
            let l_diff = l_target - a.lift[i];
            if l_diff.abs() < 0.004 {
                a.lift[i] = l_target;
            } else {
                a.lift[i] += l_diff * k_lift;
                active = true;
            }
        }
        if active && !a.running {
            SetTimer(hwnd, ANIM_TIMER, 16, None);
            a.running = true;
        } else if !active && a.running {
            KillTimer(hwnd, ANIM_TIMER);
            a.running = false;
        }
    });
}

/// Current animated progress (0.0 = off, 1.0 = on) for plugin `i`.
pub(crate) fn progress(i: usize) -> f32 {
    ANIM.with_borrow(|a| a.pos.get(i).copied().unwrap_or(0.0))
}

/// Current hover elevation (0.0 = resting, 1.0 = brought to front) for plugin `i`.
pub(crate) fn lift(i: usize) -> f32 {
    ANIM.with_borrow(|a| a.lift.get(i).copied().unwrap_or(0.0))
}

/// Preview window index currently elevated to the front of the z-order.
pub(crate) fn front_window() -> Option<usize> {
    ANIM.with_borrow(|a| a.front)
}

fn current_wallpaper_path() -> Option<PathBuf> {
    let mut buf = [0u16; 520];
    let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr() as _, 0) } != 0;
    let from_spi = ok.then(|| {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        PathBuf::from(String::from_utf16_lossy(&buf[..len]))
    }).filter(|p| p.is_file());
    from_spi.or_else(|| {
        std::env::var_os("APPDATA")
            .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
            .filter(|p| p.is_file())
    })
}

fn fill_crop(iw: i32, ih: i32, dw: i32, dh: i32) -> (i32, i32, i32, i32) {
    if iw <= 0 || ih <= 0 || dw <= 0 || dh <= 0 {
        return (0, 0, iw.max(1), ih.max(1));
    }
    let (ir, dr) = (iw as f32 / ih as f32, dw as f32 / dh as f32);
    if ir > dr {
        let cw = ((ih as f32 * dr).round() as i32).clamp(1, iw);
        ((iw - cw) / 2, 0, cw, ih)
    } else {
        let ch = ((iw as f32 / dr).round() as i32).clamp(1, ih);
        (0, (ih - ch) / 2, iw, ch)
    }
}

/// Draws the user's current Windows wallpaper inside `b` (aspect-fill cropped). Returns false if unavailable.
pub(crate) unsafe fn paint_wallpaper(ui: &Ui, b: Box4) -> bool {
    let (img, iw, ih) = ANIM.with_borrow_mut(|a| {
        if !a.wp_checked {
            a.wp_checked = true;
            if let Some(path) = current_wallpaper_path() {
                let mut img = null_mut::<GpImage>();
                if GdipLoadImageFromFile(wide(&path.to_string_lossy()).as_ptr(), &mut img) == 0 && !img.is_null() {
                    let (mut w, mut h) = (0u32, 0u32);
                    GdipGetImageWidth(img, &mut w);
                    GdipGetImageHeight(img, &mut h);
                    if w > 0 && h > 0 {
                        a.wp_img = img;
                        a.wp_size = (w as i32, h as i32);
                    } else {
                        GdipDisposeImage(img);
                    }
                }
            }
        }
        (a.wp_img, a.wp_size.0, a.wp_size.1)
    });
    if img.is_null() {
        return false;
    }
    let (x, y) = (ui.px(b[0]), ui.px(b[1]));
    let (dw, dh) = (ui.px(b[2] - b[0]).max(1), ui.px(b[3] - b[1]).max(1));
    let (cx, cy, cw, ch) = fill_crop(iw, ih, dw, dh);
    GdipSetInterpolationMode(ui.g, InterpolationModeHighQualityBicubic);
    let mut attrs = null_mut();
    GdipCreateImageAttributes(&mut attrs);
    GdipSetImageAttributesWrapMode(attrs, WrapModeTileFlipXY, 0, 0);
    GdipDrawImageRectRectI(ui.g, img, x, y, dw, dh, cx, cy, cw, ch, UnitPixel, attrs, 0, null_mut());
    GdipDisposeImageAttributes(attrs);
    ui.shape(b, 0.0, argb(rgb(10, 14, 24), 84));
    true
}

/// Dispose cached GDI+ wallpaper before shutdown.
pub(crate) unsafe fn cleanup() {
    ANIM.with_borrow_mut(|a| {
        if !a.wp_img.is_null() {
            GdipDisposeImage(a.wp_img);
            a.wp_img = null_mut();
        }
    });
}
