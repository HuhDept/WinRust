//! topbar flyouts: drawing the flyouts.
//! (split out of fly.rs; shares its items through `super::*`).
mod pages;
use pages::*;
pub(in crate::fly) use pages::{volume_key_delta, volume_rects, volume_size};
mod mac;
use mac::*;
pub(crate) mod classic_links;
pub(crate) mod win7;
pub(crate) use win7::*;
pub(crate) mod xp;
pub(crate) mod metro;
use metro::paint_start_metro;
#[allow(dead_code)] // Win10 Start panel, dispatched later
pub(crate) mod win10;
pub(crate) use win10::*;
pub(crate) mod action_center;
#[allow(unused_imports)]
pub(crate) use action_center::*;
#[allow(dead_code)] // classic quick flyouts, dispatched later
pub(crate) mod classic_quick;
#[allow(unused_imports)]
pub(crate) use classic_quick::*;
use super::*;

/// Flyout panel base colour: uses `dialog_surface` (e.g. `#ECE9D8` XP, `#F0F0F0` Win7/8) for classic eras
/// so pure-white `card()` tiles stand out cleanly instead of blending into `#FFFFFF` window client backgrounds.
pub(super) fn fly_bg() -> u32 {
    let r = i18n::style::resolved();
    let ext = &r.extended_palette;
    if r.era_variant.is_some() && ext.dialog_surface != ext.window_client {
        ext.dialog_surface.to_colorref().raw()
    } else {
        pal().bg
    }
}

/// A raised rounded surface: a hairline edge (a soft shadow on the light style) around `base`.
pub(super) unsafe fn surface(dc: HDC, rc: RECT, base: u32, rad: i32) {
    let r = i18n::style::resolved();
    let light = r.light;
    if light && r.flyout_shadow_in_light {
        fill(dc, RECT { top: rc.top + sc(1), bottom: rc.bottom + sc(2), ..rc }, mix(fly_bg(), pal().dim, 0.16), rad);
    }
    fill(dc, rc, if light { mix(fly_bg(), pal().line, 0.9) } else { mix(base, pal().text, 0.07) }, rad);
    fill(dc, RECT { left: rc.left + 1, top: rc.top + 1, right: rc.right - 1, bottom: rc.bottom - 1 }, base, (rad - 2).max(0));
}

/// The hairline edge of a card: the light style draws a line, the dark one lifts the base a little.
pub(super) fn edge(base: u32) -> u32 {
    if i18n::style::resolved().light { mix(fly_bg(), pal().line, 0.9) } else { mix(base, pal().text, 0.07) }
}

/// A raised rounded surface with an explicit edge: the tiles of the quick panel turn their edge accent-coloured
/// when the switch is on.
pub(super) unsafe fn panel(dc: HDC, rc: RECT, base: u32, edge: u32, rad: i32) {
    let r = i18n::style::resolved();
    if r.light && r.flyout_shadow_in_light {
        fill(dc, RECT { top: rc.top + sc(1), bottom: rc.bottom + sc(2), ..rc }, mix(fly_bg(), pal().dim, 0.16), rad);
    }
    fill(dc, rc, edge, rad);
    fill(dc, inset(rc, 1), base, (rad - 2).max(2));
}

/// The ground and the edge of what is switched on or chosen: `base` with a hint of the accent, the edge with more of it.
pub(super) fn lit(base: u32) -> (u32, u32) {
    let ground = mix(base, pal().accent, 0.2);
    (ground, mix(ground, pal().accent, 0.6))
}

/// Small grey text on a `lit` ground: `dim` moved towards `text`, as the accent in the ground takes contrast from `dim`.
pub(super) fn lit_dim(dim: u32, text: u32) -> u32 {
    mix(dim, text, 0.6)
}

pub(super) fn inset(rc: RECT, d: i32) -> RECT {
    RECT { left: rc.left + d, top: rc.top + d, right: rc.right - d, bottom: rc.bottom - d }
}

/// `alpha` with the accent colour as a GDI+ ARGB value (for [`fill_alpha`]).
pub(super) fn accent_argb(alpha: u32) -> u32 {
    let ac = pal().accent;
    let rgb = (ac & 255) << 16 | (ac & 0xFF00) | (ac >> 16 & 255);
    (alpha << 24) | rgb
}

/// Fills a rounded translucent accent highlight behind a selected text range, clamped horizontally to `bounds`.
pub(super) unsafe fn fill_selection(dc: HDC, rc: RECT, bounds: RECT) {
    let left = rc.left.max(bounds.left);
    let right = rc.right.min(bounds.right);
    if left < right && rc.top < rc.bottom {
        fill_alpha(dc, RECT { left, top: rc.top, right, bottom: rc.bottom }, accent_argb(0x48), sc(4));
    }
}

/// Fills a rounded rect with a semi-transparent ARGB colour through GDI+ (used for overlays and drag highlights).
pub(super) unsafe fn fill_alpha(dc: HDC, rc: RECT, argb: u32, rad: i32) {
    fill_outline_alpha(dc, rc, argb, 0, 0.0, rad);
}

/// Fills and/or outlines a rounded rect with semi-transparent ARGB colours through GDI+.
pub(super) unsafe fn fill_outline_alpha(dc: HDC, rc: RECT, fill_argb: u32, stroke_argb: u32, stroke_w: f32, rad: i32) {
    let rad = if i18n::style::resolved_bar().corners == i18n::style::CornerMode::Square { 0 } else { rad };
    let (w, h) = ((rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let (x, y, d) = (rc.left as f32, rc.top as f32, (rad as f32).min(w).min(h).max(1.0));
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        GdipDeleteGraphics(g);
        return;
    }
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    if fill_argb != 0 {
        let mut br: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(fill_argb, &mut br) == 0 && !br.is_null() {
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
    if stroke_argb != 0 && stroke_w > 0.0 {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(stroke_argb, stroke_w, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

// The open panel's picture and fonts, kept between its frames; released when it closes.
thread_local! { static CANVAS: RefCell<crate::surface::Surface> = RefCell::default(); }

pub(super) fn release_canvas() { CANVAS.take(); forget_moving(); }
pub(super) unsafe fn paint(hw: HWND, k: Kind) {
    let _t = crate::liquid::Span::new("panel-frame");
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(hw, &mut ps);
    let mut cr: RECT = zeroed();
    GetClientRect(hw, &mut cr);
    if cr.right <= 0 || cr.bottom <= 0 { EndPaint(hw, &ps); return; }
    BUSY.set(false);
    if k == Kind::Start { icons_new_paint(); }
    // Keep the many antialiased GDI+ writes in a CPU-accessible DIB.
    let glass = fly_glass(k);
    let needs_dib = matches!(k, Kind::Start | Kind::Menu | Kind::Quick | Kind::Volume | Kind::Mixer | Kind::Brightness) || glass;
    let mut canvas = CANVAS.take();
    if !canvas.resize(wdc, cr.right, cr.bottom, needs_dib) { EndPaint(hw, &ps); return; }
    let (dc, bits) = (canvas.dc, canvas.bits);
    let clean = SaveDC(dc); // a painter may leave a clip or colours behind
    if k == Kind::Start && !glass {
        // only what is out of date is drawn: under a moving pointer, a few rows (glass is presented as a whole)
        IntersectClipRect(dc, ps.rcPaint.left, ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom);
    }
    PatBlt(dc, 0, 0, cr.right, cr.bottom, BLACKNESS); // the smooth corners blend with what is under them
    let _frame = (glass || matches!(k, Kind::Quick | Kind::Volume)).then(|| crate::liquid::frame(dc, bits, cr.right, cr.bottom));
    if let Some(look) = menus::desktop::current(k) {
        look.paint(&mut canvas, cr);
    } else {
        paint_panel(hw, k, &mut canvas, cr, glass);
    }
    panel_keys::ring(dc, k);
    if glass {
        crate::liquid::present(hw, dc, bits, cr.right, cr.bottom);
    } else {
        BitBlt(wdc, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
    }
    RestoreDC(dc, clean);
    CANVAS.set(canvas);
    if wants_frame() {
        winrust_common::frames::next(hw, 2); // next animation frame
    } else {
        KillTimer(hw, 2);
    }
    EndPaint(hw, &ps);
}

unsafe fn paint_panel(hw: HWND, k: Kind, canvas: &mut crate::surface::Surface, cr: RECT, glass: bool) {
    let (dc, bits) = (canvas.dc, canvas.bits);
    let win7_start = k == Kind::Start && crate::start_win7();
    let xp_start = k == Kind::Start && crate::start_xp();
    let metro_start = k == Kind::Start && crate::start_metro();
    let _pb = crate::liquid::Span::new("  p-base");
    if glass {
        crate::liquid::base(hw, bits, cr.right, cr.bottom, glass_radius(k), crate::liquid::Mat::Panel, false);
    } else if !metro_start {
        let d = rr(winrust_common::style::MENU_CORNER_D);
        let bg = fly_bg();
        let border = if i18n::style::resolved().light { mix(bg, pal().line, 0.95) } else { mix(bg, pal().text, 0.14) };
        fill(dc, cr, border, d);
        fill(dc, inset(cr, 1), bg, d);
        crate::paint::atmosphere::flyout_background(dc, inset(cr, 1), win7_start);
    }
    drop(_pb);
    let _pc = crate::liquid::Span::new("  p-content");
    SetBkMode(dc, TRANSPARENT as i32);
    let (face, gface) = (ui_face(), winrust_common::style::icon_face());
    let mut font = |f, px, wt| canvas.font(f, sc(if k == Kind::Cal { mz(px) } else { px }), wt);
    let (f_txt, f_small, f_glyph, f_title, f_big) = (font(face, 13, 400), font(face, 12, 400), font(gface, 16, 400), font(face, 15, 600), font(face, 30, 600));
    let (f_semi, _f_head, f_gs, f_label, f_tiny) = (font(face, 13, 600), font(face, 18, 700), font(gface, 11, 400), font(face, 12, 600), font(face, 11, 400));
    let of = SelectObject(dc, f_txt);
    let (w, h) = size(k);
    // hover highlight that fades; the key is the element's position (flyout keys start at 1_000_000)

    let over = OVER.get();
    let hot = |a: Act| over == Some(a);
    // one pass for all the labels: each on its own cost most of a millisecond (the calendar opens its own)
    if k != Kind::Cal { winrust_common::dwrite::begin_text_frame(dc, cr.right, cr.bottom); }
    match k {
        Kind::Quick if crate::liquid_bar() => mac_quick(dc, w, h, &hot, [f_txt, f_small, f_glyph, f_gs, f_semi]),
        Kind::Quick => paint_quick(dc, k, w, h, f_txt, f_small, f_glyph, f_semi, f_gs, f_tiny),
        Kind::Volume => paint_volume(dc, w, h, f_txt, f_small, f_glyph, f_semi, f_gs),
        Kind::Cal => {
            winrust_common::dwrite::begin_text_frame(dc, cr.right, cr.bottom);
            paint_cal(dc, w, f_txt, f_small, f_glyph, f_title, f_big, f_semi, f_gs, f_label, f_tiny);
            winrust_common::dwrite::finish_text_frame();
            quick_time::paint(dc, f_glyph, f_txt);
        }
        Kind::Wifi => paint_wifi(dc, k, w, f_txt, f_small, f_glyph, f_title, f_semi, f_gs),
        Kind::Night => paint_night(dc, w, f_glyph, f_title, f_semi, f_small),
        Kind::Bt => paint_bt(dc, k, w, f_txt, f_small, f_glyph, f_title, f_semi, f_gs),
        Kind::Mixer => paint_mixer(dc, k, w, f_txt, f_small, f_glyph, f_title, f_semi, f_gs),
        Kind::Brightness => paint_displays(dc, k, w, f_txt, f_small, f_glyph, f_title, f_semi, f_gs),
        Kind::Menu => paint_menu(dc, k, w, f_txt, f_small, f_glyph, f_title, f_semi, f_gs),
        Kind::Tools => paint_tools(dc, w, h, f_glyph),
        Kind::Start if win7_start => paint_start_win7(dc, k, w, h, f_txt, f_small, f_glyph, f_semi, f_title),
        Kind::Start if xp_start => xp::paint_start_xp(dc, k, w, h, f_txt, f_small, f_glyph, f_semi, f_title),
        Kind::Start if metro_start => paint_start_metro(dc, k, w, h, f_txt, f_small, f_glyph, f_semi, f_title, font(face, if crate::start_metro_full() { 42 } else { 30 }, 300)),
        Kind::Start if crate::start_mac() => mac_start(dc, w, h, &hot, [f_txt, f_small, f_glyph, f_gs, f_semi]),
        Kind::Start => paint_start(dc, k, w, h, f_txt, f_small, f_glyph, f_semi, f_title, f_label),
    }
    if k == Kind::Start { start_bar::paint(dc); }

    if k != Kind::Cal { winrust_common::dwrite::finish_text_frame(); }
    drop(_pc);
    SelectObject(dc, of);
}

/// The section captions of the open menu (a jump list's "Tasks", "Recently closed"): small dim text over their rows, a
/// line above when they start a new section. They have no rect of their own, so they are drawn from the row layout.
pub(super) unsafe fn menu_heads(dc: HDC, f_small: HFONT, line: u32) {
    MITEMS.with_borrow(|items| {
        if !items.iter().any(|it| it.head) {
            return;
        }
        let w = mw();
        SelectObject(dc, f_small);
        for (it, (t, b)) in items.iter().zip(menu_rows().0).filter(|(it, _)| it.head) {
            if it.sep {
                fill(dc, r(12, t - 5, w - 12, t - 4), line, 0);
            }
            text(dc, &it.label, r(20, t + 8, w - 14, b), pal().dim, DT_LEFT | DT_END_ELLIPSIS);
        }
    });
}

/// What the tiles show now: the Wi-Fi signal (-1: not connected), which are switched on, and of each its icon,
/// name and state line.
unsafe fn tile_faces() -> (i32, [bool; TILES as usize], [(&'static str, String, String); TILES as usize]) {
    let (q, won) = (WIFI.get(), wifi_on());
    let ssid = NETS.with_borrow(|n| n.iter().find(|n| n.connected).map(|n| n.ssid.clone()));
    let wsub = match (q >= 0, ssid) {
        (true, Some(s)) => s,
        (true, None) => tr!("topbar.connected").into(),
        _ if !won => tr!("topbar.off").into(),
        _ => tr!("topbar.not_connected").into(),
    };
    let QuickState { access: acc, saver: eco, night_light: night, night_k, light } = QUICK_CACHE.get();
    let (bt, air) = (crate::quick::bluetooth(), crate::quick::airplane());
    let onoff = |b: Option<bool>| match b {
        Some(true) => tr!("topbar.on").to_string(),
        Some(false) => tr!("topbar.off_2").to_string(),
        None => tr!("topbar.none").to_string(),
    };
    let (hot, vpn) = (crate::quick::hotspot(), crate::quick::vpn());
    let bt_sub = {
        let connected: Vec<String> = BT_DEVS.with_borrow(|d| d.iter().filter(|x| x.connected).map(|x| x.name.clone()).collect());
        if bt == Some(true) && !connected.is_empty() { connected.join(", ") } else { onoff(bt) }
    };
    let rotation_lock = crate::quick::rotation_lock();
    let states = [won, bt == Some(true), air == Some(true), acc, eco, false, hot == Some(true), night == Some(true), false, vpn == Some(true), !light[0], crate::quiet::on(), rotation_lock];
    let vpn_sub = if crate::quick::vpn_connecting() { tr!("topbar.connecting").to_string() } else { onoff(vpn) };
    let mode = match light {
        [true, true] => tr!("topbar.light"),
        [false, false] => tr!("topbar.dark"),
        _ => tr!("topbar.custom"),
    };
    let tiles = [
        ("\u{E701}", "Wi‑Fi".to_string(), wsub),
        ("\u{E702}", tr!("topbar.bluetooth").to_string(), bt_sub),
        ("\u{E709}", tr!("topbar.airplane_mode").to_string(), onoff(air)),
        ("\u{E776}", tr!("topbar.accessibility").to_string(), onoff(Some(acc))),
        ("\u{E945}", tr!("topbar.energy_saver").to_string(), onoff(Some(eco))),
        ("\u{E7F0}", tr!("topbar.live_captions").to_string(), String::new()),
        ("\u{E704}", tr!("topbar.mobile_hotspot").to_string(), onoff(hot)),
        ("\u{E708}", night_title().to_string(), night_label(night, night_k).unwrap_or_else(|| onoff(night))),
        ("\u{E7F4}", tr!("topbar.project").to_string(), String::new()),
        ("\u{E705}", "VPN".to_string(), vpn_sub),
        ("\u{E793}", tr!("topbar.windows_mode").to_string(), mode.to_string()),
        ("\u{E7ED}", tr!("topbar.do_not_disturb").to_string(), onoff(Some(crate::quiet::on()))),
        ("\u{E755}", tr!("topbar.rotation_lock").to_string(), onoff(Some(rotation_lock))),
    ];
    (q, states, tiles)
}

pub(super) unsafe fn track(dc: HDC, rc: RECT, frac: f32) {
    draw_track(dc, rc, slider_span(Kind::Quick, false, rc), frac);
}

unsafe fn draw_track(dc: HDC, rc: RECT, span: crate::slider::Span, frac: f32) {
    let (g, m, th) = (crate::slider::track_draw(span, frac), (rc.top + rc.bottom) / 2, sc(3));
    fill(dc, RECT { left: g.left, top: m - th, right: g.right, bottom: m + th }, mix(card(), pal().text, 0.12), 2 * th);
    fill(dc, RECT { left: g.left, top: m - th, right: g.thumb_x.max(g.left + 2 * th), bottom: m + th }, pal().accent, 2 * th);
    let kr = sc(10);
    fill(dc, RECT { left: g.thumb_x - kr - 1, top: m - kr, right: g.thumb_x + kr + 1, bottom: m + kr + sc(2) }, mix(card(), 0, 0.22), 2 * kr + 2);
    fill(dc, RECT { left: g.thumb_x - kr, top: m - kr, right: g.thumb_x + kr, bottom: m + kr }, if i18n::style::resolved_bar().light { rgb(255, 255, 255) } else { mix(pal().text, card(), 0.04) }, 2 * kr);
}

/// Corner radius of a panel of glass: menus are tighter, like a Mac's.
fn glass_radius(k: Kind) -> i32 {
    match k {
        Kind::Menu => sc(12),
        Kind::Quick => sc(28), // rounder: what is in it is capsules and circles
        _ => sc(20),
    }
}

#[test]
fn small_text_on_the_lit_row_is_readable_in_every_style() {
    use winrust_common::style::{MAC_LIGHT, PALS};
    let luminance = |c: u32| {
        let part = |shift: u32| {
            let v = ((c >> shift) & 255) as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(0) + 0.7152 * part(8) + 0.0722 * part(16)
    };
    for p in PALS.iter().chain([&MAC_LIGHT]) {
        let card = if luminance(p.bg) > 0.4 { rgb(255, 255, 255) } else { mix(p.bg, p.text, 0.06) };
        let hovered = mix(mix(card, p.accent, 0.2), p.text, 0.05); // as `paint_menu` draws the current row under the pointer
        let (a, b) = (luminance(lit_dim(p.dim, p.text)), luminance(hovered));
        let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(contrast >= 4.5, "{contrast:.2} with the accent {:06x}", p.accent);
    }
}
