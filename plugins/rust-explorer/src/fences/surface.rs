use super::*;

// ---------- painting ----------

/// The fence's colours follow the bar's background colour; its background opacity is the fence's own choice
/// (see fence_opacity), which follows the bar only until the user sets one. The sheet tabs sit on it
/// with a lifted tint (grey on a dark bar, white on a light one) so they read against the body; the text is the
/// theme's own text colour, which is white in dark mode and black in light mode.
pub(crate) struct Colors { pub(crate) body: u32, pub(crate) tab: u32, pub(crate) tab_active: u32, pub(crate) accent: u32, pub(crate) text: u32, pub(crate) dim: u32, pub(crate) line: u32, pub(crate) dark: bool }

pub(crate) fn colors() -> Colors {
    let p = style::pal();
    // luminance of the bar colour: below half is a dark bar
    let dark = luminance(p.bg) < 0.5;
    let lift = if dark { style::mix(p.bg, 0xFFFFFF, 0.06) } else { style::mix(p.bg, 0x000000, 0.06) };
    let lift_active = if dark { style::mix(p.bg, 0xFFFFFF, 0.24) } else { style::mix(p.bg, 0xFFFFFF, 0.65) };
    Colors {
        body: p.bg,
        tab: lift,
        tab_active: lift_active,
        accent: p.accent,
        text: p.text,
        dim: p.dim,
        line: if dark { style::mix(p.bg, 0xFFFFFF, 0.16) } else { style::mix(p.bg, 0x000000, 0.14) },
        dark,
    }
}

/// ARGB fill for a sheet tab pill. In multi-sheet fences the active tab gets a stronger alpha lift so it remains
/// immediately readable even on translucent fences, while inactive tabs step back softly. The one exception is a
/// fence set to its own 0 %: there every tab background is tint-free (the indicator and bold label still mark the
/// active tab). While following the bar the lift is unchanged, including at a fully transparent bar.
pub(crate) fn tab_fill_argb(c: &Colors, body_a: u8, setting: Option<u8>, active: bool, multi: bool, picked: bool) -> u32 {
    let tint = if active { c.tab_active } else { c.tab };
    if picked { return desk_icons::argb(fence_drag_alpha(body_a), tint); }
    let a = if active && multi && setting != Some(0) {
        body_a.saturating_add(90).clamp(140, 235)
    } else if !active && multi {
        if body_a == 0 { 0 } else { ((body_a as u32 * 2) / 3).max(16) as u8 }
    } else {
        body_a
    };
    desk_icons::argb(a, tint)
}

/// Text colour for a sheet tab label: active tab uses full text contrast, while inactive tabs soften in multi-sheet
/// fences so the active sheet stands out at a glance.
pub(crate) fn tab_text_color(c: &Colors, active: bool, multi: bool, picked: bool) -> u32 {
    if picked { c.dim } else if !active && multi { style::mix(c.text, c.dim, 0.55) } else { c.text }
}

/// Bottom accent indicator rect for the active sheet tab when a fence has multiple sheets.
pub(crate) fn tab_indicator_rect(tab: RECT, multi: bool, active: bool, picked: bool) -> Option<RECT> {
    if !multi || !active || picked { return None; }
    let tw = tab.right - tab.left;
    if tw <= 0 { return None; }
    let ind_w = (tw / 2).clamp(sc(14), sc(28)).min((tw - sc(4)).max(sc(4)));
    let ind_h = sc(2).max(2);
    let cx = (tab.left + tab.right) / 2;
    Some(RECT { left: cx - ind_w / 2, top: tab.bottom - ind_h, right: cx + ind_w / 2, bottom: tab.bottom })
}

/// Alpha mask for an icon shadow. Dark surfaces keep a near-black shadow for depth; light surfaces use a much lighter
/// neutral-gray drop shadow so colored icons do not acquire a heavy black outline. Icons use this mask at every
/// opacity; text uses `text_shadow_pixels` only, and only on a translucent body (see `fence_text_shadow`).
pub(crate) fn icon_shadow_pixels(pixels: &[u32], dark: bool) -> Vec<u32> {
    const GRAY: u32 = 0x0080_8080;
    pixels.iter().map(|p| {
        let a = (p >> 24) & 255;
        if a == 0 { 0 } else if dark { (a / 2) << 24 } else { (((a * 64 + 127) / 255) << 24) | GRAY }
    }).collect()
}

/// The glyph coverage of a text scratch recolored as a halo: black behind light text, white behind dark text,
/// each glyph pixel keeping its own alpha so antialiased edges fade into the halo. The painter stamps this mask
/// one pixel to every side under the text itself (see `fence_text_shadow`), which keeps the glyph readable on a
/// wallpaper of either shade showing through a transparent fence.
pub(crate) fn text_shadow_pixels(pixels: &[u32], light_text: bool) -> Vec<u32> {
    pixels.iter().map(|p| {
        let a = (p >> 24) & 255;
        if a == 0 { 0 } else if light_text { a << 24 } else { (a << 24) | 0x00FF_FFFF }
    }).collect()
}

/// The inline name box reads as a recessed field: the active tab's tint pulled back toward the body, with an accent ring.
pub(crate) fn rename_bg(c: &Colors) -> u32 { style::mix(c.tab_active, c.body, 0.35) }

/// Relative luminance of a COLORREF (0..1), the simple perceived-brightness weight.
pub(crate) fn luminance(c: u32) -> f32 {
    let (r, g, b) = (c & 255, (c >> 8) & 255, (c >> 16) & 255);
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0
}

/// The fence's compositor. A layered window shows one premultiplied ARGB surface; everything is composed into a
/// `Vec<u32>` here (straight alpha) and premultiplied at the end, because GDI+ drawing onto a DC loses the alpha
/// channel (it composites against the black behind). Shapes are filled by hand with their alpha; text and icons are
/// drawn by GDI+ onto a scratch surface each, read back, and source-over blended.
pub(crate) struct Surface { pub(crate) w: i32, pub(crate) h: i32, pub(crate) px: Vec<u32> }

impl Surface {
    pub(crate) fn new(w: i32, h: i32) -> Surface { Surface { w, h, px: vec![0; (w.max(1) * h.max(1)) as usize] } }

    /// Source-over of a straight-alpha colour onto the buffer, inside a rounded rect `r` (rad 0 = square).
    pub(crate) fn fill_round(&mut self, r: RECT, argb: u32, rad: i32) {
        let (l, t, rr, b) = (r.left.max(0), r.top.max(0), r.right.min(self.w), r.bottom.min(self.h));
        if rr <= l || b <= t { return; }
        let d = (rad as f32).min((rr - l) as f32).min((b - t) as f32);
        let (sa, sr, sg, sb) = ((argb >> 24) & 255, (argb >> 16) & 255, (argb >> 8) & 255, argb & 255);
        for y in t..b {
            for x in l..rr {
                if d > 0.0 {
                    // the four corner circles
                    let (xf, yf) = ((x as f32) + 0.5, (y as f32) + 0.5);
                    let (lt, rt, tt, bt) = ((l as f32) + d / 2.0, (rr as f32) - d / 2.0, (t as f32) + d / 2.0, (b as f32) - d / 2.0);
                    let (cx, cy) = if xf < lt && yf < tt { (lt, tt) }
                        else if xf > rt && yf < tt { (rt, tt) }
                        else if xf < lt && yf > bt { (lt, bt) }
                        else if xf > rt && yf > bt { (rt, bt) }
                        else { (-1.0, -1.0) };
                    if cx >= 0.0 && (xf - cx).powi(2) + (yf - cy).powi(2) > (d / 2.0).powi(2) { continue; }
                }
                self.blend(x, y, sa, sr, sg, sb);
            }
        }
    }

    #[inline]
    pub(crate) fn blend(&mut self, x: i32, y: i32, sa: u32, sr: u32, sg: u32, sb: u32) {
        let k = (y * self.w + x) as usize;
        let d = self.px[k];
        let da = (d >> 24) & 255;
        let oa = sa + da * (255 - sa) / 255;
        if oa == 0 { self.px[k] = 0; return; }
        let mix = |s: u32, d: u32| if sa == 255 { s } else { (s * sa + d * da * (255 - sa) / 255) / oa };
        self.px[k] = (oa << 24) | (mix(sr, (d >> 16) & 255) << 16) | (mix(sg, (d >> 8) & 255) << 8) | mix(sb, d & 255);
    }

    /// Source-over a premultiplied RGBA scratch surface (DirectWrite grayscale coverage on a layered surface). The
    /// destination stores straight alpha, so recover each covered pixel's color by dividing out its coverage (`over`
    /// would multiply by alpha a second time and darken antialiased edges).
    pub(crate) fn over_premultiplied(&mut self, scratch: &[u32], sw: i32, sh: i32, x0: i32, y0: i32) {
        for sy in 0..sh {
            let y = y0 + sy;
            if y < 0 || y >= self.h { continue; }
            for sx in 0..sw {
                let x = x0 + sx;
                if x < 0 || x >= self.w { continue; }
                let s = scratch[(sy * sw + sx) as usize];
                let sa = (s >> 24) & 255;
                if sa == 0 { continue; }
                let straight = |c: u32| ((c * 255 + sa / 2) / sa).min(255);
                self.blend(x, y, sa, straight((s >> 16) & 255), straight((s >> 8) & 255), straight(s & 255));
            }
        }
    }

    /// Source-over a straight-alpha scratch surface (read back from a GDI+ bitmap) at (x0, y0).
    pub(crate) fn over(&mut self, scratch: &[u32], sw: i32, sh: i32, x0: i32, y0: i32) {
        for sy in 0..sh {
            let y = y0 + sy;
            if y < 0 || y >= self.h { continue; }
            for sx in 0..sw {
                let x = x0 + sx;
                if x < 0 || x >= self.w { continue; }
                let s = scratch[(sy * sw + sx) as usize];
                let sa = (s >> 24) & 255;
                if sa == 0 { continue; }
                self.blend(x, y, sa, (s >> 16) & 255, (s >> 8) & 255, s & 255);
            }
        }
    }

    /// Premultiplies the buffer in place for UpdateLayeredWindow.
    pub(crate) fn premultiply(&mut self) {
        for p in self.px.iter_mut() {
            let v = *p;
            let a = (v >> 24) & 255;
            if a == 255 || a == 0 { continue; }
            let f = |c: u32| (c * a + 127) / 255;
            *p = (a << 24) | (f((v >> 16) & 255) << 16) | (f((v >> 8) & 255) << 8) | f(v & 255);
        }
    }
}

/// A GDI+ scratch surface: a 32-bit DIB section with a memory DC, read back as straight alpha pixels.
pub(crate) struct Scratch { pub(crate) dc: HDC, pub(crate) bmp: HBITMAP, pub(crate) bits: *mut std::ffi::c_void, pub(crate) w: i32, pub(crate) h: i32, pub(crate) old: HGDIOBJ }

impl Scratch {
    pub(crate) unsafe fn new(w: i32, h: i32) -> Option<Scratch> {
        unsafe {
        let (w, h) = (w.max(1), h.max(1));
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        let mut bits: *mut std::ffi::c_void = ptr::null_mut();
        let bmp = CreateDIBSection(ptr::null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if bmp.is_null() || bits.is_null() { return None; }
        let screen = GetDC(ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        ReleaseDC(ptr::null_mut(), screen);
        let old = SelectObject(dc, bmp);
        std::ptr::write_bytes(bits as *mut u32, 0, (w * h) as usize);
        Some(Scratch { dc, bmp, bits, w, h, old })
        }
    }

    pub(crate) unsafe fn pixels(&self) -> Vec<u32> {
        unsafe { std::slice::from_raw_parts(self.bits as *const u32, (self.w * self.h) as usize).to_vec() }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        unsafe { SelectObject(self.dc, self.old); DeleteDC(self.dc); DeleteObject(self.bmp); }
    }
}

/// Decodes the signed client x/y packed into a mouse message's lParam. Both halves must be extracted independently.
pub(crate) fn mouse_point(lp: LPARAM) -> POINT { POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 } }

/// Returns true for Windows desktop/taskbar shell window classes that should be skipped when scanning Z-order.
pub(crate) fn is_shell_window_class(utf16: &[u16]) -> bool {
    let name = String::from_utf16_lossy(utf16);
    matches!(name.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// Finds the lowest visible non-desktop, non-sibling-fence application window currently below `h` (before reaching
/// its desktop `owner`). Returns `None` if `h` is already below every ordinary application window.
pub(crate) fn lowest_app_below(h: HWND) -> Option<HWND> {
    unsafe {
        let owner = GetWindow(h, GW_OWNER);
        let mut cur = GetWindow(h, GW_HWNDNEXT);
        let mut lowest_app: Option<HWND> = None;
        let mut steps = 0;
        while !cur.is_null() && steps < 256 {
            if !owner.is_null() && cur == owner { break; }
            if IsWindowVisible(cur) != 0 {
                let cur_owner = GetWindow(cur, GW_OWNER);
                let same_desktop_group = (!owner.is_null() && cur_owner == owner) || cur_owner == h;
                if !same_desktop_group {
                    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    if GetWindowRect(cur, &mut rc) != 0 && rc.right > rc.left && rc.bottom > rc.top {
                        let mut cls = [0u16; 32];
                        let n = GetClassNameW(cur, cls.as_mut_ptr(), cls.len() as i32);
                        if !is_shell_window_class(&cls[..n.max(0) as usize]) {
                            lowest_app = Some(cur);
                        }
                    }
                }
            }
            cur = GetWindow(cur, GW_HWNDNEXT);
            steps += 1;
        }
        lowest_app
    }
}

/// Keeps a fence just above its desktop owner and below every ordinary application window without calling
/// `HWND_BOTTOM`, which can make DWM momentarily drop an owned popup behind the desktop for a frame before bouncing
/// it back above its owner (causing periodic flicker).
pub(crate) fn lower_fence(h: HWND) {
    if let Some(target) = lowest_app_below(h) {
        unsafe {
            let _ = SetWindowPos(h, target, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// Clamps a `WM_WINDOWPOSCHANGING` z-order change to sit directly behind the lowest app below `h` (or keeps the
/// current z-order when none exists) so DWM never momentarily drops the fence behind the desktop.
pub(crate) unsafe fn clamp_fence_zorder(h: HWND, lp: LPARAM) {
    if lp == 0 { return; }
    unsafe {
        let pos = &mut *(lp as *mut WINDOWPOS);
        if pos.flags & SWP_NOZORDER == 0 {
            if let Some(target) = lowest_app_below(h) { pos.hwndInsertAfter = target; }
            else { pos.flags |= SWP_NOZORDER; }
        }
    }
}

/// Repaints a layered fence immediately on `WM_SIZE` only when its dimensions actually changed, then validates the
/// region so no redundant follow-up `WM_PAINT` fires.
pub(crate) unsafe fn sync_fence_size(h: HWND, i: usize, wp: WPARAM, lp: LPARAM) {
    if note_size(h, i, wp, lp) && !PRESENTING.get() { unsafe { paint(h, i); ValidateRect(h, ptr::null()); } }
}
