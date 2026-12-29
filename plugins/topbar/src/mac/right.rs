//! topbar: the right group of the macOS dock and of its top bar: tray, language, status, bell and clock.

use super::*;

/// Paints the group where `l` puts it, its hover washes `air` px from the bar's edges. Inside a text frame.
pub(crate) unsafe fn right_group(dc: HDC, cr: RECT, l: &Layout, fonts: [HFONT; 4], air: i32) {
    let _r = liquid::Span::new("    right");
    let [f_txt, f_small, f_glyph, _] = fonts;
    let h = cr.bottom;
    let (hot, ink, mark, mid) = (HOT.get(), pal().text, icon_ink(), h / 2);
    let lit = |k: i32, on: bool| hv(k, on) * 0.1 + press_t(k) * 0.07;
    // the right group: the same pieces as the other styles, soft washes for hover
    let (top, bot) = (air, h - air);
    let cell = |x: i32, w: i32| RECT { left: x, top, right: x + w, bottom: bot };
    let has_chevron = tray::chevron_shown();
    if has_chevron {
        let open_tf = IsWindowVisible(TRAYFLY.get()) != 0;
        wash(dc, cell(l.apps.0, sc(24)), lit(TAPP, hot == TAPP || open_tf), sc(8));
        let turn = ease(hv(TF_KEY, open_tf));
        let cc = cell(l.apps.0, sc(24));
        chevron(dc, (cc.left + cc.right) / 2, mid, icon_sc(5), 180.0 + 180.0 * turn, mix(mark, pal().accent, turn));
    }
    let bar = bar_idx();
    TAPPS.with_borrow(|t| {
        for (k, &ix) in bar.iter().enumerate() {
            let (i, ti) = (k + 1, &t[ix]);
            let x = l.apps.0 + tray::tray_slot(k, has_chevron) as i32 * sc(24);
            wash(dc, cell(x, sc(24)), lit(TAPP + i as i32, hot == TAPP + i as i32), sc(8));
            if !ti.icon.is_null() {
                let size = sc(tray::tray_px());
                let (dx, dy) = (x + (sc(24) - size) / 2, mid - size / 2);
                if !draw_tray_icon(dc, ti.icon, dx as f32, dy as f32, size as f32) {
                    DrawIconEx(dc, dx, dy, ti.icon, size, size, 0, null_mut(), DI_NORMAL);
                }
                tray_attention(dc, ix, dx, dy, size);
            }
        }
    });
    SelectObject(dc, f_txt);
    draw_widgets(dc, l, top, bot, bar_alpha());
    paint_power(dc, l, hot, f_glyph, |s, len| RECT { left: s, top, right: s + len, bottom: bot });
    let tb = RECT { left: l.sys.0, top, right: l.sys.1, bottom: bot };
    let (st, vink) = status();
    wash(dc, cell(tb.left, st.lang), lit(LANG, hot == LANG), sc(8));
    let grp = RECT { left: tb.left + st.pill, top, right: tb.right, bottom: bot };
    let has_grp = net_slot() > 0 || vol_slot() > 0 || BAT.get().0 >= 0 || st.dev_n > 0;
    let tg = hv(SYS_GRP, matches!(hot, WIFI_I | VOL_I | BAT_I | DEV_I) || fly::is_open(fly::Kind::Quick) || fly::is_open(fly::Kind::Mixer));
    if has_grp { wash(dc, grp, tg * 0.1 + press_t(WIFI_I).max(press_t(VOL_I)).max(press_t(BAT_I)).max(press_t(DEV_I)) * 0.07, sc(8)); }
    SelectObject(dc, f_small);
    if st.lang > 0 { paint_language(dc, cell(tb.left, st.lang), if menubar::part() == menubar::Part::Group { ink } else { mix(ink, pal().dim, 0.3) }); }
    if net_slot() > 0 { net_icon(dc, tb.left + st.wifi.0, mid, st.wifi.1, f_glyph); }
    SelectObject(dc, f_glyph);
    if vol_slot() > 0 && !crate::status::themes::speaker(dc, tb.left + st.vol + vink[1]/2, mid, st.wifi.1, mark) {
        let (vol, muted) = VOL.get();
        let vg = if muted || vol == 0 { "\u{E74F}" } else if vol < 34 { "\u{E993}" } else if vol < 67 { "\u{E994}" } else { "\u{E995}" };
        SetTextColor(dc, if muted { BAD } else { mark });
        let vw = wide(vg);
        windows_sys::Win32::Graphics::Gdi::TextOutW(dc, tb.left + st.vol - vink[0], mid - vink[3] / 2 - vink[2], vw.as_ptr(), vw.len() as i32 - 1);
    }
    let (pct, ac) = BAT.get();
    if pct >= 0 {
        // the battery: a rounded outline, the charge as a fill, the percentage beside it
        let x = tb.left + st.bat.0;
        let (bw, bh) = (st.bat.1, st.bat.2);
        let by = mid - bh / 2;
        if !crate::status::themes::battery(dc, x + bw/2, mid, bw, battery_color(pct, ac, SAVER.load(Relaxed), mark)) {
            let g = canvas(dc);
            if !g.is_null() {
                let mut pen: *mut GpPen = null_mut();
                GdipCreatePen1(argb(mark, 0.55), sc(1) as f32, UnitPixel, &mut pen);
                let o = round_path(x as f32 + 0.5, by as f32 + 0.5, bw as f32 - 1.0, bh as f32 - 1.0, sc(3) as f32);
                windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, o);
                GdipDeletePen(pen);
                GdipDeletePath(o);
                let col = battery_color(pct, ac, SAVER.load(Relaxed), mark);
                let fw = ((bw - sc(4)) as f32 * pct as f32 / 100.0).max(sc(2) as f32);
                let f = round_path(x as f32 + sc(2) as f32, by as f32 + sc(2) as f32, fw, (bh - sc(4)) as f32, sc(1) as f32 + 0.5);
                let mut br: *mut GpSolidFill = null_mut();
                GdipCreateSolidFill(argb(col, 1.0), &mut br);
                GdipFillPath(g, br as *mut GpBrush, f);
                GdipDeletePath(f);
                let nub = round_path((x + bw) as f32 + sc(1) as f32 * 0.5, (by + bh / 2) as f32 - sc(2) as f32, sc(2) as f32, sc(4) as f32, sc(1) as f32);
                windows_sys::Win32::Graphics::GdiPlus::GdipSetSolidFillColor(br, argb(mark, 0.55));
                GdipFillPath(g, br as *mut GpBrush, nub);
                GdipDeletePath(nub);
                GdipDeleteBrush(br as *mut GpBrush);
                GdipDeleteGraphics(g);
            }
        }
        if st.pct >= 0 {
            SelectObject(dc, f_small);
            text(dc, &format!("{pct}%"), RECT { left: tb.left + st.pct, top, right: tb.right + sc(40), bottom: bot }, ink, DT_LEFT | DT_NOCLIP);
        }
    }
    if st.dev_n > 0 {
        let devs = crate::devbat::list();
        for (slot, d) in st.devs[..st.dev_n].iter().zip(&devs) {
            SelectObject(dc, f_glyph);
            text(dc, d.glyph, RECT { left: tb.left + slot.glyph, top, right: tb.left + slot.glyph + slot.glyph_w, bottom: bot }, mark, DT_CENTER);
            SelectObject(dc, f_small);
            text(dc, &format!("{}%", d.pct), RECT { left: tb.left + slot.pct, top, right: tb.right + sc(40), bottom: bot }, if d.pct <= 15 { BAD } else { ink }, DT_LEFT | DT_NOCLIP);
        }
    }
    // the bell: lit in the accent with their number when notifications wait
    let bw = bell_w();
    if bw > 0 {
        let bl = bell_layout();
        let b = cell(bell_x(l), bw);
        let count = NOTES.get();
        wash(dc, b, lit(BELL, hot == BELL || fly::notes_open()), sc(8));
        SelectObject(dc, f_glyph);
        let gl = RECT { right: b.left + bl.glyph_w, ..b };
        text(dc, if quiet::on() { "\u{E7ED}" } else { "\u{EA8F}" }, gl, if count > 0 || menubar::part() == menubar::Part::Group { mark } else { mix(mark, pal().dim, 0.5) }, DT_CENTER);
        if count > 0 {
            // the number in a small accent capsule scaled with the dock's side fonts
            let [bx, pw, ph] = bl.badge;
            let px = b.left + bx;
            fill_round(dc, px as f32, mid as f32 - ph as f32 / 2.0, pw as f32, ph as f32, ph as f32 / 2.0, pal().accent, 1.0);
            SelectObject(dc, f_small);
            text(dc, &badge_label(count), RECT { left: px, top: b.top, right: px + pw, bottom: b.bottom }, rgb(255, 255, 255), DT_CENTER);
        }
    }
    // the clock: the time and the date on one line
    if opt(Opt::NoClock) != 0 || second::hides().clock {
        return;
    }
    let cb = cell(l.clock.0, l.clock.1 - l.clock.0);
    wash(dc, cb, lit(CLOCK, hot == CLOCK || fly::is_open(fly::Kind::Cal) && !fly::month_only() && !fly::notes_open()), sc(8));
    SelectObject(dc, f_txt);
    text(dc, &clock_line(), cb, ink, DT_CENTER);
}
