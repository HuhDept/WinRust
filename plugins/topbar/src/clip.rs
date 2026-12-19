//! Win+Shift+S: interactive snipping overlay (Region / Window / Full) with inline annotations
//! (Pen, Box, Arrow, Blur, Undo), resizable floating Pin preview, external Edit, Save, and Copy.
//! Runs on its own thread and message loop so a busy bar cannot stall it.
mod ui;
use self::ui::{DragKind, Handle, Mode, Rect, SelAction, SelBarLayout, Stroke, Tool, TopAction, TopBarLayout};
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::DwmGetWindowAttribute,
        Gdi::*,
        GdiPlus::{
            FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
            GdipDeletePen, GdipDrawLine, GdipDrawPath, GdipFillPath, GdipSetPenEndCap, GdipSetPenStartCap, GdipSetPixelOffsetMode, GdipSetSmoothingMode, GpBrush, GpGraphics, GpPath, GpPen,
            GpSolidFill, LineCapRound, PixelOffsetModeHalf, SmoothingModeAntiAlias, UnitPixel,
        },
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winrust_common::style::{icon_face, on_accent, pal, rgb, ui_face};

/// The file of the last saved region ("": clipboard only), for the bar's notice (taken by `clip_notice`).
pub static DONE: Mutex<Option<String>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

const STROKE_COLOR: u32 = rgb(255, 69, 58);

struct St {
    orig: HBITMAP,
    dim: HBITMAP,
    vx: i32,
    vy: i32,
    w: i32,
    h: i32,
    scale: f32,
    mode: Mode,
    sel: Option<Rect>,
    drag: Option<DragKind>,
    tool: Option<Tool>,
    strokes: Vec<Stroke>,
    active_stroke: Option<Stroke>,
    windows: Vec<Rect>,
    hover_win: Option<Rect>,
    hover_top: Option<TopAction>,
    hover_sel: Option<SelAction>,
    top_bar: TopBarLayout,
    app: String, // foreground program when the overlay opened, for %window
    f_ui: HFONT,
    f_ico: HFONT,
    f_dim: HFONT,
}

thread_local! {
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
}

/// The dimmed screen is up and a region is being picked.
pub fn running() -> bool {
    BUSY.load(Relaxed)
}

pub fn start() {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        unsafe { run() };
        BUSY.store(false, Relaxed);
    });
}

fn to_win_rect(r: Rect) -> RECT {
    RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

fn argb(c: u32, alpha: u8) -> u32 {
    ((alpha as u32) << 24) | ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

fn top_item_meta(act: TopAction) -> (&'static str, &'static str) {
    match act {
        TopAction::Mode(Mode::Region) => ("\u{E7A8}", t!("Область", "Region")),
        TopAction::Mode(Mode::Window) => ("\u{E737}", t!("Окно", "Window")),
        TopAction::Mode(Mode::Full) => ("\u{E740}", t!("Весь", "Full")),
        TopAction::Close => ("\u{E8BB}", ""),
    }
}

fn sel_item_meta(act: SelAction) -> (&'static str, &'static str) {
    match act {
        SelAction::Tool(Tool::Pen) => ("\u{E76D}", t!("Перо", "Pen")),
        SelAction::Tool(Tool::Rect) => ("\u{E739}", t!("Рамка", "Box")),
        SelAction::Tool(Tool::Arrow) => ("\u{E72A}", t!("Стрелка", "Arrow")),
        SelAction::Tool(Tool::Blur) => ("\u{E80A}", t!("Размыть", "Blur")),
        SelAction::Undo => ("\u{E7A7}", ""),
        SelAction::Pin => ("\u{E718}", t!("Закреп.", "Pin")),
        SelAction::Edit => ("\u{E790}", t!("Изм.", "Edit")),
        SelAction::Save => ("\u{E74E}", t!("Сохр.", "Save")),
        SelAction::Copy => ("\u{E8C8}", t!("Копир.", "Copy")),
        SelAction::Clear => ("\u{E8BB}", ""),
    }
}

fn handle_cursor(h: Handle) -> *const u16 {
    match h {
        Handle::NW | Handle::SE => IDC_SIZENWSE,
        Handle::NE | Handle::SW => IDC_SIZENESW,
        Handle::N | Handle::S => IDC_SIZENS,
        Handle::E | Handle::W => IDC_SIZEWE,
    }
}

/// Enumerates visible, non-cloaked top-level window bounds in overlay-local coordinates.
unsafe fn collect_windows(vx: i32, vy: i32, bounds: Rect) -> Vec<Rect> {
    struct Ctx {
        vx: i32,
        vy: i32,
        bounds: Rect,
        out: Vec<Rect>,
    }
    unsafe extern "system" fn cb(w: HWND, lp: LPARAM) -> i32 {
        let ctx = &mut *(lp as *mut Ctx);
        if IsWindowVisible(w) == 0 || IsIconic(w) != 0 {
            return 1;
        }
        let mut cloaked: u32 = 0;
        DwmGetWindowAttribute(w, 14, &mut cloaked as *mut u32 as _, 4);
        if cloaked != 0 {
            return 1;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(w, class.as_mut_ptr(), 32).max(0) as usize;
        let cls = String::from_utf16_lossy(&class[..n]);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "WinRustClip" | "Shell_TrayWnd") {
            return 1;
        }
        let mut r: RECT = zeroed();
        if DwmGetWindowAttribute(w, 9, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32) != 0 {
            GetWindowRect(w, &mut r);
        }
        let local = Rect { left: r.left - ctx.vx, top: r.top - ctx.vy, right: r.right - ctx.vx, bottom: r.bottom - ctx.vy }.clamp_to(ctx.bounds);
        if local.w() >= 32 && local.h() >= 32 {
            ctx.out.push(local);
        }
        1
    }
    let mut ctx = Ctx { vx, vy, bounds, out: Vec::new() };
    EnumWindows(Some(cb), &mut ctx as *mut Ctx as LPARAM);
    ctx.out
}

unsafe fn run() {
    // physical pixels on every monitor: with system awareness a secondary monitor at another scale is cut short (#77)
    windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(-4isize as _);
    let (vx, vy, w, h) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
    if w <= 0 || h <= 0 {
        return;
    }
    let scr = GetDC(null_mut());
    let scale = (GetDeviceCaps(scr, LOGPIXELSX as i32) as f32 / 96.0).max(1.0);
    let (mem, dd, one) = (CreateCompatibleDC(scr), CreateCompatibleDC(scr), CreateCompatibleDC(scr));
    let (orig, dim, black) = (CreateCompatibleBitmap(scr, w, h), CreateCompatibleBitmap(scr, w, h), CreateCompatibleBitmap(scr, 1, 1));
    let (o1, o2, o3) = (SelectObject(mem, orig), SelectObject(dd, dim), SelectObject(one, black));
    BitBlt(mem, 0, 0, w, h, scr, vx, vy, SRCCOPY | 0x4000_0000); // CAPTUREBLT: layered windows too
    BitBlt(dd, 0, 0, w, h, mem, 0, 0, SRCCOPY);
    PatBlt(one, 0, 0, 1, 1, BLACKNESS);
    AlphaBlend(dd, 0, 0, w, h, one, 0, 0, 1, 1, BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 120, AlphaFormat: 0 });
    SelectObject(mem, o1);
    SelectObject(dd, o2);
    SelectObject(one, o3);
    for d in [mem, dd, one] {
        DeleteDC(d);
    }
    DeleteObject(black);
    ReleaseDC(null_mut(), scr);

    let bounds = Rect { left: 0, top: 0, right: w, bottom: h };
    let primary = Rect { left: -vx, top: -vy, right: -vx + GetSystemMetrics(SM_CXSCREEN), bottom: -vy + GetSystemMetrics(SM_CYSCREEN) }.clamp_to(bounds);
    let windows = collect_windows(vx, vy, bounds);
    let top_bar = ui::top_bar_layout(primary, scale);
    let f_ui = CreateFontW(-((12.0 * scale).round() as i32), 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, super::wide(ui_face()).as_ptr());
    let f_ico = CreateFontW(-((13.0 * scale).round() as i32), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, super::wide(icon_face()).as_ptr());
    let f_dim = CreateFontW(-((12.0 * scale).round() as i32), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, super::wide(ui_face()).as_ptr());

    ST.set(Some(St {
        orig,
        dim,
        vx,
        vy,
        w,
        h,
        scale,
        mode: Mode::Region,
        sel: None,
        drag: None,
        tool: None,
        strokes: Vec::new(),
        active_stroke: None,
        windows,
        hover_win: None,
        hover_top: None,
        hover_sel: None,
        top_bar,
        app: super::window_name(GetForegroundWindow()),
        f_ui,
        f_ico,
        f_dim,
    }));

    let (cls, hi) = (super::wide("WinRustClip"), GetModuleHandleW(null()));
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = hi;
    wc.hCursor = LoadCursorW(null_mut(), IDC_CROSS);
    wc.lpszClassName = cls.as_ptr();
    RegisterClassW(&wc); // 0 when it exists already (a second clip): fine
    let hw = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, cls.as_ptr(), null(), WS_POPUP | WS_VISIBLE, vx, vy, w, h, null_mut(), null_mut(), hi, null());
    if !hw.is_null() {
        super::force_fg(hw);
        let mut m: MSG = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    DeleteObject(f_ui);
    DeleteObject(f_ico);
    DeleteObject(f_dim);
    DeleteObject(orig);
    DeleteObject(dim);
    ST.set(None);
}

unsafe fn draw_rrect(dc: HDC, r: Rect, fill_col: u32, border_col: Option<u32>, rad: i32) {
    let (w, h) = (r.w() as f32, r.h() as f32);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let mut g: *mut GpGraphics = null_mut();
    if rad <= 0 || GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let br = CreateSolidBrush(fill_col);
        FillRect(dc, &to_win_rect(r), br);
        DeleteObject(br);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let (x, y, d) = (r.left as f32, r.top as f32, (rad as f32).min(w).min(h));
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(fill_col, 244), &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    if let Some(bc) = border_col {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(argb(bc, 255), 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

unsafe fn draw_btn(dc: HDC, r: Rect, glyph: &str, label: &str, f_ico: HFONT, f_ui: HFONT, fg: u32, bg: Option<u32>, scale: f32) {
    if let Some(c) = bg {
        draw_rrect(dc, r, c, None, (10.0 * scale).round() as i32);
    }
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, fg);
    let wg = super::wide(glyph);
    if label.is_empty() {
        let old = SelectObject(dc, f_ico);
        let mut tr = to_win_rect(r);
        DrawTextW(dc, wg.as_ptr(), -1, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        return;
    }
    let ico_w = (20.0 * scale).round() as i32;
    let pad = (7.0 * scale).round() as i32;
    let gap = (3.0 * scale).round() as i32;
    let old = SelectObject(dc, f_ico);
    let mut ir = RECT { left: r.left + pad, top: r.top, right: r.left + pad + ico_w, bottom: r.bottom };
    DrawTextW(dc, wg.as_ptr(), -1, &mut ir, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, f_ui);
    let wl = super::wide(label);
    let mut lr = RECT { left: ir.right + gap, top: r.top, right: r.right - pad, bottom: r.bottom };
    DrawTextW(dc, wl.as_ptr(), -1, &mut lr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, old);
}

unsafe fn draw_stroke(dc: HDC, orig: HBITMAP, stroke: &Stroke, ox: i32, oy: i32, scale: f32) {
    let width = (2.5 * scale).max(2.0);
    if let Stroke::Blur(a, b) = *stroke {
        let r = Rect::from_corners(a, b);
        let (rw, rh) = (r.w(), r.h());
        if rw < 6 || rh < 6 {
            return;
        }
        let block = (8.0 * scale).round().max(6.0) as i32;
        let (sw, sh) = ((rw / block).max(1), (rh / block).max(1));
        let src = CreateCompatibleDC(dc);
        let tiny_dc = CreateCompatibleDC(dc);
        let tiny_bmp = CreateCompatibleBitmap(dc, sw, sh);
        let (o1, o2) = (SelectObject(src, orig), SelectObject(tiny_dc, tiny_bmp));
        SetStretchBltMode(tiny_dc, COLORONCOLOR);
        StretchBlt(tiny_dc, 0, 0, sw, sh, src, r.left, r.top, rw, rh, SRCCOPY);
        SetStretchBltMode(dc, COLORONCOLOR);
        StretchBlt(dc, r.left - ox, r.top - oy, rw, rh, tiny_dc, 0, 0, sw, sh, SRCCOPY);
        SelectObject(src, o1);
        SelectObject(tiny_dc, o2);
        DeleteObject(tiny_bmp);
        DeleteDC(tiny_dc);
        DeleteDC(src);
        return;
    }

    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(argb(STROKE_COLOR, 255), width, UnitPixel, &mut pen) == 0 && !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        match stroke {
            Stroke::Pen(pts) => {
                for seg in pts.windows(2) {
                    GdipDrawLine(g, pen, (seg[0].0 - ox) as f32, (seg[0].1 - oy) as f32, (seg[1].0 - ox) as f32, (seg[1].1 - oy) as f32);
                }
            }
            Stroke::Rect(a, b) => {
                let r = Rect::from_corners(*a, *b);
                let (l, t, rr, bb) = ((r.left - ox) as f32, (r.top - oy) as f32, (r.right - ox) as f32, (r.bottom - oy) as f32);
                GdipDrawLine(g, pen, l, t, rr, t);
                GdipDrawLine(g, pen, rr, t, rr, bb);
                GdipDrawLine(g, pen, rr, bb, l, bb);
                GdipDrawLine(g, pen, l, bb, l, t);
            }
            Stroke::Arrow(a, b) => {
                let (ax, ay, bx, by) = ((a.0 - ox) as f32, (a.1 - oy) as f32, (b.0 - ox) as f32, (b.1 - oy) as f32);
                GdipDrawLine(g, pen, ax, ay, bx, by);
                let [w1, w2] = ui::arrow_wings((a.0 - ox, a.1 - oy), (b.0 - ox, b.1 - oy), 13.0 * scale);
                GdipDrawLine(g, pen, bx, by, w1.0, w1.1);
                GdipDrawLine(g, pen, bx, by, w2.0, w2.1);
            }
            Stroke::Blur(_, _) => {}
        }
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

unsafe fn current_sel_bar(s: &St) -> Option<SelBarLayout> {
    let sel = s.sel?;
    if s.drag.is_some() || sel.w() < 12 || sel.h() < 12 {
        return None;
    }
    let bounds = Rect { left: 0, top: 0, right: s.w, bottom: s.h };
    Some(ui::sel_bar_layout(sel, bounds, s.top_bar.bar, s.scale))
}

unsafe fn paint(hw: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(hw, &mut ps);
    let p = ps.rcPaint;
    let (pw, ph) = ((p.right - p.left).max(1), (p.bottom - p.top).max(1));
    let (hdc, back) = (CreateCompatibleDC(wdc), CreateCompatibleBitmap(wdc, pw, ph));
    let old_back = SelectObject(hdc, back);
    SetWindowOrgEx(hdc, p.left, p.top, null_mut());

    ST.with_borrow(|slot| {
        let Some(s) = slot.as_ref() else { return };
        let pal = pal();
        let mem = CreateCompatibleDC(hdc);
        let old = SelectObject(mem, s.dim);
        BitBlt(hdc, p.left, p.top, pw, ph, mem, p.left, p.top, SRCCOPY);

        let active_rect = s.sel.or(if s.mode == Mode::Window { s.hover_win } else { None });
        if let Some(r) = active_rect
            && r.w() > 2
            && r.h() > 2
        {
            let (l, t, rr, b) = (r.left.max(p.left), r.top.max(p.top), r.right.min(p.right), r.bottom.min(p.bottom));
            SelectObject(mem, s.orig);
            if rr > l && b > t {
                BitBlt(hdc, l, t, rr - l, b - t, mem, l, t, SRCCOPY);
            }
            let clip_rgn = CreateRectRgn(r.left, r.top, r.right, r.bottom);
            SelectClipRgn(hdc, clip_rgn);
            for st in &s.strokes {
                draw_stroke(hdc, s.orig, st, 0, 0, s.scale);
            }
            if let Some(st) = &s.active_stroke {
                draw_stroke(hdc, s.orig, st, 0, 0, s.scale);
            }
            SelectClipRgn(hdc, null_mut());
            DeleteObject(clip_rgn);

            let frame_br = CreateSolidBrush(pal.accent);
            FrameRect(hdc, &RECT { left: r.left - 1, top: r.top - 1, right: r.right + 1, bottom: r.bottom + 1 }, frame_br);
            FrameRect(hdc, &RECT { left: r.left - 2, top: r.top - 2, right: r.right + 2, bottom: r.bottom + 2 }, frame_br);
            if s.sel.is_some() {
                let hs = (4.0 * s.scale).round() as i32;
                let (mx, my) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                let wbr = GetStockObject(WHITE_BRUSH) as HBRUSH;
                for (hx, hy) in [
                    (r.left, r.top), (mx, r.top), (r.right, r.top),
                    (r.left, my), (r.right, my),
                    (r.left, r.bottom), (mx, r.bottom), (r.right, r.bottom),
                ] {
                    let hr = RECT { left: hx - hs, top: hy - hs, right: hx + hs, bottom: hy + hs };
                    FillRect(hdc, &hr, wbr);
                    FrameRect(hdc, &hr, frame_br);
                }
            }
            DeleteObject(frame_br);

            let bounds = Rect { left: 0, top: 0, right: s.w, bottom: s.h };
            let chip = ui::dim_chip_rect(r, bounds, s.top_bar.bar, s.scale);
            draw_rrect(hdc, chip, pal.bg, Some(pal.line), (10.0 * s.scale).round() as i32);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, pal.text);
            let old_f = SelectObject(hdc, s.f_dim);
            let txt = super::wide(&format!("{} \u{00D7} {}", r.w(), r.h()));
            let mut tr = to_win_rect(chip);
            DrawTextW(hdc, txt.as_ptr(), -1, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(hdc, old_f);
        }
        SelectObject(mem, old);
        DeleteDC(mem);

        // Top pill bar (Region | Window | Full | Close)
        draw_rrect(hdc, s.top_bar.bar, pal.bg, Some(pal.line), (16.0 * s.scale).round() as i32);
        for (act, r) in s.top_bar.items {
            let (glyph, label) = top_item_meta(act);
            let is_active = matches!(act, TopAction::Mode(m) if m == s.mode);
            let is_hover = s.hover_top == Some(act);
            let bg = if is_active { Some(pal.accent) } else if is_hover { Some(pal.hover) } else { None };
            let fg = if is_active { on_accent() } else if is_hover { pal.text } else { pal.dim };
            draw_btn(hdc, r, glyph, label, s.f_ico, s.f_ui, fg, bg, s.scale);
        }

        // Floating selection action bar (Icons + Labels)
        if let Some(sb) = current_sel_bar(s) {
            draw_rrect(hdc, sb.bar, pal.bg, Some(pal.line), (14.0 * s.scale).round() as i32);
            for (act, r) in sb.items {
                let (glyph, label) = sel_item_meta(act);
                let is_primary = act == SelAction::Copy;
                let is_active = matches!(act, SelAction::Tool(t) if s.tool == Some(t));
                let is_hover = s.hover_sel == Some(act);
                let bg = if is_primary || is_active { Some(pal.accent) } else if is_hover { Some(pal.hover) } else { None };
                let fg = if is_primary || is_active { on_accent() } else if is_hover { pal.text } else { pal.dim };
                draw_btn(hdc, r, glyph, label, s.f_ico, s.f_ui, fg, bg, s.scale);
            }
        }
    });

    BitBlt(wdc, p.left, p.top, pw, ph, hdc, p.left, p.top, SRCCOPY);
    SelectObject(hdc, old_back);
    DeleteObject(back);
    DeleteDC(hdc);
    EndPaint(hw, &ps);
}

/// Composites `orig` + all recorded annotations into a cropped `HBITMAP` for the selection.
unsafe fn render_selection_bitmap() -> Option<(HBITMAP, String, Rect, i32, i32)> {
    ST.with_borrow(|slot| {
        let s = slot.as_ref()?;
        let r = s.sel?;
        let (rw, rh) = (r.w(), r.h());
        if rw < 3 || rh < 3 {
            return None;
        }
        let scr = GetDC(null_mut());
        let (src, dst) = (CreateCompatibleDC(scr), CreateCompatibleDC(scr));
        let piece = CreateCompatibleBitmap(scr, rw, rh);
        let (o1, o2) = (SelectObject(src, s.orig), SelectObject(dst, piece));
        BitBlt(dst, 0, 0, rw, rh, src, r.left, r.top, SRCCOPY);
        for st in &s.strokes {
            draw_stroke(dst, s.orig, st, r.left, r.top, s.scale);
        }
        SelectObject(src, o1);
        SelectObject(dst, o2);
        DeleteDC(src);
        DeleteDC(dst);
        ReleaseDC(null_mut(), scr);
        Some((piece, s.app.clone(), r, s.vx, s.vy))
    })
}

enum CompleteKind {
    Copy,
    Save,
    Edit,
    Pin,
}

unsafe fn complete(hw: HWND, kind: CompleteKind) {
    let Some((piece, app, r, vx, vy)) = render_selection_bitmap() else {
        DestroyWindow(hw);
        return;
    };
    DestroyWindow(hw); // dismiss the dimmed overlay immediately before disk I/O or editor launch
    match kind {
        CompleteKind::Copy => {
            if super::copy_bitmap(piece) {
                if let Ok(mut d) = DONE.lock() {
                    *d = Some(String::new());
                }
                PostMessageW(super::BAR.load(Relaxed) as HWND, super::SNIP, 2, 0);
            }
        }
        CompleteKind::Save => {
            if let Some(path) = super::save_bitmap(piece, &app) {
                if let Ok(mut d) = DONE.lock() {
                    *d = Some(path);
                }
                PostMessageW(super::BAR.load(Relaxed) as HWND, super::SNIP, 2, 0);
            }
        }
        CompleteKind::Edit => {
            if let Some(path) = super::save_bitmap(piece, &app)
                && !path.is_empty()
            {
                super::open_editor(std::path::Path::new(&path));
            }
        }
        CompleteKind::Pin => {
            spawn_pinned_window(piece, vx + r.left, vy + r.top, r.w(), r.h());
        }
    }
}

struct PinState {
    bmp: HBITMAP,
    src_w: i32,
    src_h: i32,
}

/// Spawns a lightweight always-on-top draggable and resizable preview window showing the captured snip.
/// Drag edges/corners or scroll wheel to resize; right-click, double-click, or Esc closes it and frees its bitmap.
fn spawn_pinned_window(bmp: HBITMAP, x: i32, y: i32, w: i32, h: i32) {
    let bmp_raw = bmp as isize;
    std::thread::spawn(move || unsafe {
        windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(-4isize as _);
        let (cls, hi) = (super::wide("WinRustSnipPin"), GetModuleHandleW(null()));
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(pin_proc);
        wc.style = CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW;
        wc.hInstance = hi;
        wc.hCursor = LoadCursorW(null_mut(), IDC_SIZEALL);
        wc.lpszClassName = cls.as_ptr();
        RegisterClassW(&wc);
        let hw = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            null(),
            WS_POPUP | WS_THICKFRAME | WS_VISIBLE,
            x,
            y,
            w + 4,
            h + 4,
            null_mut(),
            null_mut(),
            hi,
            null(),
        );
        if hw.is_null() {
            DeleteObject(bmp_raw as HBITMAP);
            return;
        }
        let st = Box::new(PinState { bmp: bmp_raw as HBITMAP, src_w: w.max(1), src_h: h.max(1) });
        SetWindowLongPtrW(hw, GWLP_USERDATA, Box::into_raw(st) as isize);
        SetWindowPos(hw, null_mut(), x, y, w + 4, h + 4, SWP_NOZORDER | SWP_FRAMECHANGED);
        InvalidateRect(hw, null(), 0);
        let mut m: MSG = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
}

unsafe extern "system" fn pin_proc(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE if wp != 0 => 0,
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => {
            let mut wr: RECT = zeroed();
            GetWindowRect(hw, &mut wr);
            let (px, py) = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
            let grip = 8;
            let (l, r, t, b) = (px < wr.left + grip, px >= wr.right - grip, py < wr.top + grip, py >= wr.bottom - grip);
            match (l, r, t, b) {
                (true, _, true, _) => HTTOPLEFT as LRESULT,
                (_, true, true, _) => HTTOPRIGHT as LRESULT,
                (true, _, _, true) => HTBOTTOMLEFT as LRESULT,
                (_, true, _, true) => HTBOTTOMRIGHT as LRESULT,
                (true, _, _, _) => HTLEFT as LRESULT,
                (_, true, _, _) => HTRIGHT as LRESULT,
                (_, _, true, _) => HTTOP as LRESULT,
                (_, _, _, true) => HTBOTTOM as LRESULT,
                _ => HTCAPTION as LRESULT,
            }
        }
        WM_SIZING => {
            let ptr = GetWindowLongPtrW(hw, GWLP_USERDATA) as *const PinState;
            if !ptr.is_null() && lp != 0 {
                let st = &*ptr;
                let r = &mut *(lp as *mut RECT);
                let out = ui::pin_aspect_rect(wp as u32, Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }, st.src_w, st.src_h);
                r.left = out.left;
                r.top = out.top;
                r.right = out.right;
                r.bottom = out.bottom;
            }
            1
        }
        WM_MOUSEWHEEL => {
            let ptr = GetWindowLongPtrW(hw, GWLP_USERDATA) as *const PinState;
            if !ptr.is_null() {
                let st = &*ptr;
                let delta = ((wp >> 16) as u16 as i16) as i32;
                let factor = if delta > 0 { 1.1f64 } else { 1.0 / 1.1f64 };
                let mut wr: RECT = zeroed();
                GetWindowRect(hw, &mut wr);
                let (cx, cy) = ((wr.left + wr.right) / 2, (wr.top + wr.bottom) / 2);
                let cur_w = (wr.right - wr.left - 4).max(64) as f64;
                let nw = (cur_w * factor).round().clamp(64.0, 3840.0) as i32;
                let nh = ((nw as f64) * (st.src_h as f64) / (st.src_w as f64)).round().clamp(64.0, 2160.0) as i32;
                let (ow, oh) = (nw + 4, nh + 4);
                SetWindowPos(hw, null_mut(), cx - ow / 2, cy - oh / 2, ow, oh, SWP_NOZORDER | SWP_NOACTIVATE);
                InvalidateRect(hw, null(), 0);
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(hw, &mut ps);
            let mut rc: RECT = zeroed();
            GetClientRect(hw, &mut rc);
            let br = CreateSolidBrush(pal().accent);
            FillRect(dc, &rc, br);
            DeleteObject(br);
            let ptr = GetWindowLongPtrW(hw, GWLP_USERDATA) as *const PinState;
            if !ptr.is_null() {
                let st = &*ptr;
                let mem = CreateCompatibleDC(dc);
                let old = SelectObject(mem, st.bmp);
                SetStretchBltMode(dc, HALFTONE);
                SetBrushOrgEx(dc, 0, 0, null_mut());
                StretchBlt(dc, 2, 2, (rc.right - 4).max(1), (rc.bottom - 4).max(1), mem, 0, 0, st.src_w, st.src_h, SRCCOPY);
                SelectObject(mem, old);
                DeleteDC(mem);
            }
            EndPaint(hw, &ps);
            0
        }
        WM_NCLBUTTONDBLCLK | WM_LBUTTONDBLCLK | WM_NCRBUTTONUP | WM_RBUTTONUP => {
            DestroyWindow(hw);
            0
        }
        WM_KEYDOWN if wp == VK_ESCAPE as usize => {
            DestroyWindow(hw);
            0
        }
        WM_NCDESTROY => {
            let ptr = SetWindowLongPtrW(hw, GWLP_USERDATA, 0) as *mut PinState;
            if !ptr.is_null() {
                let st = Box::from_raw(ptr);
                if !st.bmp.is_null() {
                    DeleteObject(st.bmp);
                }
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hw, msg, wp, lp),
    }
}

unsafe fn set_mode(hw: HWND, mode: Mode) {
    ST.with_borrow_mut(|slot| {
        let Some(s) = slot.as_mut() else { return };
        s.mode = mode;
        s.tool = None;
        s.strokes.clear();
        s.active_stroke = None;
        s.drag = None;
        s.sel = if mode == Mode::Full { Some(Rect { left: 0, top: 0, right: s.w, bottom: s.h }) } else { None };
    });
    InvalidateRect(hw, null(), 0);
}

unsafe fn handle_sel_action(hw: HWND, act: SelAction) {
    match act {
        SelAction::Tool(t) => {
            ST.with_borrow_mut(|slot| {
                if let Some(s) = slot.as_mut() {
                    s.tool = if s.tool == Some(t) { None } else { Some(t) };
                }
            });
            InvalidateRect(hw, null(), 0);
        }
        SelAction::Undo => {
            ST.with_borrow_mut(|slot| {
                if let Some(s) = slot.as_mut() {
                    s.strokes.pop();
                }
            });
            InvalidateRect(hw, null(), 0);
        }
        SelAction::Clear => {
            ST.with_borrow_mut(|slot| {
                if let Some(s) = slot.as_mut() {
                    s.sel = None;
                    s.drag = None;
                    s.strokes.clear();
                    s.active_stroke = None;
                    s.tool = None;
                }
            });
            InvalidateRect(hw, null(), 0);
        }
        SelAction::Copy => complete(hw, CompleteKind::Copy),
        SelAction::Save => complete(hw, CompleteKind::Save),
        SelAction::Edit => complete(hw, CompleteKind::Edit),
        SelAction::Pin => complete(hw, CompleteKind::Pin),
    }
}

unsafe extern "system" fn proc(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pt = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint(hw);
            0
        }
        WM_LBUTTONDOWN => {
            let top_hit = ST.with_borrow(|slot| slot.as_ref().and_then(|s| ui::hit_top_bar(&s.top_bar, pt)));
            if let Some(act) = top_hit {
                match act {
                    TopAction::Mode(m) => set_mode(hw, m),
                    TopAction::Close => {
                        DestroyWindow(hw);
                    }
                }
                return 0;
            }
            let sel_hit = ST.with_borrow(|slot| slot.as_ref().and_then(|s| current_sel_bar(s).and_then(|sb| ui::hit_sel_bar(&sb, pt))));
            if let Some(act) = sel_hit {
                handle_sel_action(hw, act);
                return 0;
            }
            let mut need_capture = false;
            ST.with_borrow_mut(|slot| {
                let Some(s) = slot.as_mut() else { return };
                if let (Some(tool), Some(sel)) = (s.tool, s.sel)
                    && sel.contains(pt)
                {
                    s.active_stroke = Some(match tool {
                        Tool::Pen => Stroke::Pen(vec![pt]),
                        Tool::Rect => Stroke::Rect(pt, pt),
                        Tool::Arrow => Stroke::Arrow(pt, pt),
                        Tool::Blur => Stroke::Blur(pt, pt),
                    });
                    need_capture = true;
                    return;
                }
                if let Some(sel) = s.sel {
                    let radius = (8.0 * s.scale).round() as i32;
                    if let Some(handle) = ui::hit_handle(sel, pt, radius) {
                        s.drag = Some(DragKind::Resize { handle, orig: sel });
                        need_capture = true;
                        return;
                    }
                    if s.tool.is_none() && sel.contains(pt) {
                        s.drag = Some(DragKind::Move { start: pt, orig: sel });
                        need_capture = true;
                        return;
                    }
                }
                if s.mode == Mode::Window {
                    if let Some(win_r) = ui::window_at(&s.windows, pt) {
                        s.sel = Some(win_r);
                        s.strokes.clear();
                        s.tool = None;
                    }
                    return;
                }
                s.drag = Some(DragKind::New(pt.0, pt.1));
                s.sel = Some(Rect::from_corners(pt, pt));
                s.strokes.clear();
                s.tool = None;
                need_capture = true;
            });
            if need_capture {
                SetCapture(hw);
            }
            InvalidateRect(hw, null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let mut changed = false;
            let mut cursor = IDC_CROSS;
            ST.with_borrow_mut(|slot| {
                let Some(s) = slot.as_mut() else { return };
                let bounds = Rect { left: 0, top: 0, right: s.w, bottom: s.h };
                let clamped = (pt.0.clamp(0, s.w), pt.1.clamp(0, s.h));
                if let Some(st) = s.active_stroke.as_mut() {
                    match st {
                        Stroke::Pen(pts) => pts.push(clamped),
                        Stroke::Rect(_, b) | Stroke::Arrow(_, b) | Stroke::Blur(_, b) => *b = clamped,
                    }
                    changed = true;
                    return;
                }
                if let Some(drag) = s.drag {
                    if wp & 1 != 0 {
                        match drag {
                            DragKind::New(ax, ay) => {
                                s.sel = Some(Rect::from_corners((ax, ay), clamped));
                            }
                            DragKind::Resize { handle, orig } => {
                                s.sel = Some(ui::apply_resize(orig, handle, clamped, bounds));
                                cursor = handle_cursor(handle);
                            }
                            DragKind::Move { start, orig } => {
                                s.sel = Some(ui::apply_move(orig, start, clamped, bounds));
                                cursor = IDC_SIZEALL;
                            }
                        }
                        changed = true;
                    }
                    return;
                }
                let ht = ui::hit_top_bar(&s.top_bar, pt);
                let hs = current_sel_bar(s).and_then(|sb| ui::hit_sel_bar(&sb, pt));
                let over_ui = ht.is_some() || hs.is_some();
                if over_ui {
                    cursor = IDC_HAND;
                } else if let Some(sel) = s.sel {
                    let radius = (8.0 * s.scale).round() as i32;
                    if let Some(handle) = ui::hit_handle(sel, pt, radius) {
                        cursor = handle_cursor(handle);
                    } else if s.tool.is_none() && sel.contains(pt) {
                        cursor = IDC_SIZEALL;
                    }
                }
                if ht != s.hover_top || hs != s.hover_sel {
                    s.hover_top = ht;
                    s.hover_sel = hs;
                    changed = true;
                }
                if s.mode == Mode::Window && s.sel.is_none() {
                    let hw_r = if over_ui { None } else { ui::window_at(&s.windows, pt) };
                    if hw_r != s.hover_win {
                        s.hover_win = hw_r;
                        changed = true;
                    }
                }
            });
            SetCursor(LoadCursorW(null_mut(), cursor));
            if changed {
                InvalidateRect(hw, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let mut changed = false;
            ST.with_borrow_mut(|slot| {
                let Some(s) = slot.as_mut() else { return };
                if let Some(st) = s.active_stroke.take() {
                    s.strokes.push(st);
                    changed = true;
                    return;
                }
                if s.drag.take().is_some() {
                    if s.sel.is_some_and(|r| r.w() < 12 || r.h() < 12) {
                        s.sel = None;
                    }
                    changed = true;
                }
            });
            if changed {
                InvalidateRect(hw, null(), 0);
            }
            0
        }
        WM_RBUTTONDOWN => {
            DestroyWindow(hw);
            0
        }
        WM_KEYDOWN => {
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            if wp == VK_ESCAPE as usize {
                let had_sel = ST.with_borrow(|slot| slot.as_ref().is_some_and(|s| s.sel.is_some()));
                if had_sel {
                    handle_sel_action(hw, SelAction::Clear);
                } else {
                    DestroyWindow(hw);
                }
            } else if ctrl && wp == b'Z' as usize {
                handle_sel_action(hw, SelAction::Undo);
            } else if (ctrl && wp == b'C' as usize) || wp == VK_RETURN as usize {
                complete(hw, CompleteKind::Copy);
            } else if ctrl && wp == b'S' as usize {
                complete(hw, CompleteKind::Save);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hw, msg, wp, lp),
    }
}
