//! Aero Peek-style full-window live preview overlay for hovered taskbar preview cards (#4471).
//! Uses documented DWM thumbnails on a click-through non-layered overlay positioned below the bar and preview popup.

use super::*;
use super::icons::fit_thumbnail;
use super::preview_state::{PV, PV_BAR, PVWND, PreviewCard};
use windows_sys::Win32::Graphics::Dwm::{DWM_BB_ENABLE, DWM_BLURBEHIND, DwmEnableBlurBehindWindow};

pub(super) const TIMER: usize = 2; // on PVWND (timer 1 is hold hysteresis)
pub(super) const DELAY_MS: u32 = 300;
const CLASS: &str = "topbar_peek";

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum PeekTarget {
    Window(isize),
    Group(Vec<(isize, [i32; 4])>),
}

impl PeekTarget {
    pub(super) fn from_card(card: &PreviewCard) -> Self {
        match card {
            PreviewCard::Window(w) => Self::Window(*w as isize),
            PreviewCard::Group { members, .. } => Self::Group(
                members.iter().map(|&(w, r)| (w as isize, [r.left, r.top, r.right, r.bottom])).collect(),
            ),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) enum PeekState { #[default] Idle, Pending(PeekTarget), Active(PeekTarget) }

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum PeekAction { None, Arm(u32), Show(PeekTarget), Hide }

#[derive(Default)]
pub(super) struct PeekMachine { state: PeekState }

impl PeekMachine {
    pub(super) fn on_hover(&mut self, enabled: bool, target: Option<PeekTarget>) -> PeekAction {
        let Some(target) = target.filter(|_| enabled) else { return self.on_cancel(); };
        match &self.state {
            PeekState::Idle => { self.state = PeekState::Pending(target); PeekAction::Arm(DELAY_MS) }
            PeekState::Pending(cur) if *cur == target => PeekAction::None,
            PeekState::Pending(_) => { self.state = PeekState::Pending(target); PeekAction::Arm(DELAY_MS) }
            PeekState::Active(cur) if *cur == target => PeekAction::None,
            PeekState::Active(_) => { self.state = PeekState::Active(target.clone()); PeekAction::Show(target) }
        }
    }

    pub(super) fn on_timer(&mut self) -> PeekAction {
        let PeekState::Pending(target) = std::mem::take(&mut self.state) else { return PeekAction::None; };
        self.state = PeekState::Active(target.clone());
        PeekAction::Show(target)
    }

    pub(super) fn on_cancel(&mut self) -> PeekAction {
        if matches!(self.state, PeekState::Idle) { return PeekAction::None; }
        self.state = PeekState::Idle;
        PeekAction::Hide
    }
}

/// Restored screen rectangle for a minimized window from its `WINDOWPLACEMENT` workspace rect and monitor info.
pub(super) fn minimized_target_rect(normal_work: RECT, work: RECT, monitor: RECT, restore_maximized: bool) -> RECT {
    if restore_maximized { return work; }
    let (dx, dy) = (work.left - monitor.left, work.top - monitor.top);
    RECT { left: normal_work.left + dx, top: normal_work.top + dy, right: normal_work.right + dx, bottom: normal_work.bottom + dy }
}

/// Tight bounding box covering every non-empty screen rectangle in `rects`.
pub(super) fn bounding_rect(rects: &[RECT]) -> Option<RECT> {
    let mut iter = rects.iter().copied().filter(|r| r.right > r.left && r.bottom > r.top);
    let mut b = iter.next()?;
    for r in iter {
        b.left = b.left.min(r.left);
        b.top = b.top.min(r.top);
        b.right = b.right.max(r.right);
        b.bottom = b.bottom.max(r.bottom);
    }
    Some(b)
}

/// Thumbnail destination in overlay-local coordinates, aspect-fitted to `src` inside `screen_rect`.
pub(super) fn local_dest(screen_rect: RECT, origin: (i32, i32), src: SIZE) -> Option<RECT> {
    let area = RECT { left: screen_rect.left - origin.0, top: screen_rect.top - origin.1, right: screen_rect.right - origin.0, bottom: screen_rect.bottom - origin.1 };
    fit_thumbnail(area, src)
}

thread_local! {
    static MACHINE: RefCell<PeekMachine> = RefCell::new(PeekMachine::default());
    static OVERLAY: Cell<HWND> = const { Cell::new(null_mut()) };
    static THUMBS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn enabled() -> bool { opt(Opt::PreviewPeek) != 0 }

pub(super) unsafe fn hover(pv: HWND, sel: Option<usize>) {
    let target = sel.and_then(|k| PV.with_borrow(|p| p.cards.get(k).map(PeekTarget::from_card)));
    let action = MACHINE.with_borrow_mut(|m| m.on_hover(enabled(), target));
    apply(pv, action);
}

pub(super) unsafe fn on_timer(pv: HWND) {
    KillTimer(pv, TIMER);
    if pv.is_null() || IsWindowVisible(pv) == 0 { cancel(pv); return; }
    let action = MACHINE.with_borrow_mut(PeekMachine::on_timer);
    apply(pv, action);
}

pub(super) unsafe fn cancel(pv: HWND) {
    if !pv.is_null() { KillTimer(pv, TIMER); }
    let action = MACHINE.with_borrow_mut(PeekMachine::on_cancel);
    apply(pv, action);
}

pub(crate) unsafe fn cancel_global() { cancel(PVWND.get()); }

pub(crate) unsafe fn shutdown() {
    cancel_global();
    let w = OVERLAY.replace(null_mut());
    if !w.is_null() && IsWindow(w) != 0 { DestroyWindow(w); }
}

unsafe fn apply(pv: HWND, action: PeekAction) {
    match action {
        PeekAction::None => {}
        PeekAction::Arm(ms) => if !pv.is_null() { SetTimer(pv, TIMER, ms, None); },
        PeekAction::Show(target) => { if !pv.is_null() { KillTimer(pv, TIMER); } show(&target); }
        PeekAction::Hide => { if !pv.is_null() { KillTimer(pv, TIMER); } hide(); }
    }
}

unsafe extern "system" fn peek_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut r: RECT = zeroed();
            GetClientRect(hwnd, &mut r);
            PatBlt(dc, 0, 0, r.right, r.bottom, BLACKNESS);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn ensure_overlay() -> HWND {
    let cur = OVERLAY.get();
    if !cur.is_null() && IsWindow(cur) != 0 { return cur; }
    let hi = GetModuleHandleW(null());
    let cls = wide(CLASS);
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(peek_proc), hInstance: hi, lpszClassName: cls.as_ptr(), ..zeroed() });
    // Non-layered DWM window so DwmRegisterThumbnail composites cleanly above its transparent client surface.
    let w = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        cls.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null(),
    );
    if !w.is_null() {
        let bb = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE, fEnable: 1, hRgnBlur: null_mut(), fTransitionOnMaximized: 0 };
        let _ = DwmEnableBlurBehindWindow(w, &bb);
        OVERLAY.set(w);
    }
    w
}

unsafe fn target_rect(w: HWND) -> Option<RECT> {
    if IsIconic(w) != 0 {
        let mut wp: WINDOWPLACEMENT = zeroed();
        wp.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(w, &mut wp) == 0 { return None; }
        let mon = MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if mon.is_null() || GetMonitorInfoW(mon, &mut mi) == 0 { return None; }
        let r = minimized_target_rect(wp.rcNormalPosition, mi.rcWork, mi.rcMonitor, wp.flags & WPF_RESTORETOMAXIMIZED != 0);
        return (r.right > r.left && r.bottom > r.top).then_some(r);
    }
    let mut r: RECT = zeroed();
    (GetWindowRect(w, &mut r) != 0 && r.right > r.left && r.bottom > r.top).then_some(r)
}

unsafe fn insert_after() -> HWND {
    let pv_bar = PV_BAR.get();
    if !pv_bar.is_null() && IsWindow(pv_bar) != 0 && IsWindowVisible(pv_bar) != 0 { return pv_bar; }
    let bar = BAR.load(Relaxed) as HWND;
    if !bar.is_null() && IsWindow(bar) != 0 && IsWindowVisible(bar) != 0 { return bar; }
    let pv = PVWND.get();
    if !pv.is_null() && IsWindow(pv) != 0 { pv } else { HWND_TOPMOST }
}

unsafe fn show(target: &PeekTarget) {
    clear_thumbs();
    let fg = GetForegroundWindow();
    let mut items: Vec<(HWND, RECT)> = Vec::new();
    match target {
        PeekTarget::Window(raw) => {
            let w = *raw as HWND;
            if IsWindow(w) != 0 && !(w == fg && IsIconic(w) == 0) && let Some(r) = target_rect(w) { items.push((w, r)); }
        }
        PeekTarget::Group(members) => {
            for &(raw, mr) in members {
                let w = raw as HWND;
                if IsWindow(w) == 0 { continue; }
                let fallback = || (mr[2] > mr[0] && mr[3] > mr[1]).then_some(RECT { left: mr[0], top: mr[1], right: mr[2], bottom: mr[3] });
                let r = if IsIconic(w) != 0 { target_rect(w) } else { target_rect(w).or_else(fallback) };
                if let Some(r) = r { items.push((w, r)); }
            }
        }
    }
    let rects: Vec<RECT> = items.iter().map(|&(_, r)| r).collect();
    let Some(bounds) = bounding_rect(&rects) else { hide(); return; };
    let ov = ensure_overlay();
    if ov.is_null() { return; }
    let origin = (bounds.left, bounds.top);
    let mut ids = Vec::with_capacity(items.len());
    for (w, sr) in items {
        let mut affinity = WDA_NONE;
        if GetWindowDisplayAffinity(w, &mut affinity) != 0 && affinity != WDA_NONE { continue; }
        let mut id = 0isize;
        if DwmRegisterThumbnail(ov, w, &mut id) != 0 { continue; }
        let mut src = SIZE { cx: 0, cy: 0 };
        let Some(dest) = (DwmQueryThumbnailSourceSize(id, &mut src) >= 0).then(|| local_dest(sr, origin, src)).flatten() else {
            DwmUnregisterThumbnail(id);
            continue;
        };
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: dest, rcSource: zeroed(), opacity: 255, fVisible: 1, fSourceClientAreaOnly: 0,
        };
        if DwmUpdateThumbnailProperties(id, &p) < 0 { DwmUnregisterThumbnail(id); continue; }
        ids.push(id);
    }
    if ids.is_empty() { hide(); return; }
    THUMBS.set(ids);
    SetWindowPos(ov, insert_after(), bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(ov, null(), 0);
}

unsafe fn clear_thumbs() {
    THUMBS.with_borrow_mut(|ids| { for id in ids.drain(..) { DwmUnregisterThumbnail(id); } });
}

unsafe fn hide() {
    clear_thumbs();
    let w = OVERLAY.get();
    if !w.is_null() && IsWindow(w) != 0 && IsWindowVisible(w) != 0 { ShowWindow(w, SW_HIDE); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_waits_for_dwell_then_switches_immediately_and_cancels_cleanly() {
        let mut m = PeekMachine::default();
        let a = PeekTarget::Window(10);
        let b = PeekTarget::Window(20);
        assert_eq!(m.on_hover(false, Some(a.clone())), PeekAction::None);
        assert_eq!(m.on_hover(true, Some(a.clone())), PeekAction::Arm(DELAY_MS));
        assert_eq!(m.on_hover(true, Some(a.clone())), PeekAction::None);
        assert_eq!(m.on_hover(true, Some(b.clone())), PeekAction::Arm(DELAY_MS));
        assert_eq!(m.on_timer(), PeekAction::Show(b.clone()));
        assert_eq!(m.on_hover(true, Some(b)), PeekAction::None);
        assert_eq!(m.on_hover(true, Some(a.clone())), PeekAction::Show(a));
        assert_eq!(m.on_hover(true, None), PeekAction::Hide);
        assert_eq!(m.on_hover(true, None), PeekAction::None);
        assert_eq!(m.on_timer(), PeekAction::None);
    }

    #[test]
    fn disabling_or_cancelling_clears_pending_and_active_peeks() {
        let mut m = PeekMachine::default();
        let a = PeekTarget::Window(10);
        assert_eq!(m.on_hover(true, Some(a.clone())), PeekAction::Arm(DELAY_MS));
        assert_eq!(m.on_hover(false, Some(a.clone())), PeekAction::Hide);
        assert_eq!(m.on_timer(), PeekAction::None);
        assert_eq!(m.on_hover(true, Some(a)), PeekAction::Arm(DELAY_MS));
        assert_eq!(m.on_timer(), PeekAction::Show(PeekTarget::Window(10)));
        assert_eq!(m.on_cancel(), PeekAction::Hide);
        assert_eq!(m.on_cancel(), PeekAction::None);
    }

    #[test]
    fn minimized_rect_uses_work_area_when_maximized_and_offsets_workspace_coords() {
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let work_top_bar = RECT { left: 0, top: 48, right: 1920, bottom: 1080 };
        let normal = RECT { left: 100, top: 50, right: 900, bottom: 650 };
        let max_r = minimized_target_rect(normal, work_top_bar, mon, true);
        assert_eq!((max_r.left, max_r.top, max_r.right, max_r.bottom), (0, 48, 1920, 1080));
        let norm_r = minimized_target_rect(normal, work_top_bar, mon, false);
        assert_eq!((norm_r.left, norm_r.top, norm_r.right, norm_r.bottom), (100, 98, 900, 698));
    }

    #[test]
    fn bounding_rect_and_local_dest_align_group_panes() {
        let left = RECT { left: 0, top: 0, right: 960, bottom: 1040 };
        let right = RECT { left: 960, top: 0, right: 1920, bottom: 1040 };
        let empty = RECT { left: 50, top: 50, right: 50, bottom: 100 };
        let b = bounding_rect(&[empty, left, right]).unwrap();
        assert_eq!((b.left, b.top, b.right, b.bottom), (0, 0, 1920, 1040));
        assert!(bounding_rect(&[empty]).is_none());
        let dst = local_dest(right, (b.left, b.top), SIZE { cx: 960, cy: 1040 }).unwrap();
        assert_eq!((dst.left, dst.top, dst.right, dst.bottom), (960, 0, 1920, 1040));
    }

    /// Live desktop DWM verification: run manually on an unlocked desktop with
    /// `cargo test --locked -p topbar --bin topbar thumbs::peek::tests::live_peek_overlay -- --ignored --nocapture --test-threads=1`.
    /// Set `WINRUST_PEEK_DEMO_DIR` to save BMP captures of each stage for visual inspection / demo GIF generation.
    #[test]
    #[ignore]
    fn live_peek_overlay_exercises_single_group_minimized_exit_and_toggle_off() {
        use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, GetPixel, GetWindowDC, ReleaseDC, FillRect};
        use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage};

        unsafe extern "system" fn solid_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if msg == WM_PAINT {
                let mut ps: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut r: RECT = zeroed();
                GetClientRect(hwnd, &mut r);
                let col = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32;
                let br = CreateSolidBrush(col);
                FillRect(dc, &r, br);
                DeleteObject(br as _);
                EndPaint(hwnd, &ps);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }

        unsafe fn pump(ms: u64) {
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_millis(ms) {
                let mut m: MSG = zeroed();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }

        unsafe fn sample_screen_rgb(x: i32, y: i32) -> (u8, u8, u8) {
            let dc = GetWindowDC(null_mut());
            let c = GetPixel(dc, x, y);
            ReleaseDC(null_mut(), dc);
            ((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8)
        }

        unsafe fn capture_region(dir: &Option<String>, name: &str, r: RECT) {
            let Some(dir) = dir.as_deref() else { return; };
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let sdc = GetWindowDC(null_mut());
            let mdc = CreateCompatibleDC(sdc);
            let mut bi: BITMAPINFO = zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 24;
            let mut bits: *mut std::ffi::c_void = null_mut();
            let bmp = CreateDIBSection(sdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(mdc, bmp as _);
            BitBlt(mdc, 0, 0, w, h, sdc, r.left, r.top, SRCCOPY);
            GdiFlush();
            let stride = ((w * 3 + 3) & !3) as usize;
            let img_size = stride * h as usize;
            let mut out = Vec::with_capacity(54 + img_size);
            out.extend_from_slice(b"BM");
            out.extend_from_slice(&((54 + img_size) as u32).to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&54u32.to_le_bytes());
            out.extend_from_slice(&40u32.to_le_bytes());
            out.extend_from_slice(&w.to_le_bytes());
            out.extend_from_slice(&h.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&24u16.to_le_bytes());
            out.extend_from_slice(&[0u8; 24]);
            out.extend_from_slice(std::slice::from_raw_parts(bits as *const u8, img_size));
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(std::path::Path::new(dir).join(name), out);
            SelectObject(mdc, old);
            DeleteObject(bmp as _);
            DeleteDC(mdc);
            ReleaseDC(null_mut(), sdc);
        }

        unsafe {
            winrust_common::dpi::per_monitor_aware_v2();
            let demo_dir = std::env::var("WINRUST_PEEK_DEMO_DIR").ok();
            let hi = GetModuleHandleW(null());
            let cls = wide("topbar_peek_live_test");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(solid_proc), hInstance: hi, lpszClassName: cls.as_ptr(), ..zeroed() });
            let mk = |title: &str, r: RECT, col: u32, ex: u32| -> HWND {
                let t = wide(title);
                let w = CreateWindowExW(ex, cls.as_ptr(), t.as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, r.left, r.top, r.right - r.left, r.bottom - r.top, null_mut(), null_mut(), hi, null());
                SetWindowLongPtrW(w, GWLP_USERDATA, col as isize);
                InvalidateRect(w, null(), 1);
                w
            };
            let cover_r = RECT { left: 120, top: 100, right: 1120, bottom: 720 };
            let cap_r = RECT { left: 140, top: 145, right: 1100, bottom: 695 };
            let single_r = RECT { left: 220, top: 190, right: 780, bottom: 540 };
            let left_r = RECT { left: 200, top: 190, right: 600, bottom: 540 };
            let right_r = RECT { left: 624, top: 190, right: 1024, bottom: 540 };
            let min_r = RECT { left: 280, top: 205, right: 860, bottom: 555 };

            let w_single = mk("Peek Target: Single Window", single_r, rgb(24, 148, 168), 0);
            let w_left = mk("Peek Target: Snap Left", left_r, rgb(224, 120, 32), 0);
            let w_right = mk("Peek Target: Snap Right", right_r, rgb(128, 72, 200), 0);
            let w_min = mk("Peek Target: Minimized", min_r, rgb(44, 168, 84), 0);
            pump(250);
            ShowWindow(w_min, SW_MINIMIZE);
            pump(200);
            let w_cover = mk("Foreground Window", cover_r, rgb(32, 36, 46), 0);
            SetWindowPos(w_cover, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            SetWindowPos(w_cover, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            SetForegroundWindow(w_cover);
            let pv_cls = wide("topbar_peek_mock_pv");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(solid_proc), hInstance: hi, lpszClassName: pv_cls.as_ptr(), ..zeroed() });
            let pv = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, pv_cls.as_ptr(), null(), WS_POPUP | WS_VISIBLE, 360, 610, 520, 60, null_mut(), null_mut(), hi, null());
            SetWindowLongPtrW(pv, GWLP_USERDATA, rgb(22, 24, 30) as isize);
            pump(250);

            PVWND.set(pv);
            PV.with_borrow_mut(|p| {
                p.cards = vec![
                    PreviewCard::Window(w_single),
                    PreviewCard::Group { members: vec![(w_left, left_r), (w_right, right_r)], work: cover_r, focus: w_left },
                    PreviewCard::Window(w_min),
                ];
            });
            options::opt_vals()[Opt::PreviewPeek as usize].store(1, Relaxed);

            // 0. Baseline: foreground window covers all targets, no overlay yet.
            let base_px = sample_screen_rgb(420, 360);
            capture_region(&demo_dir, "00_baseline.bmp", cap_r);
            assert!(OVERLAY.get().is_null() || IsWindowVisible(OVERLAY.get()) == 0);

            // 1. Single covered window: dwell arm -> timer fire -> visible DWM thumbnail over cover.
            hover(pv, Some(0));
            assert!(OVERLAY.get().is_null() || IsWindowVisible(OVERLAY.get()) == 0, "must wait for dwell");
            pump(u64::from(DELAY_MS) + 60);
            on_timer(pv);
            pump(200);
            let ov = OVERLAY.get();
            assert!(!ov.is_null() && IsWindowVisible(ov) != 0, "single window overlay should be visible");
            assert_eq!(THUMBS.with_borrow(Vec::len), 1);
            let single_px = sample_screen_rgb(420, 360);
            capture_region(&demo_dir, "01_single.bmp", cap_r);
            println!("baseline={base_px:?} single={single_px:?}");
            assert!(single_px.2 > base_px.2 + 40 && single_px.1 > base_px.1 + 40, "expected teal single window peek, got {single_px:?}");

            // 2. Snap Group: immediate switch while active -> both panes rendered side by side.
            hover(pv, Some(1));
            pump(200);
            assert_eq!(THUMBS.with_borrow(Vec::len), 2);
            let left_px = sample_screen_rgb(400, 360);
            let gap_px = sample_screen_rgb(612, 360);
            let right_px = sample_screen_rgb(820, 360);
            capture_region(&demo_dir, "02_snap_group.bmp", cap_r);
            println!("group left={left_px:?} gap={gap_px:?} right={right_px:?}");
            assert!(left_px.0 > 170 && left_px.1 > 80, "expected orange left pane, got {left_px:?}");
            assert!(right_px.2 > 140 && right_px.0 > 80, "expected purple right pane, got {right_px:?}");
            assert!(gap_px.0 < 80 && gap_px.1 < 80 && gap_px.2 < 90, "expected transparent gap showing cover, got {gap_px:?}");

            // 3. Minimized window: restored rect + cached DWM thumbnail.
            assert_ne!(IsIconic(w_min), 0);
            hover(pv, Some(2));
            pump(200);
            assert_eq!(THUMBS.with_borrow(Vec::len), 1);
            assert_ne!(IsWindowVisible(ov), 0);
            let min_px = sample_screen_rgb(500, 380);
            capture_region(&demo_dir, "03_minimized.bmp", cap_r);
            println!("minimized={min_px:?}");
            assert!(min_px.1 > base_px.1 + 40, "expected green minimized window peek, got {min_px:?}");

            // 4. Close button / pointer exit: clears thumbnails and hides overlay.
            hover(pv, None);
            pump(150);
            assert_eq!(THUMBS.with_borrow(Vec::len), 0);
            assert_eq!(IsWindowVisible(ov), 0);
            let exit_px = sample_screen_rgb(420, 360);
            capture_region(&demo_dir, "04_exit.bmp", cap_r);
            println!("after_exit={exit_px:?}");
            assert_eq!(exit_px, base_px);

            // 5. Option toggle-off: cancels active peek and ignores subsequent hovers.
            hover(pv, Some(0));
            on_timer(pv);
            pump(150);
            assert_ne!(IsWindowVisible(ov), 0);
            options::opt_vals()[Opt::PreviewPeek as usize].store(0, Relaxed);
            cancel_global();
            pump(100);
            assert_eq!(IsWindowVisible(ov), 0);
            assert_eq!(THUMBS.with_borrow(Vec::len), 0);
            hover(pv, Some(0));
            on_timer(pv);
            assert_eq!(IsWindowVisible(ov), 0);

            shutdown();
            PV.take();
            PVWND.set(null_mut());
            for w in [pv, w_cover, w_min, w_right, w_left, w_single] { DestroyWindow(w); }
        }
    }
}
