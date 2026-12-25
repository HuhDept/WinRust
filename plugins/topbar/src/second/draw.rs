//! Secondary bar painting.

use super::*;
use super::HOT;
use super::layout::*;

pub(super) unsafe fn paint(hwnd: HWND) {
    if super::dock_mode() {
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
    let alpha = bar_alpha();
    let per_pixel = alpha < 255;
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
    let [f_txt, f_small, _, f_bold] = bar_fonts();
    let of = SelectObject(dc, f_txt);
    let p = pal();
    let vertical = super::vertical();
    let bar_side = super::side();
    if crate::win7() && !vertical {
        crate::paint::aero_layer(dc, cr); // the same aero pane as the main bar's, hairline included
    } else {
        fill(dc, cr, p.bg, 0);
        if vertical {
            let x = if bar_side == i18n::style::Side::Left { cr.right - 1 } else { 0 };
            fill(dc, RECT { left: x, top: 0, right: x + 1, bottom: cr.bottom }, p.line, 0);
        } else {
            let y = if bar_side == i18n::style::Side::Top { cr.bottom - 1 } else { 0 };
            fill(dc, RECT { left: 0, top: y, right: cr.right, bottom: y + 1 }, p.line, 0);
        }
    }
    let bg = if per_pixel { background(bits, cr.right, cr.bottom) } else { Vec::new() };

    let (lo, hi) = if vertical { (sc(6), cr.right - sc(6)) } else { (bar_btn_inset(), cr.bottom - bar_btn_inset()) };
    let mid = (lo + hi) / 2;
    let hot = if HOT.get().0 == hwnd { HOT.get().1 } else { NONE };
    let fg = GetForegroundWindow();
    let list = shown(hwnd);
    let (side, kept) = right(hwnd);
    let slots = slots(bar_len(cr), &list, side.width());
    let rad = bar_btn_rad();
    BTNS.with_borrow(|btns| {
        for (slot, &i) in list.iter().enumerate() {
            let Some(b) = btns.get(i) else { continue };
            let (pos, len) = slots[slot];
            let r = if vertical {
                RECT { left: lo, top: pos, right: hi, bottom: pos + len }
            } else {
                RECT { left: pos, top: lo, right: pos + len, bottom: hi }
            };
            let away = crate::opt(crate::Opt::OwnMonitor) != 0 && b.mon == 0;
            let labeled = !vertical && (crate::uncombine() || crate::win7()) && i > 0 && !away && !b.wins.is_empty() && len > sc(60);
            let act = !away && b.wins.contains(&fg);
            let att = !act && flash_phase() && flashing_in(&b.wins);
            if att {
                fill(dc, r, mix(pal().bg, pal().accent, 0.4), rad);
            } else if act {
                fill(dc, r, mix(pal().active, pal().accent, 0.12), rad);
            } else if hot == i as i32 {
                fill(dc, r, pal().hover, rad);
            } else if labeled {
                fill(dc, r, mix(pal().bg, pal().text, 0.05), rad);
            }
            if i == 0 {
                crate::paint::start_logo(dc, r, 0.0, 0.0);
                continue;
            }
            let ic = match b.pin {
                Some(p) => PINS.with_borrow(|pins| pins.get(p).map_or(null_mut(), |p| p.icon)),
                None => b.icon,
            };
            let ic = if ic.is_null() { b.wins.first().map_or(ic, |&w| icon_of(w)) } else { ic };
            let ic = crisp_icon(b, ic);
            if labeled {
                let isz = icon_px().min(labeled_icon_cap()).min((hi - lo - sc(8)).max(sc(12)));
                let (pl, gl) = bar_label_pad();
                let ix = pos + pl;
                task_icon(dc, ic, ix, mid - isz / 2 - sc(1), isz, att, &b.wins);
                let min = b.wins.iter().all(|&w| IsIconic(w) != 0);
                let tc = if act || att { pal().text } else if min { mix(pal().dim, pal().text, 0.3) } else { mix(pal().text, pal().dim, 0.15) };
                text(dc, &b.title, RECT { left: ix + isz + gl, top: lo, right: pos + len - pl, bottom: hi - sc(2) }, tc, DT_LEFT);
                let pw = if act { sc(24) } else { sc(8) };
                let col = if act || att { pal().accent } else if min { mix(pal().dim, pal().bg, 0.45) } else { pal().dim };
                app_mark(dc, RECT { left: pos + (len - pw) / 2, top: hi - bar_mark_gap(), right: pos + (len + pw) / 2, bottom: hi - sc(1) }, len, &b.wins, col, act || att, false);
            } else {
                let isz = bar_compact_icon().min(len - sc(6));
                let isz = if vertical { isz.min(hi - lo - sc(6)) } else { isz };
                if vertical {
                    task_icon(dc, ic, mid - isz / 2, pos + (len - isz) / 2, isz, att, &b.wins);
                } else {
                    task_icon(dc, ic, pos + (len - isz) / 2, mid - isz / 2 - sc(2), isz, att, &b.wins);
                }
                if !away && !b.wins.is_empty() {
                    if vertical {
                        let ph = if act { sc(18) } else { sc(6) };
                        let x = if bar_side == i18n::style::Side::Left { sc(1) } else { cr.right - sc(4) };
                        let col = if act || att { pal().accent } else { pal().dim };
                        app_mark(dc, RECT { left: x, top: pos + (len - ph) / 2, right: x + sc(3), bottom: pos + (len + ph) / 2 }, len, &b.wins, col, act || att, true);
                    } else {
                        let pw = if act { sc(18) } else { sc(6) };
                        let col = if act || att { pal().accent } else { pal().dim };
                        app_mark(dc, RECT { left: pos + (len - pw) / 2, top: hi - bar_mark_gap(), right: pos + (len + pw) / 2, bottom: hi - sc(1) }, len, &b.wins, col, act || att, false);
                    }
                }
            }
        }
    });

    let cell = |k: usize| {
        let start = side.tray_x(bar_len(cr), k);
        if vertical {
            RECT { left: lo, top: start, right: hi, bottom: start + side.cell }
        } else {
            RECT { left: start, top: lo, right: start + side.cell, bottom: hi }
        }
    };
    if side.tray {
        if hot == CHEV {
            fill(dc, cell(0), tray::hover::color(), sc(8));
        }
        let c0 = cell(0);
        if vertical {
            crate::status::chevron(dc, (c0.left + c0.right) / 2, (c0.top + c0.bottom) / 2, icon_sc(5), if bar_side == i18n::style::Side::Left { 90.0 } else { 270.0 }, pal().dim);
        } else {
            text(dc, if bar_side == i18n::style::Side::Top { "⌄" } else { "⌃" }, c0, pal().dim, DT_CENTER);
        }
        let size = sc(crate::tray::tray_px());
        TAPPS.with_borrow(|t| {
            for (k, &i) in kept.iter().enumerate() {
                let Some(app) = t.get(i) else { continue };
                if hot == TAPP + k as i32 {
                    fill(dc, cell(k + 1), tray::hover::color(), sc(8));
                }
                let bounds = tray_icon_bounds(cr, &side, k, size, vertical);
                icon_contrast::draw(dc, bounds.left, bounds.top, app.icon, size);
                tray_attention(dc, i, bounds.left, bounds.top, size);
            }
        });
    }

    if side.clock {
        let cb = if vertical {
            RECT { left: lo, top: cr.bottom - side.clock_w, right: hi, bottom: cr.bottom - sc(6) }
        } else {
            RECT { left: cr.right - side.clock_w, top: lo, right: cr.right - sc(6), bottom: hi }
        };
        if hot == CLOCK {
            fill(dc, cb, tray::hover::color(), sc(8));
        }
        let (tm, dt) = clock_texts();
        let clock_mid = (cb.top + cb.bottom) / 2;
        SelectObject(dc, f_bold);
        text(dc, &tm, RECT { bottom: if dt.is_empty() { cb.bottom } else { clock_mid + sc(1) }, ..cb }, pal().text, DT_CENTER);
        SelectObject(dc, f_small);
        text(dc, &dt, RECT { top: clock_mid - sc(1), ..cb }, mix(pal().dim, pal().text, 0.35), DT_CENTER);
    }

    present(hwnd, wdc, dc, bits, &bg, cr, alpha, per_pixel, crate::dim::amount(hwnd));
    SelectObject(dc, of);
    EndPaint(hwnd, &ps);
}
