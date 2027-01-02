//! Interactive crop overlay with free-angle rotation (Nomacs-style: drag to select, drag outside to rotate).
use crate::{
    APP, canvas_dims,
    crop_save::{CropRect, save_crop},
    view, wide,
};
use std::{cell::RefCell, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::*,
    },
};
use winrust_common::{tr, trf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Hit {
    Corner(usize), // 0=NW, 1=NE, 2=SE, 3=SW
    Edge(usize),   // 0=N, 1=E, 2=S, 3=W
    Inside,
    Outside,
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    Draw { anchor: (f64, f64) },
    Move { start: (f64, f64), orig: CropRect },
    Corner { opposite: (f64, f64), angle: f64 },
    Edge { edge: usize, orig: CropRect },
    Rotate { start_angle: f64, orig: CropRect },
}

#[derive(Default)]
struct State {
    active: bool,
    rect: Option<CropRect>,
    drag: Option<Drag>,
}

thread_local!(static CROP: RefCell<State> = RefCell::new(State::default()));

pub(crate) fn active() -> bool {
    CROP.with_borrow(|c| c.active)
}

pub(crate) fn cancel(hwnd: HWND) {
    let was = CROP.with_borrow_mut(|c| {
        let a = c.active;
        *c = State::default();
        a
    });
    if was {
        unsafe {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            InvalidateRect(hwnd, null(), 0);
        }
    }
}

pub(crate) fn toggle(hwnd: HWND) {
    if active() {
        cancel(hwnd);
        return;
    }
    let has_img = APP.with_borrow(|a| a.img.is_some());
    if !has_img {
        return;
    }
    CROP.with_borrow_mut(|c| {
        c.active = true;
        c.rect = None;
        c.drag = None;
    });
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

fn client_size(hwnd: HWND) -> (f64, f64) {
    let mut rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc) };
    (rc.right as f64, rc.bottom as f64)
}

/// A point of the window in pixels of the picture, which is laid out below the title bar.
fn screen_to_img(hwnd: HWND, sx: i32, sy: i32) -> Option<(f64, f64, f64, i32, i32)> {
    let (top, cw, ch) = canvas_dims(hwnd);
    APP.with_borrow(|a| {
        let i = a.img.as_ref()?;
        let (z, vx, vy) = view(a, cw, ch)?;
        Some(((sx as f64 - vx) / z, (sy as f64 - top - vy) / z, z, i.w, i.h))
    })
}

/// Classifies a point `(ix, iy)` in image pixels relative to `rect`, with handle radius `tol` in image pixels.
pub(crate) fn hit_test(rect: CropRect, ix: f64, iy: f64, tol: f64) -> Hit {
    let (lx, ly) = rect.to_local(ix, iy);
    let (hw, hh) = (rect.w * 0.5, rect.h * 0.5);
    let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    for (idx, &(cx, cy)) in corners.iter().enumerate() {
        if (lx - cx).hypot(ly - cy) <= tol {
            return Hit::Corner(idx);
        }
    }
    if lx.abs() <= hw + tol && ly.abs() <= hh + tol {
        if (ly + hh).abs() <= tol && lx.abs() <= hw { return Hit::Edge(0); }
        if (lx - hw).abs() <= tol && ly.abs() <= hh { return Hit::Edge(1); }
        if (ly - hh).abs() <= tol && lx.abs() <= hw { return Hit::Edge(2); }
        if (lx + hw).abs() <= tol && ly.abs() <= hh { return Hit::Edge(3); }
    }
    if lx.abs() <= hw && ly.abs() <= hh {
        Hit::Inside
    } else {
        Hit::Outside
    }
}

fn apply_drag(drag: Drag, ix: f64, iy: f64, img_w: i32, img_h: i32) -> CropRect {
    match drag {
        Drag::Draw { anchor: (ax, ay) } => {
            let bx = ix.clamp(0.0, img_w as f64);
            let by = iy.clamp(0.0, img_h as f64);
            CropRect {
                cx: (ax + bx) * 0.5,
                cy: (ay + by) * 0.5,
                w: (bx - ax).abs().max(2.0),
                h: (by - ay).abs().max(2.0),
                angle: 0.0,
            }
        }
        Drag::Move { start: (sx, sy), mut orig } => {
            orig.cx = (orig.cx + (ix - sx)).clamp(0.0, img_w as f64);
            orig.cy = (orig.cy + (iy - sy)).clamp(0.0, img_h as f64);
            orig
        }
        Drag::Corner { opposite: (ox, oy), angle } => {
            let (dx, dy) = (ix - ox, iy - oy);
            let (c, s) = (angle.cos(), angle.sin());
            let raw_x = dx * c + dy * s;
            let raw_y = -dx * s + dy * c;
            let sx = if raw_x >= 0.0 { raw_x.max(4.0) } else { raw_x.min(-4.0) };
            let sy = if raw_y >= 0.0 { raw_y.max(4.0) } else { raw_y.min(-4.0) };
            CropRect {
                cx: ox + (sx * c - sy * s) * 0.5,
                cy: oy + (sx * s + sy * c) * 0.5,
                w: sx.abs(),
                h: sy.abs(),
                angle,
            }
        }
        Drag::Edge { edge, orig } => {
            let (lx, ly) = orig.to_local(ix, iy);
            let (c, s) = (orig.angle.cos(), orig.angle.sin());
            let (mut x0, mut x1, mut y0, mut y1) = (-orig.w * 0.5, orig.w * 0.5, -orig.h * 0.5, orig.h * 0.5);
            match edge {
                0 => y0 = ly.min(y1 - 4.0),
                1 => x1 = lx.max(x0 + 4.0),
                2 => y1 = ly.max(y0 + 4.0),
                _ => x0 = lx.min(x1 - 4.0),
            }
            let (dcx, dcy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
            CropRect {
                cx: orig.cx + dcx * c - dcy * s,
                cy: orig.cy + dcx * s + dcy * c,
                w: (x1 - x0).max(4.0),
                h: (y1 - y0).max(4.0),
                angle: orig.angle,
            }
        }
        Drag::Rotate { start_angle, mut orig } => {
            let cur = (iy - orig.cy).atan2(ix - orig.cx);
            let mut a = (orig.angle + (cur - start_angle)).rem_euclid(std::f64::consts::TAU);
            if a > std::f64::consts::PI {
                a -= std::f64::consts::TAU;
            }
            orig.angle = a;
            orig
        }
    }
}

fn confirm_save(hwnd: HWND) {
    let rect = CROP.with_borrow(|c| c.rect);
    if let Some(r) = rect
        && save_crop(hwnd, r)
    {
        cancel(hwnd);
    }
}

fn open_crop_menu(hwnd: HWND, lp: LPARAM) {
    let (has_rect, has_angle) = CROP.with_borrow(|c| (c.rect.is_some(), c.rect.is_some_and(|r| r.angle.abs() >= 1e-4)));
    let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: (lp >> 16) as i16 as i32 };
    if lp as i32 == -1 {
        let (cw, ch) = client_size(hwnd);
        pt = POINT { x: cw as i32 / 2, y: ch as i32 / 2 };
        unsafe { ClientToScreen(hwnd, &mut pt) };
    }
    let cmd = unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING | if has_rect { 0 } else { MF_GRAYED }, 1, wide(tr!("photoview.crop.save")).as_ptr());
        AppendMenuW(m, MF_STRING | if has_angle { 0 } else { MF_GRAYED }, 2, wide(tr!("photoview.crop.reset_angle")).as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, 3, wide(tr!("photoview.crop.cancel")).as_ptr());
        let c = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
        DestroyMenu(m);
        c
    };
    match cmd {
        1 => confirm_save(hwnd),
        2 => {
            CROP.with_borrow_mut(|c| {
                if let Some(r) = &mut c.rect {
                    r.angle = 0.0;
                }
            });
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        3 => cancel(hwnd),
        _ => {}
    }
}

/// Intercepts mouse and keyboard messages while crop mode is active.
pub(crate) fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if !active() {
        return None;
    }
    match msg {
        WM_KEYDOWN => match wp as u16 {
            VK_ESCAPE => { cancel(hwnd); Some(0) }
            VK_RETURN if (lp & (1 << 30)) == 0 && winrust_common::shortcuts::current_mods() == 0 => { confirm_save(hwnd); Some(0) }
            VK_RETURN => Some(0),
            _ => None,
        },
        WM_CONTEXTMENU => {
            open_crop_menu(hwnd, lp);
            Some(0)
        }
        WM_LBUTTONDOWN => {
            let (sx, sy) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
            let Some((ix, iy, z, iw, ih)) = screen_to_img(hwnd, sx, sy) else { return Some(0) };
            let dpi = APP.with_borrow(|a| a.dpi).max(96) as f64;
            let tol = (10.0 * dpi / 96.0) / z.max(1e-4);
            let existing = CROP.with_borrow(|c| c.rect);
            let drag = match existing {
                None => {
                    let ax = ix.clamp(0.0, iw as f64);
                    let ay = iy.clamp(0.0, ih as f64);
                    Drag::Draw { anchor: (ax, ay) }
                }
                Some(r) => match hit_test(r, ix, iy, tol) {
                    Hit::Corner(idx) => {
                        let corners = r.corners();
                        Drag::Corner { opposite: corners[(idx + 2) % 4], angle: r.angle }
                    }
                    Hit::Edge(e) => Drag::Edge { edge: e, orig: r },
                    Hit::Inside => Drag::Move { start: (ix, iy), orig: r },
                    Hit::Outside => Drag::Rotate { start_angle: (iy - r.cy).atan2(ix - r.cx), orig: r },
                },
            };
            CROP.with_borrow_mut(|c| c.drag = Some(drag));
            unsafe { SetCapture(hwnd) };
            Some(0)
        }
        WM_MOUSEMOVE => {
            let drag = CROP.with_borrow(|c| c.drag)?;
            let (sx, sy) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
            let Some((ix, iy, _, iw, ih)) = screen_to_img(hwnd, sx, sy) else { return Some(0) };
            let next = apply_drag(drag, ix, iy, iw, ih);
            CROP.with_borrow_mut(|c| c.rect = Some(next));
            unsafe { InvalidateRect(hwnd, null(), 0) };
            Some(0)
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if msg == WM_LBUTTONUP && unsafe { GetCapture() } == hwnd {
                unsafe { ReleaseCapture() };
            }
            let cleared = CROP.with_borrow_mut(|c| {
                let was_draw = matches!(c.drag, Some(Drag::Draw { .. }));
                c.drag = None;
                if was_draw && c.rect.is_some_and(|r| r.w < 4.0 && r.h < 4.0) {
                    c.rect = None;
                    return true;
                }
                false
            });
            if cleared {
                unsafe { InvalidateRect(hwnd, null(), 0) };
            }
            Some(0)
        }
        WM_LBUTTONDBLCLK => Some(0),
        _ => None,
    }
}

/// Draws the darkened crop scrim, rotated selection frame, corner handles, and status hint. `top`: height of the title bar.
pub(crate) unsafe fn draw(mem: HDC, cw: i32, ch: i32, top: i32) {
    let (is_active, rect) = CROP.with_borrow(|c| (c.active, c.rect));
    if !is_active {
        return;
    }
    let Some((z, vx, vy, dpi, font)) = APP.with_borrow(|a| {
        let (z, vx, vy) = view(a, cw as f64, (ch - top).max(1) as f64)?;
        Some((z, vx, vy + top as f64, a.dpi.max(96), a.font))
    }) else {
        return;
    };
    unsafe {
        let saved = SaveDC(mem);
        if let Some(r) = rect {
            let pts: [POINT; 4] = r.corners().map(|(ix, iy)| POINT {
                x: (vx + ix * z).round() as i32,
                y: (vy + iy * z).round() as i32,
            });
            let rgn = CreatePolygonRgn(pts.as_ptr(), 4, ALTERNATE);
            if !rgn.is_null() {
                ExtSelectClipRgn(mem, rgn, RGN_DIFF);
                DeleteObject(rgn as _);
            }
            // Darken outside the crop polygon using a 1x1 black DIB with AlphaBlend.
            dim_rect(mem, cw, ch, 140);
            if saved != 0 { RestoreDC(mem, saved); }

            let pen = CreatePen(PS_SOLID, (2 * dpi / 96).max(1), 0x00FF_FFFF);
            let old_pen = SelectObject(mem, pen as _);
            let old_brush = SelectObject(mem, GetStockObject(NULL_BRUSH));
            Polygon(mem, pts.as_ptr(), 4);
            SelectObject(mem, old_pen);
            SelectObject(mem, old_brush);
            DeleteObject(pen as _);

            // Corner handles
            let hs = (4 * dpi / 96).max(3);
            let white = CreateSolidBrush(0x00FF_FFFF);
            let dark = CreateSolidBrush(0x0018_1616);
            for p in pts {
                let outer = RECT { left: p.x - hs - 1, top: p.y - hs - 1, right: p.x + hs + 2, bottom: p.y + hs + 2 };
                let inner = RECT { left: p.x - hs, top: p.y - hs, right: p.x + hs + 1, bottom: p.y + hs + 1 };
                FillRect(mem, &outer, dark);
                FillRect(mem, &inner, white);
            }
            DeleteObject(white as _);
            DeleteObject(dark as _);
        } else {
            dim_rect(mem, cw, ch, 90);
            if saved != 0 { RestoreDC(mem, saved); }
        }

        // Top HUD hint pill
        let hud = match rect {
            Some(r) => {
                let deg = (r.angle.to_degrees() % 360.0).round() as i32;
                trf!("photoview.crop.hint_ready", r.w.round() as i32, r.h.round() as i32, deg)
            }
            None => tr!("photoview.crop.hint_draw").to_string(),
        };
        let pill_h = 30 * dpi / 96;
        let pad = 12 * dpi / 96;
        let old_f = SelectObject(mem, font as _);
        let wide_hud = wide(&hud);
        let mut trc = RECT { left: 0, top: 0, right: cw, bottom: pill_h };
        DrawTextW(mem, wide_hud.as_ptr(), -1, &mut trc, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        let pw = (trc.right - trc.left + pad * 2).min(cw - pad * 2).max(0);
        let px0 = (cw - pw) / 2;
        let py0 = top + 12 * dpi / 96;
        if pw > 0 {
        let pill_bg = CreateSolidBrush(0x0024_2222);
        let pill_rc = RECT { left: px0, top: py0, right: px0 + pw, bottom: py0 + pill_h };
        FillRect(mem, &pill_rc, pill_bg);
        DeleteObject(pill_bg as _);
        SetBkMode(mem, TRANSPARENT as _);
        SetTextColor(mem, 0x00F0_F0F0);
        let mut text_rc = pill_rc;
        DrawTextW(mem, wide_hud.as_ptr(), -1, &mut text_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        SelectObject(mem, old_f);
    }
}

unsafe fn dim_rect(mem: HDC, cw: i32, ch: i32, alpha: u8) {
    unsafe {
        let tmp = CreateCompatibleDC(mem);
        if tmp.is_null() {
            return;
        }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 1,
            biHeight: -1,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut core::ffi::c_void = null_mut();
        let bmp = CreateDIBSection(tmp, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() && !bits.is_null() {
            *(bits as *mut u32) = 0xFF00_0000;
            let old = SelectObject(tmp, bmp as _);
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: 0 };
            AlphaBlend(mem, 0, 0, cw, ch, tmp, 0, 0, 1, 1, bf);
            SelectObject(tmp, old);
        }
        if !bmp.is_null() {
            DeleteObject(bmp as _);
        }
        DeleteDC(tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_detects_corners_edges_inside_and_outside_when_rotated() {
        let r = CropRect { cx: 100.0, cy: 100.0, w: 60.0, h: 40.0, angle: std::f64::consts::FRAC_PI_2 };
        assert_eq!(hit_test(r, 100.0, 100.0, 5.0), Hit::Inside);
        assert_eq!(hit_test(r, 200.0, 200.0, 5.0), Hit::Outside);
        let corners = r.corners();
        for (i, &(x, y)) in corners.iter().enumerate() {
            assert_eq!(hit_test(r, x, y, 5.0), Hit::Corner(i));
            let next = corners[(i + 1) % 4];
            assert_eq!(hit_test(r, (x + next.0) * 0.5, (y + next.1) * 0.5, 5.0), Hit::Edge(i));
        }
    }

    #[test]
    fn the_pointer_marks_what_is_under_it_below_the_title_bar() {
        // never shown; the picture is placed by the size of a real window
        let hwnd = unsafe { CreateWindowExW(0, wide("STATIC").as_ptr(), wide("").as_ptr(), WS_POPUP, 0, 0, 800, 600, null_mut(), null_mut(), null_mut(), null()) };
        assert!(!hwnd.is_null());
        for (w, h) in [(3000, 4000), (4000, 2000), (100, 50)] {
            APP.with_borrow_mut(|a| a.img = Some(std::sync::Arc::new(crate::decode::Img { w, h, bgra: vec![] })));
            let (top, cw, ch) = canvas_dims(hwnd);
            let (z, x, y) = APP.with_borrow(|a| view(a, cw, ch)).unwrap();
            for (ix, iy) in [(0.0, 0.0), (w as f64, h as f64)] {
                let (gx, gy, ..) = screen_to_img(hwnd, (x + ix * z).round() as i32, (top + y + iy * z).round() as i32).unwrap();
                assert!((gx - ix).abs() <= 1.0 / z && (gy - iy).abs() <= 1.0 / z, "{w}x{h}: {ix},{iy} became {gx},{gy}");
            }
        }
        APP.with_borrow_mut(|a| a.img = None);
        unsafe { DestroyWindow(hwnd) };
    }

    #[test]
    fn corner_drag_keeps_opposite_corner_anchored_at_min_size() {
        let out = apply_drag(Drag::Corner { opposite: (100.0, 100.0), angle: 0.0 }, 101.0, 101.0, 200, 200);
        assert_eq!((out.w, out.h), (4.0, 4.0));
        assert_eq!((out.cx, out.cy), (102.0, 102.0));
    }

    #[test]
    fn rotate_drag_wraps_angle_into_signed_pi_range() {
        let orig = CropRect { cx: 50.0, cy: 50.0, w: 40.0, h: 40.0, angle: 3.0 };
        let out = apply_drag(Drag::Rotate { start_angle: 0.0, orig }, 50.0, 100.0, 200, 200);
        assert!(out.angle >= -std::f64::consts::PI && out.angle <= std::f64::consts::PI);
    }
}
