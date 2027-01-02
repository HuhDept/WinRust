use super::*;
use std::result::Result::Ok;
use super::font::{desktop_logfont_for_dpi, wrap_label};
use super::input::{desk_list_sub};
use super::render::{render_core};
use std::{mem::size_of, ptr};
use crate::wm::WM_DESK_RENDER;

/// Draws the wrapped, centred label with GDI (hinted glyphs, grayscale AA) into a white-on-black DIB
/// and returns its coverage as an alpha mask. The label is `max_w` wide, uses the font's own line
/// height, and is limited to `lines` lines with `…` on the last line when the text does not fit.
unsafe fn gdi_text_mask(lf: &LOGFONTW, text: &str, max_w: i32, lines: u8, pad: i32) -> Option<(Vec<u8>, i32, i32, i32)> {
    let hdc = CreateCompatibleDC(ptr::null_mut());
    if hdc.is_null() { return None; }
    let hfont = CreateFontIndirectW(lf);
    if hfont.is_null() { DeleteDC(hdc); return None; }
    let old_font = SelectObject(hdc, hfont as HGDIOBJ);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, 0x00FF_FFFF); // COLORREF 0x00BBGGRR: white
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    GetTextMetricsW(hdc, &mut tm);
    let line_h = (tm.tmHeight + tm.tmExternalLeading).max(1);
    let measure = move |s: &str| -> i32 {
        let u: Vec<u16> = s.encode_utf16().collect();
        let mut sz: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(hdc, u.as_ptr(), u.len() as i32, &mut sz);
        sz.cx
    };
    let wrapped = wrap_label(text, max_w, lines as usize, &measure);
    let measured_h = line_h * wrapped.len() as i32;
    let (bw, bh) = (max_w + pad * 2, measured_h + pad * 2 + 2);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut bits: *mut std::ffi::c_void = ptr::null_mut();
    let bmp = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        SelectObject(hdc, old_font); DeleteObject(hfont as HGDIOBJ); DeleteDC(hdc);
        return None;
    }
    let old_bmp = SelectObject(hdc, bmp as HGDIOBJ);
    std::ptr::write_bytes(bits as *mut u8, 0, (bw * bh) as usize * 4);
    for (i, line) in wrapped.iter().enumerate() {
        let u: Vec<u16> = line.encode_utf16().collect();
        if u.is_empty() { continue; }
        let top = pad + i as i32 * line_h;
        let mut dr = RECT { left: pad, top, right: pad + max_w, bottom: top + line_h };
        DrawTextW(hdc, u.as_ptr(), u.len() as i32, &mut dr, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX);
    }
    // White on black. ClearType writes each sub-pixel's coverage into the R, G and B channels of
    // edge pixels; averaging them recovers the pixel's perceived coverage. Taking the largest
    // channel instead inflates the ink by about a third and makes the glyphs look bold.
    let alpha: Vec<u8> = std::slice::from_raw_parts(bits as *const u32, (bw * bh) as usize)
        .iter()
        .map(|&p| (((p & 0xFF) + ((p >> 8) & 0xFF) + ((p >> 16) & 0xFF) + 1) / 3) as u8)
        .collect();
    SelectObject(hdc, old_bmp);
    DeleteObject(bmp as HGDIOBJ);
    SelectObject(hdc, old_font);
    DeleteObject(hfont as HGDIOBJ);
    DeleteDC(hdc);
    Some((alpha, bw, bh, measured_h))
}

fn next_label_tick() -> u64 {
    let t = LABEL_TICK.get().wrapping_add(1);
    LABEL_TICK.set(t);
    t
}

unsafe fn build_cached_label(key: &LabelKey) -> Option<CachedLabel> {
    let max_w = key.max_w.max(24);
    let pad = 4i32; // the 5x5 blur reaches 2 px, the shadow sits 1 px down and right
    let (alpha_mask, bw, bh, measured_h) = gdi_text_mask(&desktop_logfont_for_dpi(key.dpi), &key.text, max_w, key.lines, pad)?;
    let shadow = crate::desktop::shadow::desktop_label_shadows();
    let mut final_px = composite_label(&alpha_mask, bw as usize, bh as usize, shadow).into_boxed_slice();
    let mut gp: *mut GpBitmap = ptr::null_mut();
    if GdipCreateBitmapFromScan0(bw, bh, bw * 4, PX_PARGB, final_px.as_mut_ptr() as *mut u8, &mut gp) != 0 || gp.is_null() { return None; }
    Some(CachedLabel { gp, w: bw, h: bh, text_h: measured_h, pad, used: next_label_tick(), _buf: final_px })
}

fn evict_cutoff(ticks: &mut [u64], evict: usize) -> u64 {
    let idx = evict.min(ticks.len().saturating_sub(1));
    *ticks.select_nth_unstable(idx).1
}

pub(super) unsafe fn ensure_label(text: &str, max_w: i32, font_px: f32, lines: u8, dpi: u32) -> Option<(*mut GpBitmap, i32, i32, i32, i32)> {
    let key = LabelKey { text: text.to_string(), max_w: max_w.max(24), px10: (font_px * 10.0).round() as i32, lines, dpi };
    if let Some(hit) = LABELS.with_borrow_mut(|m| m.get_mut(&key).map(|c| { c.used = next_label_tick(); (c.gp, c.w, c.h, c.text_h, c.pad) })) {
        return Some(hit);
    }
    let built = build_cached_label(&key)?;
    let info = (built.gp, built.w, built.h, built.text_h, built.pad);
    LABELS.with_borrow_mut(|m| {
        if m.len() >= 512 {
            let mut ticks: Vec<u64> = m.values().map(|c| c.used).collect();
            let cut = evict_cutoff(&mut ticks, 128);
            m.retain(|_, c| c.used > cut);
        }
        m.insert(key, built);
    });
    Some(info)
}

pub(super) unsafe fn label_height(text: &str, max_w: i32, m: &Metrics, sel: bool) -> i32 {
    let font_px = super::font::label_font_px_for_dpi(m.dpi);
    ensure_label(text, max_w, font_px, label_lines(sel), m.dpi).map_or((font_px * 1.4).ceil() as i32, |v| v.3)
}

pub(super) unsafe fn draw_crisp_marquee(g: *mut GpGraphics, mr: RECT, accent: u32) {
    let (w, h) = (mr.right - mr.left, mr.bottom - mr.top);
    if w <= 1 || h <= 1 { return; }
    GdipSetSmoothingMode(g, SmoothingModeNone);
    GdipSetPixelOffsetMode(g, PixelOffsetModeNone);
    let (mut br, mut pen) = (ptr::null_mut(), ptr::null_mut());
    if GdipCreateSolidFill(argb(66, accent), &mut br) == 0 && !br.is_null() { GdipFillRectangleI(g, br as *mut GpBrush, mr.left, mr.top, w, h); GdipDeleteBrush(br as *mut GpBrush); }
    if GdipCreatePen1(argb(225, accent), 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() { GdipDrawRectangleI(g, pen, mr.left, mr.top, w - 1, h - 1); GdipDeletePen(pen); }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
}

thread_local! {
    static LINE_HEIGHT: std::cell::Cell<Option<(u32, i32)>> = const { std::cell::Cell::new(None) };
}

/// Use the same GDI line height as the label renderer. Measure once per font / DPI.
pub(crate) unsafe fn label_line_height() -> i32 {
    let dpi = crate::ui::dpi_default();
    if let Some((d, height)) = LINE_HEIGHT.get() && d == dpi { return height; }
    let lf = desktop_logfont_for_dpi(dpi);
    let height = gdi_text_mask(&lf, "Ag", 128, 1, 2).map_or(0, |mask| mask.3);
    if height <= 0 { return (lf.lfHeight.abs() * 4 / 3).max(1); }
    LINE_HEIGHT.set(Some((dpi, height)));
    height
}

pub unsafe fn clear_label_cache() {
    LINE_HEIGHT.set(None);
    LABELS.with_borrow_mut(|m| m.clear());
    SYS_FONT.with_borrow_mut(|f| *f = None);
    super::font::clear_font_cache();
}

fn rects_eq(a: &[RECT], b: &[RECT]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.left == y.left && x.top == y.top && x.right == y.right && x.bottom == y.bottom)
}

pub(super) fn mark_surface_dirty() {
    SURFACE_DIRTY.set(true);
    SURFACE.with(|s| if let Ok(mut s) = s.try_borrow_mut() { s.ready = false; });
}

#[allow(dead_code)]
pub(super) fn surface_is_ready() -> bool {
    !SURFACE_DIRTY.get() && SURFACE.with(|s| s.try_borrow().is_ok_and(|s| s.ready))
}

/// Absorb transient live-wallpaper host hides (e.g. Wallpaper Engine switching scenes) for 2.5 s
/// regardless of whether timer 9 (150 ms) or timer 7 (2 s) is driving `check_live`.
const LIVE_EXIT_GRACE: std::time::Duration = std::time::Duration::from_millis(2500);

thread_local! {
    static LIVE_EXIT_SINCE: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
}

fn next_live_state(
    was_live: bool,
    active: bool,
    since: Option<std::time::Instant>,
    now: std::time::Instant,
    grace: std::time::Duration,
) -> (bool, Option<std::time::Instant>) {
    if active { return (true, None); }
    if !was_live { return (false, None); }
    let start = since.unwrap_or(now);
    if now.saturating_duration_since(start) < grace { (true, Some(start)) } else { (false, None) }
}

/// Returns the HWND that owns the `WS_EX_LAYERED` surface for `list`: its `SHELLDLL_DefView` parent
/// on the desktop (matching Windows 11 24H2+ Explorer so `SysListView32` stays a plain child inside
/// `SHELLDLL_DefView`), or `list` itself when `list` is hosted directly in unit tests.
pub(crate) unsafe fn surface_hwnd(list: HWND) -> HWND {
    if list.is_null() { return list; }
    let parent = GetParent(list);
    if !parent.is_null() {
        let mut cls = [0u16; 32];
        let n = GetClassNameW(parent, cls.as_mut_ptr(), cls.len() as i32) as usize;
        if cls[..n].iter().copied().eq("SHELLDLL_DefView".encode_utf16()) {
            return parent;
        }
    }
    list
}

/// Switches the icon surface (`SHELLDLL_DefView` on the desktop, else `list`) between layered
/// live-wallpaper mode and direct static-wallpaper painting. While `list` is hidden, `wallpaper_input`
/// owns `SHELLDLL_DefView`'s visibility and ULW surface so `set_live` only records state.
pub unsafe fn set_live(list: HWND, active: bool, cutouts: Vec<RECT>) {
    let was = LIVE_MODE.get();
    let now = std::time::Instant::now();
    let (next_live, since) = next_live_state(was, active, LIVE_EXIT_SINCE.get(), now, LIVE_EXIT_GRACE);
    LIVE_EXIT_SINCE.set(since);
    let state_changed = STATE.with_borrow_mut(|s| {
        let ch = was != next_live || !rects_eq(&s.cutouts, &cutouts);
        s.cutouts = cutouts;
        s.pending = false;
        ch
    });
    LIVE_MODE.set(next_live);
    let list_visible = !list.is_null() && (GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE) != 0;
    if !list_visible {
        if state_changed { mark_surface_dirty(); }
        return;
    }
    let surface = surface_hwnd(list);
    let ex = GetWindowLongPtrW(surface, GWL_EXSTYLE);
    let surface_layered = (ex & WS_EX_LAYERED as isize) != 0;
    let surface_lwa = surface_layered
        && windows_sys::Win32::UI::WindowsAndMessaging::GetLayeredWindowAttributes(
            surface, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(),
        ) != 0;
    let surface_visible = (GetWindowLongW(surface, GWL_STYLE) as u32 & WS_VISIBLE) != 0;
    let need_sync = state_changed || surface_layered != next_live || surface_lwa || !surface_visible || SURFACE_DIRTY.get();
    if !need_sync { return; }
    mark_surface_dirty();
    if surface != list {
        let lex = GetWindowLongPtrW(list, GWL_EXSTYLE);
        if (lex & WS_EX_LAYERED as isize) != 0 {
            SetWindowLongPtrW(list, GWL_EXSTYLE, lex & !(WS_EX_LAYERED as isize));
        }
    }
    if !surface_visible { ShowWindow(surface, SW_SHOWNOACTIVATE); }
    if next_live {
        if !was || !surface_layered || surface_lwa {
            if surface_layered { SetWindowLongPtrW(surface, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize)); }
            SetWindowLongPtrW(surface, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
        }
        render_core(list, None, None);
    } else {
        if surface_layered { SetWindowLongPtrW(surface, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize)); }
        render_core(list, None, None);
        InvalidateRect(list, ptr::null(), 0);
    }
}

pub unsafe fn invalidate_wallpaper(list: HWND) { mark_surface_dirty(); request_render(list); }

pub unsafe fn request_render(list: HWND) {
    if list.is_null() || !ATTACHED.get() || SUPPRESS_POST.get() { return; }
    let post = STATE.with_borrow_mut(|s| if s.pending { false } else { s.pending = true; true });
    if post && PostMessageW(list, WM_DESK_RENDER, 0, 0) == 0 {
        // Message queue full or window gone: never leave `pending` stuck true (that swallowed every later render until a
        // hover happened to paint the tile directly). Clear the flag and render synchronously if we can.
        STATE.with_borrow_mut(|s| s.pending = false);
        render_core(list, None, None);
    }
}

pub(super) fn drag_ghost_bounds(g: &DragGhost) -> Option<RECT> {
    let mut bounds = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    for icon in &g.icons {
        let r = RECT { left: icon.x - 2, top: icon.y - 2, right: icon.x + icon.px + 2, bottom: icon.y + icon.px + 2 };
        bounds = rect_union(bounds, r);
    }
    if let Some([left, top, right, bottom]) = g.insert { bounds = rect_union(bounds, RECT { left, top, right, bottom }); }
    (!rect_empty(bounds)).then_some(bounds)
}

pub unsafe fn set_drag_ghost(list: HWND, ghost: Option<DragGhost>) {
    let same = STATE.with_borrow(|s| s.drag_ghost == ghost);
    if same { return; }
    let new_rect = ghost.as_ref().and_then(drag_ghost_bounds);
    let old = STATE.with_borrow_mut(|s| std::mem::replace(&mut s.drag_ghost, ghost));
    let mut dirty = new_rect.unwrap_or(RECT { left: 0, top: 0, right: 0, bottom: 0 });
    if let Some(g) = old
        && let Some(r) = drag_ghost_bounds(&g) { dirty = rect_union(dirty, r); }
    if !rect_empty(dirty) { render_core(list, Some(dirty), None); }
}

pub unsafe fn attach(list: HWND) {
    ATTACHED.set(true);
    SetWindowSubclass(list, Some(desk_list_sub), 2, 0);
    let st = GetWindowLongPtrW(list, GWL_STYLE);
    if (st & (WS_HSCROLL | WS_VSCROLL) as isize) != 0 {
        SetWindowLongPtrW(list, GWL_STYLE, st & !(WS_HSCROLL | WS_VSCROLL) as isize);
    }
}

/// Returns the surface size for `list`. In layered live-wallpaper mode `UpdateLayeredWindow` resizes the window rect
/// to `psize`, so we must use `GetWindowRect` rather than `GetClientRect` (otherwise any non-client inset such as
/// scrollbars creates a `UpdateLayeredWindow -> WM_SIZE -> shrink` loop that collapses the desktop to a tiny speck).
pub(super) unsafe fn surface_extent(list: HWND, live: bool) -> (i32, i32) {
    if live {
        let target = surface_hwnd(list);
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(target, &mut wr) == 0 { return (0, 0); }
        (wr.right - wr.left, wr.bottom - wr.top)
    } else {
        let mut cr: RECT = std::mem::zeroed();
        if GetClientRect(list, &mut cr) == 0 { return (0, 0); }
        (cr.right, cr.bottom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_bitmaps_are_cached_per_monitor_dpi() {
        crate::ui::gdiplus_start();
        unsafe {
            let px96 = super::super::font::label_font_px_for_dpi(96);
            let px192 = super::super::font::label_font_px_for_dpi(192);
            let px240 = super::super::font::label_font_px_for_dpi(240);
            assert!((px192 - px96 * 2.0).abs() <= 1.0, "200% must roughly double 100%: {} -> {}", px96, px192);
            assert!((px240 - px96 * 2.5).abs() <= 1.0, "250% must be 2.5x 100%: {} -> {}", px96, px240);
            clear_label_cache();
            let a = ensure_label("示例应用", 120, px96, 2, 96).expect("96 DPI label");
            let b = ensure_label("示例应用", 120, px192, 2, 192).expect("192 DPI label");
            let c = ensure_label("示例应用", 120, px240, 2, 240).expect("240 DPI label");
            assert!(a.1 > 0 && b.1 > 0 && c.1 > 0);
            assert_eq!(LABELS.with_borrow(|m| m.keys().filter(|k| k.dpi == 96 || k.dpi == 192 || k.dpi == 240).count()), 3, "each monitor DPI needs its own cached bitmap");
            clear_label_cache();
            assert!(LABELS.with_borrow(|m| m.is_empty()));
        }
    }

    #[test]
    fn last_row_uses_the_rendered_two_line_height_after_a_dpi_switch() {
        unsafe {
            let initial = crate::ui::sc(96) as u32;
            for (dpi, height) in [(192, 1704), (96, 1032), (144, 1368), (96, 1032), (192, 1704)] {
                crate::ui::set_dpi(dpi);
                clear_label_cache();
                let px = |v: i32| (v * dpi as i32 + 48) / 96;
                let lf = desktop_logfont_for_dpi(dpi);
                let text = gdi_text_mask(&lf, "A long desktop label to wrap over two lines", px(64), 2, 4).unwrap();
                let line = gdi_text_mask(&lf, "Ag", px(64), 1, 4).unwrap().3;
                assert_eq!(text.3, 2 * line);
                let usable = height - px(8) - px(4);
                let minimum = px(48) + px(5) + text.3 + px(2);
                let pitch = crate::desktop::readable_row_spacing(usable, px(98), minimum);
                let y = px(8) + (usable / pitch - 1) * pitch;
                let (_, _, top) = super::super::compute_tile_rect(px(40), y, px(48), px(80), text.3,
                    px(6), px(5), px(6), px(1920), height);
                assert!(top + text.3 <= height, "label clipped at {dpi} DPI");
            }
            crate::ui::set_dpi(initial);
            clear_label_cache();
        }
    }

    #[test]
    fn live_exit_hysteresis_absorbs_transient_drop() {
        let t0 = std::time::Instant::now();
        let t1 = t0 + std::time::Duration::from_millis(150);
        let t2 = t0 + std::time::Duration::from_millis(2000);
        let t3 = t0 + std::time::Duration::from_millis(2600);
        assert_eq!(next_live_state(false, false, None, t0, LIVE_EXIT_GRACE), (false, None));
        assert_eq!(next_live_state(false, true, None, t0, LIVE_EXIT_GRACE), (true, None));
        // First miss starts grace window; still stays live at 150ms and 2000ms.
        assert_eq!(next_live_state(true, false, None, t0, LIVE_EXIT_GRACE), (true, Some(t0)));
        assert_eq!(next_live_state(true, false, Some(t0), t1, LIVE_EXIT_GRACE), (true, Some(t0)));
        assert_eq!(next_live_state(true, false, Some(t0), t2, LIVE_EXIT_GRACE), (true, Some(t0)));
        // Recovery clears grace window.
        assert_eq!(next_live_state(true, true, Some(t0), t2, LIVE_EXIT_GRACE), (true, None));
        // Sustained drop past grace exits live mode.
        assert_eq!(next_live_state(true, false, Some(t0), t3, LIVE_EXIT_GRACE), (false, None));
    }

    #[test]
    fn evict_cutoff_drops_oldest_quarter_and_keeps_recent() {
        let mut ticks: Vec<u64> = (1..=512).rev().collect();
        let cut = evict_cutoff(&mut ticks, 128);
        let kept: Vec<u64> = (1..=512).filter(|&t| t > cut).collect();
        assert_eq!(cut, 129);
        assert_eq!(kept.len(), 383);
        assert_eq!(kept[0], 130);
        assert_eq!(*kept.last().unwrap(), 512);
    }

    #[test]
    fn set_live_recovers_hidden_defview_and_external_lwa_attributes() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetLayeredWindowAttributes, LWA_ALPHA, SetLayeredWindowAttributes};
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let dv_cls = crate::w("SHELLDLL_DefView");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: dv_cls.as_ptr(), ..std::mem::zeroed() });
            let pm = CreateWindowExW(WS_EX_TOOLWINDOW, crate::w("STATIC").as_ptr(), ptr::null(), WS_POPUP, -32000, -32000, 120, 120, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let dv = CreateWindowExW(0, dv_cls.as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN, 0, 0, 120, 120, pm, ptr::null_mut(), inst, ptr::null());
            let lv = CreateWindowExW(0, crate::w("SysListView32").as_ptr(), crate::w("FolderView").as_ptr(), WS_CHILD | WS_VISIBLE, 0, 0, 120, 120, dv, ptr::null_mut(), inst, ptr::null());
            assert!(!pm.is_null() && !dv.is_null() && !lv.is_null());

            // Enter live mode cleanly first, then simulate steady state (SURFACE_DIRTY = false).
            LIVE_MODE.set(false);
            LIVE_EXIT_SINCE.set(None);
            set_live(lv, true, vec![]);
            SURFACE_DIRTY.set(false);

            // External hide of SHELLDLL_DefView while SysListView32 keeps WS_VISIBLE + external LWA attributes.
            ShowWindow(dv, SW_HIDE);
            assert_eq!(GetWindowLongW(dv, GWL_STYLE) as u32 & WS_VISIBLE, 0);
            assert_ne!(SetLayeredWindowAttributes(dv, 0, 128, LWA_ALPHA), 0);
            assert_ne!(GetLayeredWindowAttributes(dv, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()), 0);

            // Even with state_changed == false and SURFACE_DIRTY == false, set_live must self-heal both.
            set_live(lv, true, vec![]);
            assert_ne!(GetWindowLongW(dv, GWL_STYLE) as u32 & WS_VISIBLE, 0, "SHELLDLL_DefView must be re-shown");
            assert_ne!(GetWindowLongW(dv, GWL_EXSTYLE) as u32 & WS_EX_LAYERED, 0, "SHELLDLL_DefView must stay WS_EX_LAYERED");
            assert_eq!(GetLayeredWindowAttributes(dv, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()), 0, "external LWA must be cleared via WS_EX_LAYERED toggle");

            LIVE_MODE.set(false);
            LIVE_EXIT_SINCE.set(None);
            SURFACE_DIRTY.set(false);
            DestroyWindow(pm);
        }
    }
}
