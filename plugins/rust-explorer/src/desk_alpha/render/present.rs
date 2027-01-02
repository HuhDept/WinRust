use super::*;
use crate::wm::WM_DESK_RENDER;

impl Surface {
    /// A complete bitmap is not enough: a hover updates only its tile on screen.
    /// After a missed frame, ask for one full render even if the pointer stays still.
    pub(super) unsafe fn finish_frame(&mut self, list: HWND, dc: Option<PaintDc>, shown: bool) {
        if matches!(dc, Some(PaintDc::Print(_))) {
            // WM_PRINTCLIENT draws into somebody else's DC, not the desktop.
            self.ready &= shown;
            return;
        }
        self.ready = shown;
        if shown {
            self.retry_used = false;
        } else if !self.retry_used {
            self.retry_used = true;
            // Do not call request_render here: its synchronous fallback would re-enter the borrowed surface.
            if PostMessageW(list, WM_DESK_RENDER, 0, 0) == 0 { InvalidateRect(list, ptr::null(), 0); }
        }
    }

    pub(super) unsafe fn present(&self, list: HWND, live: bool, r: RECT, dc: Option<PaintDc>, screen_valid: bool) -> bool {
        if live {
            let target = super::surface_hwnd(list);
            let (pt0, sz) = (POINT { x: 0, y: 0 }, SIZE { cx: self.w, cy: self.h });
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let partial = r.left > 0 || r.top > 0 || r.right < self.w || r.bottom < self.h;
            let (x, y) = desk::list_offset();
            let dst = POINT { x, y };
            let ulwi = UPDATELAYEREDWINDOWINFO { cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32, hdcDst: ptr::null_mut(), pptDst: &dst, psize: &sz, hdcSrc: self.dc, pptSrc: &pt0, crKey: 0, pblend: &bf, dwFlags: ULW_ALPHA, prcDirty: &r };
            return (partial && UpdateLayeredWindowIndirect(target, &ulwi) != 0)
                || UpdateLayeredWindow(target, ptr::null_mut(), &dst, &sz, self.dc, &pt0, 0, &bf, ULW_ALPHA) != 0;
        }
        let hdc = match dc {
            Some(PaintDc::Window(hdc, _) | PaintDc::Print(hdc)) => hdc,
            None => GetDC(list),
        };
        if hdc.is_null() { return false; }
        let ok = BitBlt(hdc, r.left, r.top, r.right - r.left, r.bottom - r.top, self.dc, r.left, r.top, SRCCOPY) != 0;
        if dc.is_none() { ReleaseDC(list, hdc); }
        // BeginPaint clips hdc to ps.rcPaint; when the screen was not already valid, a clipped blit leaves icons outside rcPaint unpresented.
        let covered = match dc {
            Some(PaintDc::Window(_, clip)) if !screen_valid => {
                clip.left <= r.left && clip.top <= r.top && clip.right >= r.right && clip.bottom >= r.bottom
            }
            _ => true,
        };
        ok && covered
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missed_frame_requests_one_full_paint_until_the_window_recovers() {
        unsafe {
            let h = CreateWindowExW(0, crate::w("STATIC").as_ptr(), ptr::null(), WS_POPUP, 0, 0, 320, 200,
                ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null());
            assert!(!h.is_null());
            let take_retry = || PeekMessageW(&mut std::mem::zeroed(), h, WM_DESK_RENDER, WM_DESK_RENDER, PM_REMOVE) != 0;
            let mut s = Surface::default();
            let full = RECT { left: 0, top: 0, right: 320, bottom: 200 };
            let r = RECT { left: 10, top: 10, right: 50, bottom: 50 };
            let mut dst = Surface::default();
            assert!(dst.ensure(320, 200));
            let paint = Some(PaintDc::Window(dst.dc, full));
            let ok = s.present(h, false, r, paint, false);
            assert!(!ok, "BitBlt with no source DC must fail");
            s.finish_frame(h, paint, ok);
            assert!(!s.ready);
            assert!(take_retry());
            assert!(s.ensure(320, 200));
            s.finish_frame(h, Some(PaintDc::Print(dst.dc)), true);
            assert!(!s.ready, "printing did not restore the desktop");
            s.finish_frame(h, None, false);
            assert!(!take_retry(), "no endless render loop");
            let clipped = Some(PaintDc::Window(dst.dc, r));
            assert!(!s.present(h, false, full, clipped, false), "partial BeginPaint clip must not mark an unready desktop shown");
            assert!(s.present(h, false, full, clipped, true), "partial BeginPaint clip is enough when the screen is already valid");
            SetPixel(s.dc, 20, 20, 0x123456);
            let ok = s.present(h, false, full, paint, false);
            s.finish_frame(h, paint, ok);
            assert_eq!(GetPixel(dst.dc, 20, 20), 0x123456);
            assert!(s.ready);
            assert!(!take_retry());
            let ok = s.present(h, true, r, None, true);
            assert!(!ok, "neither layered update can present to a non-layered window");
            s.finish_frame(h, None, ok);
            assert!(!s.ready);
            assert!(take_retry(), "a later failure gets its own retry");
            DestroyWindow(h);
        }
    }
}
