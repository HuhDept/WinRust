//! `topbar --zones`: the zones of a Shift-drag edited on the screen they are for. The lines between them are dragged with
//! the mouse. A process of its own, without a bar; it only writes `topbar-zones.txt`, which the bar reads at every drag.
use super::*;
use winrust_common::zones as store;

mod model;
mod paint;
use model::{Edit, Hit, Rt, handles, hit, percent_at};

struct St {
    edit: Edit,
    monitor: Rt,
    work: Rt,
    dpi: i32,
    /// the line being dragged
    drag: Option<usize>,
    hover: Option<Hit>,
}

thread_local! {
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
}

const fn t(r: RECT) -> Rt {
    (r.left, r.top, r.right, r.bottom)
}

/// `r` with the window's corner as the origin.
fn local(r: Rt, o: Rt) -> Rt {
    (r.0 - o.0, r.1 - o.1, r.2 - o.0, r.3 - o.1)
}

impl St {
    /// Window coordinates; None when a zone would be too small (the change that led there is taken back).
    fn plan(&self) -> Option<crate::snapview::zones::Plan> {
        self.edit.plan(local(self.monitor, self.monitor), local(self.work, self.monitor), self.dpi)
    }

    fn handles(&self) -> Vec<(Hit, Rt)> {
        self.plan().map_or_else(Vec::new, |p| handles(p.xs(), p.ys()[0], local(self.work, self.monitor), self.dpi))
    }

    fn change(&mut self, f: impl FnOnce(&mut Edit)) {
        let before = self.edit.clone();
        f(&mut self.edit);
        if self.plan().is_none() {
            self.edit = before;
        }
    }
}

/// Opens the editor on the monitor the pointer is on and returns when it is closed.
pub(super) unsafe fn run() {
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext};
    winrust_common::style::load_private_fonts();
    SetThreadDpiAwarenessContext(-4isize as _); // per monitor: physical pixels everywhere
    let cls = wide("winrust_zone_editor");
    let open = FindWindowW(cls.as_ptr(), null());
    if !open.is_null() {
        SetForegroundWindow(open);
        return;
    }
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon, &mut mi) == 0 {
        return;
    }
    let (mut dpi, mut dy) = (96, 96);
    GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
    let m = t(mi.rcMonitor);
    let class = store::Class::of(m.2 - m.0, m.3 - m.1);
    let edit = Edit::new(&store::Zones::load(), class);
    ST.set(Some(St { edit, monitor: m, work: t(mi.rcWork), dpi: dpi.max(96) as i32, drag: None, hover: None }));

    let hi = GetModuleHandleW(null());
    let wc = WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: cls.as_ptr(), ..zeroed() };
    RegisterClassW(&wc);
    let title = wide(t!("Редактор зон", "Zone editor", tw: "區域編輯器", uk: "Редактор зон", pl: "Edytor stref", de: "Zoneneditor", fr: "Éditeur de zones", es: "Editor de zonas"));
    let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, cls.as_ptr(), title.as_ptr(), WS_POPUP, m.0, m.1, m.2 - m.0, m.3 - m.1, null_mut(), null_mut(), hi, null());
    if h.is_null() {
        return;
    }
    SetLayeredWindowAttributes(h, 0, 0xE0, LWA_ALPHA); // the desktop shows through a little
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    let mut msg: MSG = zeroed();
    while winrust_common::msg::next(&mut msg) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe fn with<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> {
    ST.with_borrow_mut(|s| s.as_mut().map(f))
}

unsafe fn act(h: HWND, what: Hit) {
    match what {
        Hit::Cancel => {
            DestroyWindow(h);
        }
        Hit::Save => {
            if let Some((c, g, gap)) = with(|s| (s.edit.class, s.edit.grid(), s.edit.gap)) {
                store::set_grid(c, &g);
                store::set_gap(gap);
            }
            DestroyWindow(h);
        }
        other => {
            with(|s| s.change(|e| e.act(other)));
            InvalidateRect(h, null(), 0);
        }
    }
}

unsafe fn mouse_move(h: HWND, x: i32, y: i32) {
    let changed = with(|s| {
        if let Some(i) = s.drag {
            let Some(p) = s.plan() else { return false };
            let (at, before) = (percent_at(p.xs(), i, x), s.edit.clone());
            s.change(|e| e.move_line(i, at));
            return s.edit != before;
        }
        let over = hit(&s.handles(), x, y);
        std::mem::replace(&mut s.hover, over) != over
    });
    if changed == Some(true) {
        InvalidateRect(h, null(), 0);
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    match m {
        WM_PAINT => {
            ST.with_borrow(|s| if let Some(s) = s { paint::paint(h, s) });
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            mouse_move(h, x, y);
            0
        }
        WM_SETCURSOR => {
            let line = with(|s| s.drag.is_some() || matches!(s.hover, Some(Hit::Line(_)))) == Some(true);
            let hand = with(|s| s.hover.is_some()) == Some(true);
            SetCursor(LoadCursorW(null_mut(), if line { IDC_SIZEWE } else if hand { IDC_HAND } else { IDC_ARROW }));
            1
        }
        WM_LBUTTONDOWN => {
            match with(|s| hit(&s.handles(), x, y)).flatten() {
                Some(Hit::Line(i)) => {
                    with(|s| s.drag = Some(i));
                    SetCapture(h);
                    InvalidateRect(h, null(), 0);
                }
                Some(other) => act(h, other),
                None => {}
            }
            0
        }
        WM_LBUTTONUP => {
            if with(|s| s.drag.take().is_some()) == Some(true) {
                ReleaseCapture();
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_CAPTURECHANGED => {
            with(|s| s.drag = None);
            0
        }
        WM_MOUSEWHEEL => {
            act(h, if (wp >> 16) as i16 > 0 { Hit::MoreGap } else { Hit::LessGap });
            0
        }
        WM_KEYDOWN => {
            match wp as u16 {
                VK_ESCAPE => act(h, Hit::Cancel),
                VK_RETURN => act(h, Hit::Save),
                VK_UP => act(h, Hit::MoreRows),
                VK_DOWN => act(h, Hit::FewerRows),
                _ => {}
            }
            0
        }
        WM_DISPLAYCHANGE => {
            DestroyWindow(h); // the monitor it was measured for may be gone
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}
