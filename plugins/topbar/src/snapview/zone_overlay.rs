//! The window that shows every zone of a monitor while a window is dragged with Shift held (rules: `zones`).
use super::*;
use super::overlay::{Pmv2, below, cached_accent};

/// What it shows: the dragged window, the work area it covers, the zones and the picked place.
type Shown = (isize, Rt, Vec<Rt>, Rt);

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

/// Pixels of this colour are transparent: the space around the zones.
const KEY: u32 = 0x0003_0201;
const ZONES_ALPHA: u8 = 0x98;

unsafe fn window() -> HWND {
    let p = WINDOW.get();
    if !p.is_null() && IsWindow(p) != 0 {
        return p;
    }
    let _pm = Pmv2::enter();
    let cls = wide("winrust_snap_zones");
    let wc = WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: GetModuleHandleW(null()), lpszClassName: cls.as_ptr(), ..zeroed() };
    RegisterClassW(&wc); // fails harmlessly when already registered
    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    let p = CreateWindowExW(ex, cls.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), wc.hInstance, null());
    if !p.is_null() {
        SetLayeredWindowAttributes(p, KEY, ZONES_ALPHA, LWA_ALPHA | LWA_COLORKEY);
        WINDOW.set(p);
    }
    p
}

pub(super) unsafe fn hide() {
    if SHOWN.replace(None).is_some() {
        ShowWindow(WINDOW.get(), SW_HIDE);
    }
}

/// Shows `zones` over the work area `area`, under the dragged window `w`, with `to` picked out.
pub(super) unsafe fn show(w: HWND, area: Rt, zones: &[Rt], to: Rt) {
    let same = |s: &Shown| s.0 == w as isize && s.1 == area && s.2 == zones && s.3 == to;
    if SHOWN.with_borrow(|s| s.as_ref().is_some_and(same)) {
        return;
    }
    let p = window();
    if p.is_null() {
        return;
    }
    let _pm = Pmv2::enter();
    SHOWN.set(Some((w as isize, area, zones.to_vec(), to)));
    below(p, w);
    SetWindowPos(p, null_mut(), area.0, area.1, area.2 - area.0, area.3 - area.1, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(p, null(), 0);
}

unsafe fn zone(dc: HDC, r: Rt, fill: u32, edge: u32, dpi: i32) {
    let rad = 16 * dpi / 96;
    let (brush, pen) = (CreateSolidBrush(fill), CreatePen(PS_INSIDEFRAME, (2 * dpi / 96).max(1), edge));
    let (ob, op) = (SelectObject(dc, brush as _), SelectObject(dc, pen as _));
    RoundRect(dc, r.0, r.1, r.2, r.3, rad, rad);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    DeleteObject(brush as _);
    DeleteObject(pen as _);
}

unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let screen = BeginPaint(h, &mut ps);
    let mut cr: RECT = zeroed();
    GetClientRect(h, &mut cr);
    // drawn off screen first: the zones must not blink each time the pointer moves on to the next one
    let dc = CreateCompatibleDC(screen);
    let bmp = CreateCompatibleBitmap(screen, cr.right, cr.bottom);
    if !dc.is_null() && !bmp.is_null() {
        let old = SelectObject(dc, bmp as _);
        let key = CreateSolidBrush(KEY);
        FillRect(dc, &cr, key);
        DeleteObject(key as _);
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let (accent, white) = (cached_accent(), rgb(255, 255, 255));
        SHOWN.with_borrow(|s| {
            let Some((_, area, zones, to)) = s else { return };
            let local = |r: Rt| (r.0 - area.0, r.1 - area.1, r.2 - area.0, r.3 - area.1);
            let taken = |z: &Rt| z.0 >= to.0 && z.1 >= to.1 && z.2 <= to.2 && z.3 <= to.3;
            for z in zones.iter().filter(|z| !taken(z)) {
                zone(dc, local(*z), rgb(52, 56, 64), rgb(150, 156, 168), dpi);
            }
            zone(dc, local(*to), accent, mix(accent, white, 0.6), dpi);
        });
        BitBlt(screen, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
    }
    DeleteObject(bmp as _);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            paint(h);
            0
        }
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Look at it: `cargo test -p topbar look_at_the_zones -- --ignored --nocapture` shows the zones for a few seconds.
#[test]
#[ignore = "shows a window on the real desktop"]
fn look_at_the_zones() {
    unsafe {
        let _pm = Pmv2::enter();
        let work = (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let zones = super::zones::Plan::new(&winrust_common::zones::Zones::default(), work, work, 96).expect("a super-ultrawide primary monitor");
        let to = zones.pick(POINT { x: work.2 / 2, y: work.3 / 2 }, 96);
        let zones = zones.zones();
        show(GetForegroundWindow(), work, &zones, to);
        let p = WINDOW.get();
        SetWindowPos(p, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
        let mut m: MSG = zeroed();
        while std::time::Instant::now() < until {
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&m);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let mut r: RECT = zeroed();
        GetWindowRect(p, &mut r);
        println!("zones {zones:?} picked {to:?} window {:?} visible {}", t(r), IsWindowVisible(p));
        assert!(IsWindowVisible(p) != 0 && t(r) == work);
        hide();
        assert_eq!(IsWindowVisible(p), 0);
    }
}
