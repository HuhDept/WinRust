//! Secondary bar painting.

use super::*;
use super::HOT;
use super::layout::*;

pub(super) unsafe fn paint(hwnd: HWND) {
    if use_dock(hwnd) {
        return dock::paint(hwnd);
    }
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = zeroed();
    GetClientRect(hwnd, &mut cr);
    if cr.right <= 0 || cr.bottom <= 0 {
        EndPaint(hwnd, &ps);
        return;
    }
    let r = i18n::style::resolved_bar();
    let aero_glass = crate::paint::xp_bar::aero_glass_per_pixel_active(&r);
    let alpha = bar_alpha_for(hwnd);
    let per_pixel = alpha < 255 || aero_glass;
    let dib = per_pixel || crate::dim::enabled();
    let (dc, bits) = FRAMES.with_borrow_mut(|frames| {
        let slot = frames.entry(hwnd).or_insert_with(|| Cell::new(FrameBuf::EMPTY));
        frame_buffer(slot, wdc, cr.right, cr.bottom, dib)
    });
    if dc.is_null() {
        EndPaint(hwnd, &ps);
        return;
    }
    let _pm = winrust_common::dwrite::premultiplied_scope(per_pixel); // as the main bar: `present` reads the alpha
    SetBkMode(dc, TRANSPARENT as i32);
    let [f_txt, f_small, f_glyph, f_bold] = bar_fonts();
    let of = SelectObject(dc, f_txt);
    let p = i18n::style::bar_pal();
    if floats(hwnd) {
        crate::paint::bar_background(dc, cr);
    } else {
        match r.bar_surface {
            i18n::style::BarSurfaceKind::WinXpLuna => {
                let lv = crate::paint::xp_bar::luna_variant_for(r.era_variant)
                    .unwrap_or(i18n::materials::LunaVariant::Blue);
                crate::paint::xp_bar::paint_luna_bar_bg(dc, cr, lv);
            }
            i18n::style::BarSurfaceKind::Win98Bevel => {
                if let Some(lv) = crate::paint::xp_bar::luna_variant_for(r.era_variant) {
                    crate::paint::xp_bar::paint_luna_bar_bg(dc, cr, lv);
                } else {
                    fill(dc, cr, p.bg, 0);
                    let edge = if at_top() { cr.bottom - sc(2) } else { sc(1) };
                    if !vert() {
                        fill(dc, RECT { left: 0, top: edge, right: cr.right, bottom: edge + sc(1) }, rgb(255, 255, 255), 0);
                    }
                }
            }
            i18n::style::BarSurfaceKind::Win7Aero => {
                crate::paint::win7_layer(dc, cr);
                crate::paint::xp_bar::paint_win7_aero_overlay(dc, cr, &r);
            }
            i18n::style::BarSurfaceKind::Win7Dark => {
                crate::paint::win7_layer(dc, cr);
            }
            i18n::style::BarSurfaceKind::Solid if r.era_variant.is_some() && r.extended_palette.taskbar_bg.a < 255 => {
                crate::paint::xp_bar::paint_win8_dark_bar_bg(dc, cr, &r.extended_palette);
            }
            _ => {
                if i18n::style::atmos::current().is_some() {
                    i18n::style::atmos::fill(dc, 0, 0, cr.right, cr.bottom, p.bg);
                } else {
                    fill(dc, cr, p.bg, 0);
                }
                if crate::opt(crate::Opt::FlatBar) == 0 && r.bar_surface != i18n::style::BarSurfaceKind::Solid {
                    let line = match edge_of(hwnd) {
                        workarea::Edge::Top => RECT { left: 0, top: cr.bottom - 1, right: cr.right, bottom: cr.bottom },
                        workarea::Edge::Bottom => RECT { left: 0, top: 0, right: cr.right, bottom: 1 },
                        workarea::Edge::Left => RECT { left: cr.right - 1, top: 0, right: cr.right, bottom: cr.bottom },
                        workarea::Edge::Right => RECT { left: 0, top: 0, right: 1, bottom: cr.bottom },
                    };
                    fill(dc, line, p.line, 0);
                }
            }
        }
    }
    winrust_common::dwrite::begin_text_frame(dc, cr.right, cr.bottom);
    let bg = if per_pixel { take_background(bits, cr.right, cr.bottom) } else { Vec::new() };

    if floats(hwnd) {
        dock::paint_row(hwnd, dc, cr, [f_txt, f_small, f_glyph, f_bold], alpha);
    } else { fades::with(hwnd, || if edge_of(hwnd).is_vert() {
        vertical::paint_vert(hwnd, dc, cr, [f_txt, f_small, f_glyph, f_bold]);
    } else {
        paint_horiz(hwnd, dc, cr, [f_txt, f_small, f_glyph, f_bold], alpha);
    }) }

    winrust_common::dwrite::finish_text_frame();
    if per_pixel {
        present(hwnd, wdc, dc, bits, &bg, cr, alpha, per_pixel, crate::dim::amount(hwnd));
        BG_SNAP.set(bg);
    } else {
        present(hwnd, wdc, dc, bits, &[], cr, alpha, per_pixel, crate::dim::amount(hwnd));
    }
    dock_anim::note_painted(hwnd);
    SelectObject(dc, of);
    EndPaint(hwnd, &ps);
}

unsafe fn paint_horiz(hwnd: HWND, dc: HDC, cr: RECT, fonts: [HFONT; 4], alpha: u8) {
    let [_, f_small, f_glyph, f_bold] = fonts;

    let resolved_bar = i18n::style::resolved_bar();
    let bp = i18n::style::bar_pal();
    let xp_luna = resolved_bar.bar_surface == i18n::style::BarSurfaceKind::WinXpLuna
        || crate::paint::xp_bar::luna_variant_for(resolved_bar.era_variant).is_some();
    let xp_wide = crate::xp_wide_apps();
    let (top, bot) = (bar_btn_inset(), cr.bottom - bar_btn_inset());
    let mid = (top + bot) / 2;
    let pv = crate::thumbs::pv_hot_on(hwnd);
    let hot = if pv != NONE { pv } else if HOT.get().0 == hwnd { HOT.get().1 } else { NONE };
    let fg = GetForegroundWindow();
    let list = shown(hwnd);
    let (side, kept) = right(hwnd);
    let slots = slots_for(hwnd, cr.right, &list, side.width());
    let rad = bar_btn_rad();
    let extra = is_extra(hwnd);
    BTNS.with_borrow(|btns| {
        for (slot, &i) in list.iter().enumerate() {
            let Some(b) = btns.get(i) else { continue };
            let (x, bw) = slots[slot];
            let r = RECT { left: x, top, right: x + bw, bottom: bot };
            let away = crate::opt(crate::Opt::OwnMonitor) != 0 && if extra { b.mon != 0 } else { b.mon == 0 };
            let labeled = crate::bar_labels() && i > 0 && !away && !b.wins.is_empty() && bw > sc(60);
            let act = !away && b.wins.contains(&fg);
            let att = !act && crate::paint::win10::attention(&b.wins);
            hv(i as i32, hot == i as i32); // under the active or flashing colour too, or an old hover would fade out after it
            if i == 0 {
                let hot_corner = crate::paint::is_start_hot_corner();
                let revealed = crate::paint::start_hot_corner_revealed(hot_corner, hot == 0, fly::is_open(fly::Kind::Start));
                if !revealed {
                    continue;
                }
                let start_r = if crate::paint::is_xp_start_pill() || crate::paint::is_win7_start_orb() {
                    RECT { left: x, top: 0, right: x + bw, bottom: cr.bottom }
                } else if hot_corner {
                    RECT { left: 0, top: 0, right: bw.max(sc(40)), bottom: cr.bottom }
                } else {
                    r
                };
                if hot_corner {
                    fill(dc, start_r, rgb(0x1F, 0x24, 0x2C), 0);
                    if hot == 0 || fly::is_open(fly::Kind::Start) {
                        let edge = if at_top() { start_r.bottom - sc(2).max(1) } else { start_r.top };
                        fill(dc, RECT { left: start_r.left, top: edge, right: start_r.right, bottom: edge + sc(2).max(1) }, bp.accent, 0);
                        fill(dc, RECT { left: start_r.right - 1, top: start_r.top, right: start_r.right, bottom: start_r.bottom }, mix(rgb(0x1F, 0x24, 0x2C), bp.accent, 0.65), 0);
                    }
                } else if !crate::paint::is_xp_start_pill() && !crate::paint::is_win7_start_orb() {
                    glow(dc, 0, hot == 0, r, bp.bg, bp.hover, rad);
                }
                crate::paint::start_logo(dc, start_r, hv(0, hot == 0), 0.0);
                continue;
            }
            let ic = match b.pin {
                Some(p) => PINS.with_borrow(|pins| pins.get(p).map_or(null_mut(), |p| p.icon)),
                None => b.icon,
            };
            let ic = if ic.is_null() { b.wins.first().map_or(ic, |&w| icon_of(w)) } else { ic };
            let ic = crisp_icon(b, ic);
            if xp_wide && !away && !b.wins.is_empty() {
                let show_lbl = bw >= sc(crate::buttons::wide_fit::LABEL_HIDE_THRESHOLD_DIP);
                let th = hv(i as i32, hot == i as i32);
                crate::paint::xp_bar::paint_xp_app_button(dc, r, &b.title, ic, act, att, th, 0.0, &b.wins, show_lbl);
                continue;
            }
            let classic = crate::paint::win10::enabled();
            let paint_quick_launch_rest = !(xp_luna && (away || b.wins.is_empty()));
            if classic {
                crate::paint::win10::draw(dc, r, cr, edge_of(hwnd), if away { &[] } else { &b.wins }, (hot == i as i32, act, att));
            } else if att {
                fill(dc, r, mix(bp.bg, bp.accent, 0.4), rad);
            } else if act {
                fill(dc, r, mix(bp.active, bp.accent, 0.12), rad);
            } else {
                let rest = if paint_quick_launch_rest && (labeled || (crate::win7_aero() && !away && !b.wins.is_empty())) {
                    mix(bp.bg, bp.text, 0.10)
                } else {
                    bp.bg
                };
                if rest != bp.bg {
                    fill(dc, r, rest, rad);
                }
                glow(dc, i as i32, hot == i as i32, r, rest, bp.hover, rad);
            }
            if crate::win7_aero() && !away && !b.wins.is_empty() {
                let hi = if act { 0.56 } else { 0.34 };
                let side = mix(bp.bg, rgb(255, 255, 255), if act { 0.32 } else { 0.20 });
                fill(dc, RECT { left: r.left + 1, top: r.top, right: r.right - 1, bottom: r.top + 1 }, mix(bp.bg, rgb(255, 255, 255), hi), 0);
                if act {
                    fill(dc, RECT { left: r.left + 1, top: r.top + 1, right: r.right - 1, bottom: r.top + (r.bottom - r.top) / 2 }, mix(bp.bg, rgb(255, 255, 255), 0.22), 0);
                }
                fill(dc, RECT { left: r.left, top: r.top + 1, right: r.left + 1, bottom: r.bottom - 1 }, side, 0);
                fill(dc, RECT { left: r.right - 1, top: r.top + 1, right: r.right, bottom: r.bottom - 1 }, side, 0);
                fill(dc, RECT { left: r.left + 1, top: r.bottom - 1, right: r.right - 1, bottom: r.bottom }, mix(bp.bg, 0, 0.36), 0);
            }
            if labeled {
                let isz = icon_px().min(labeled_icon_cap()).min((bot - top - sc(8)).max(sc(12)));
                let (pl, gl) = bar_label_pad();
                let ix = x + pl;
                task_icon(dc, ic, ix, mid - isz / 2 - sc(1), isz, att, &b.wins);
                let min = b.wins.iter().all(|&w| IsIconic(w) != 0);
                let tc = if classic && att { crate::paint::win10::INK } else if act || att { bp.text } else if min { mix(bp.dim, bp.text, 0.3) } else { mix(bp.text, bp.dim, 0.15) };
                text(dc, &b.title, RECT { left: ix + isz + gl, top, right: x + bw - pl, bottom: bot - sc(2) }, tc, DT_LEFT);
                let pw = if act { sc(24) } else { sc(8) };
                let col = if act || att { bp.accent } else if min { mix(bp.dim, bp.bg, 0.45) } else { bp.dim };
                app_mark(dc, RECT { left: x + (bw - pw) / 2, top: bot - bar_mark_gap(), right: x + (bw + pw) / 2, bottom: bot - sc(1) }, bw, &b.wins, col, act || att, false);
            } else {
                let isz = bar_compact_icon().min(bw - sc(6));
                task_icon(dc, ic, x + (bw - isz) / 2, mid - isz / 2 - sc(2), isz, att, &b.wins);
                if !away && !b.wins.is_empty() {
                    let pw = if act { sc(18) } else { sc(6) };
                    app_pill(dc, RECT { left: x + (bw - pw) / 2, top: bot - bar_mark_gap(), right: x + (bw + pw) / 2, bottom: bot - sc(1) }, bw, &b.wins, if act || att { bp.accent } else { bp.dim }, act || att);
                }
            }
        }
    });
    if let Some((left, len)) = search::span(&list, &slots) {
        search::paint(dc, RECT { left, top, right: left + len, bottom: bot }, hot == SEARCH, f_glyph);
    }

    let xp_systray = crate::paint::xp_bar::has_differentiated_systray(&resolved_bar);
    let tray_bg = if xp_systray { resolved_bar.extended_palette.taskbar_systray_bg.to_colorref().raw() } else { bp.bg };
    let tray_hover = if xp_systray { mix(tray_bg, bp.text, 0.16) } else { tray::hover::color() };
    if xp_systray && (side.tray || side.clock) {
        let tray_x0 = if side.tray {
            side.tray_x(cr.right, 0) - sc(4)
        } else {
            cr.right - side.clock_w - sc(4)
        };
        crate::paint::xp_bar::paint_xp_systray_bg(dc, tray_x0, cr.right, cr.bottom, &resolved_bar.extended_palette);
    }

    if side.tray {
        let cell = |k: usize| {
            let left = side.tray_x(cr.right, k);
            RECT { left, top, right: left + side.cell, bottom: bot }
        };
        glow(dc, TAPP, hot == CHEV, cell(0), tray_bg, tray_hover, sc(8));
        text(dc, if edge_of(hwnd) == workarea::Edge::Top { "⌄" } else { "⌃" }, cell(0), bp.dim, DT_CENTER);
        let size = sc(crate::tray::tray_px());
        TAPPS.with_borrow(|t| {
            for (k, &i) in kept.iter().enumerate() {
                let Some(app) = t.get(i) else { continue };
                if hot == TAPP + k as i32 {
                    fill(dc, cell(k + 1), tray_hover, sc(8));
                }
                let bounds = tray_icon_bounds(cr, &side, k, size);
                icon_contrast::draw_tray(dc, bounds.left, bounds.top, app.icon, size);
                tray_attention(dc, i, bounds.left, bounds.top, size);
            }
        });
    }

    if side.clock {
        let cb = RECT { left: cr.right - side.clock_w, top, right: cr.right - sc(6), bottom: bot };
        glow(dc, CLOCK, hot == CLOCK, cb, tray_bg, tray_hover, sc(8));
        let (tm, dt) = clock_texts();
        SelectObject(dc, f_bold);
        text(dc, &tm, RECT { bottom: if dt.is_empty() { cb.bottom } else { mid + sc(1) }, ..cb }, bp.text, DT_CENTER);
        SelectObject(dc, f_small);
        text(dc, &dt, RECT { top: mid - sc(1), ..cb }, mix(bp.dim, bp.text, 0.35), DT_CENTER);
    }

    if side.widgets_w > 0 {
        crate::widgets::paint(dc, side.widgets_x(cr.right), top, bot, alpha);
    }
}

#[cfg(test)]
mod tests {
    use winrust_common::style::{
        BarSurfaceKind, LabelCombineMode, StartLogoKind, Style, TaskbarAppsStyle, UserOverrides,
        project_bar_palette, resolve, rgb,
    };

    #[test]
    fn secondary_bar_projects_classic_era_taskbar_palettes_and_surfaces() {
        let empty = UserOverrides::default();
        let xp = project_bar_palette(resolve(Style::WinXpClassic, &empty, &empty, true));
        assert_eq!(xp.pal.bg, rgb(0x24, 0x5D, 0xDA));
        assert_eq!(xp.pal.text, rgb(255, 255, 255));
        assert_eq!(xp.start_logo, StartLogoKind::WinXpPill);
        assert!(crate::paint::xp_bar::luna_variant_for(xp.era_variant).is_some());
        assert!(crate::paint::xp_bar::has_differentiated_systray(&xp));

        let w7 = project_bar_palette(resolve(Style::Win7Classic, &empty, &empty, true));
        assert_eq!(w7.bar_surface, BarSurfaceKind::Win7Aero);
        assert_eq!(w7.pal.bg, rgb(28, 52, 78));
        assert_eq!(w7.pal.text, rgb(255, 255, 255));
        assert_eq!(w7.start_logo, StartLogoKind::Win7Orb);
        assert_eq!(w7.taskbar_apps_style, TaskbarAppsStyle::IconOnly);
        assert_eq!(w7.label_combine, LabelCombineMode::Icons);

        let w8 = project_bar_palette(resolve(Style::Win8Classic, &empty, &empty, true));
        assert_eq!(w8.start_logo, StartLogoKind::Win8Perspective);
        assert!(w8.start_button_hot_corner);

        let w81 = project_bar_palette(resolve(Style::Win81Classic, &empty, &empty, true));
        assert_eq!(w81.bar_surface, BarSurfaceKind::Solid);
        assert_eq!(w81.pal.bg, rgb(24, 28, 34));
        assert_eq!(w81.pal.text, rgb(255, 255, 255));
        assert_eq!(w81.start_logo, StartLogoKind::Win8Perspective);
        assert!(!w81.start_button_hot_corner);
    }
}

