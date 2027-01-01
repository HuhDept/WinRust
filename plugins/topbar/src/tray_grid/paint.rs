//! Horizontal and vertical system status group painting on the shared tray grid.

use super::*;

/// Paints the horizontal system status group (language, network, volume, PC battery, connected devices) on one grid.
pub(crate) unsafe fn paint_system_h(dc: HDC, l: &Layout, hot: i32, top: i32, bot: i32, f_txt: HFONT, f_bold: HFONT) {
    let g = metrics();
    let cell = |x: i32, len: i32| RECT { left: x, top, right: x + len, bottom: bot };
    let mid = (top + bot) / 2;
    let tb = RECT { left: l.sys.0, top, right: l.sys.1, bottom: bot };
    let lw = sc(lang_slot());
    if lw > 0 {
        glow(dc, LANG, hot == LANG, cell(tb.left, lw), pal().bg, pal().hover, sc(8));
    }
    let devs = crate::devbat::list();
    let (pct, ac) = BAT.get();
    let (nw, vw) = (sc(net_slot()), sc(vol_slot()));
    let has_grp = nw > 0 || vw > 0 || pct >= 0 || !devs.is_empty();
    let grp = RECT { left: tb.left + lw + if lw > 0 { sc(2) } else { 0 }, top, right: tb.right, bottom: bot };
    let (tg, pg) = (
        hv(SYS_GRP, matches!(hot, WIFI_I | VOL_I | BAT_I | DEV_I) || matches!(fly::open_kind(), Some(fly::Kind::Quick | fly::Kind::Volume | fly::Kind::Mixer | fly::Kind::Wifi))),
        press_t(WIFI_I).max(press_t(VOL_I)).max(press_t(BAT_I)),
    );
    if has_grp && (tg > 0.01 || pg > 0.0) {
        fill(dc, grp, mix(mix(pal().bg, tray::hover::color(), tg), pal().accent, 0.5 * pg), sc(8));
    }
    if lw > 0 {
        SelectObject(dc, f_bold);
        paint_language(dc, cell(tb.left, lw), pal().text);
    }
    let themed = opt(Opt::SystemIcons) != 0;
    let icon_side = glyph_px_for_dpi(display_scale(), g.icon);
    let mut x = tb.left + lw;
    if nw > 0 {
        if !(themed && crate::status::themes::network(dc, x + nw / 2, mid, icon_side, pal().text)) {
            let (ng, nc) = net_glyph(net());
            ink_glyph(dc, ng, cell(x, nw), nc.unwrap_or(pal().text));
        }
        x += nw;
    }
    if vw > 0 {
        if !(themed && crate::status::themes::speaker(dc, x + vw / 2, mid, icon_side, pal().text)) {
            let (vol, muted) = VOL.get();
            ink_glyph(dc, vol_glyph(vol, muted), cell(x, vw), if muted { BAD } else { pal().text });
        }
        x += vw;
    }
    let slot_px = sc(g.slot);
    let gap_px = sc(g.gap);
    let pct_px = sc(g.pct);
    if pct >= 0 {
        let col = battery_color(pct, ac, SAVER.load(Relaxed), pal().text);
        if !(themed && crate::status::themes::battery(dc, x + slot_px / 2, mid, icon_side, col)) {
            ink_glyph(dc, bat_glyph(pct, ac), cell(x, slot_px), col);
        }
        if opt(Opt::NoBatteryPct) == 0 {
            SelectObject(dc, f_txt);
            ink_text(dc, &format!("{pct}%"), cell(x + slot_px + gap_px, pct_px), pal().text, DT_LEFT);
        }
        x += sc(g.bat);
    }
    for d in devs {
        let glyph_w = if d.charging { slot_px - sc(7) } else { slot_px };
        ink_glyph(dc, d.glyph, cell(x, glyph_w), pal().text);
        if d.charging {
            let half = sc(6);
            bolt(dc, RECT { left: x + glyph_w, top: mid - half, right: x + slot_px + gap_px, bottom: mid + half });
        }
        SelectObject(dc, f_txt);
        ink_text(dc, &format!("{}%", d.pct), cell(x + slot_px + gap_px, pct_px), battery_color(d.pct.into(), d.charging, false, pal().text), DT_LEFT);
        x += sc(g.dev);
    }
}

/// Paints the vertical side-bar system status group from a precomputed `VertStatus` geometry.
pub(crate) unsafe fn paint_system_v_at(dc: HDC, st: &VertStatus, hot: i32, fonts: [HFONT; 3]) {
    let [f_txt, f_small, f_bold] = fonts;
    let g = metrics_for(true);
    if let Some(r) = st.lang {
        glow(dc, LANG, hot == LANG, r, pal().bg, pal().hover, sc(8));
    }
    let (tg, pg) = (
        hv(SYS_GRP, matches!(hot, WIFI_I | VOL_I | BAT_I | DEV_I) || matches!(fly::open_kind(), Some(fly::Kind::Quick | fly::Kind::Volume | fly::Kind::Mixer | fly::Kind::Wifi))),
        press_t(WIFI_I).max(press_t(VOL_I)).max(press_t(BAT_I)),
    );
    if let Some(grp) = st.grp && (tg > 0.01 || pg > 0.0) {
        fill(dc, grp, mix(mix(pal().bg, tray::hover::color(), tg), pal().accent, 0.5 * pg), sc(8));
    }
    if let Some(r) = st.lang {
        SelectObject(dc, f_bold);
        paint_language(dc, r, pal().text);
    }
    let themed = opt(Opt::SystemIcons) != 0;
    let icon_side = glyph_px_for_dpi(display_scale(), g.icon);
    let mid_of = |r: RECT| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    if let Some(r) = st.wifi {
        let (cx, cy) = mid_of(r);
        if !(themed && crate::status::themes::network(dc, cx, cy, icon_side, pal().text)) {
            let (ng, nc) = net_glyph(net());
            ink_glyph(dc, ng, r, nc.unwrap_or(pal().text));
        }
    }
    if let Some(r) = st.vol {
        let (cx, cy) = mid_of(r);
        if !(themed && crate::status::themes::speaker(dc, cx, cy, icon_side, pal().text)) {
            let (vol, muted) = VOL.get();
            ink_glyph(dc, vol_glyph(vol, muted), r, if muted { BAD } else { pal().text });
        }
    }
    let (pct, ac) = BAT.get();
    if pct >= 0 && let Some(ic) = st.bat_icon {
        let (cx, cy) = mid_of(ic);
        let col = battery_color(pct, ac, SAVER.load(Relaxed), pal().text);
        if !(themed && crate::status::themes::battery(dc, cx, cy, icon_side, col)) {
            ink_glyph(dc, bat_glyph(pct, ac), ic, col);
        }
        if let Some(pr) = st.bat_pct {
            SelectObject(dc, if st.bat_inline { f_txt } else { f_small });
            ink_text(dc, &format!("{pct}%"), pr, pal().text, if st.bat_inline { DT_LEFT } else { DT_CENTER });
        }
    }
}
