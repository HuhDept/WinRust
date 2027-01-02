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
    if lw > 0 {
        SelectObject(dc, f_bold);
        paint_language(dc, cell(tb.left, lw), pal().text);
    }
    let themed = opt(Opt::SystemIcons) != 0;
    let icon_side = glyph_px_for_dpi(display_scale(), g.icon);
    let hover_pill = |id: i32, active: bool, r: RECT| {
        let (t, p) = (hv(id, active), press_t(id));
        if t > 0.01 || p > 0.0 {
            fill(dc, r, mix(mix(pal().bg, tray::hover::color(), t), pal().accent, 0.5 * p), sc(8));
        }
    };
    let mut x = tb.left + lw;
    if nw > 0 {
        hover_pill(WIFI_I, hot == WIFI_I || fly::open_kind() == Some(fly::Kind::Wifi), cell(x, nw));
        if !(themed && crate::status::themes::network(dc, x + nw / 2, mid, icon_side, pal().text)) {
            let (ng, nc) = net_glyph(net());
            ink_glyph(dc, ng, cell(x, nw), nc.unwrap_or(pal().text));
        }
        x += nw;
    }
    if vw > 0 {
        hover_pill(VOL_I, hot == VOL_I || matches!(fly::open_kind(), Some(fly::Kind::Volume | fly::Kind::Mixer)), cell(x, vw));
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
        hover_pill(BAT_I, hot == BAT_I || fly::open_kind() == Some(fly::Kind::Quick), cell(x, sc(g.bat)));
        let col = battery_color(pct, ac, SAVER.load(Relaxed), pal().text);
        if !crate::status::themes::battery(dc, x + slot_px / 2, mid, icon_side, col) {
            ink_glyph(dc, bat_glyph(pct, ac), cell(x, slot_px), col);
        }
        if opt(Opt::NoBatteryPct) == 0 {
            SelectObject(dc, f_txt);
            ink_text(dc, &format!("{pct}%"), cell(x + slot_px + gap_px, pct_px), pal().text, DT_LEFT);
        }
        x += sc(g.bat);
    }
    for d in devs {
        hover_pill(DEV_I, hot == DEV_I, cell(x, sc(g.dev)));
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

/// Paints the vertical side-bar system status group (language, network, volume, PC battery) on the same grid.
pub(crate) unsafe fn paint_system_v(dc: HDC, sys: (i32, i32), hot: i32, lft: i32, rgt: i32, f_small: HFONT, f_bold: HFONT) {
    let g = metrics();
    let cx = (lft + rgt) / 2;
    let cell = |y: i32, len: i32| RECT { left: lft, top: y, right: rgt, bottom: y + len };
    let lw = sc(lang_slot());
    if lw > 0 {
        glow(dc, LANG, hot == LANG, cell(sys.0, lw), pal().bg, pal().hover, sc(8));
    }
    let (pct, ac) = BAT.get();
    let (nw, vw) = (sc(net_slot()), sc(vol_slot()));
    if lw > 0 {
        SelectObject(dc, f_bold);
        paint_language(dc, cell(sys.0, lw), pal().text);
    }
    let themed = opt(Opt::SystemIcons) != 0;
    let icon_side = glyph_px_for_dpi(display_scale(), g.icon);
    let hover_pill = |id: i32, active: bool, r: RECT| {
        let (t, p) = (hv(id, active), press_t(id));
        if t > 0.01 || p > 0.0 {
            fill(dc, r, mix(mix(pal().bg, tray::hover::color(), t), pal().accent, 0.5 * p), sc(8));
        }
    };
    let mut y = sys.0 + lw;
    if nw > 0 {
        hover_pill(WIFI_I, hot == WIFI_I || fly::open_kind() == Some(fly::Kind::Wifi), cell(y, nw));
        if !(themed && crate::status::themes::network(dc, cx, y + nw / 2, icon_side, pal().text)) {
            let (ng, nc) = net_glyph(net());
            ink_glyph(dc, ng, cell(y, nw), nc.unwrap_or(pal().text));
        }
        y += nw;
    }
    if vw > 0 {
        hover_pill(VOL_I, hot == VOL_I || matches!(fly::open_kind(), Some(fly::Kind::Volume | fly::Kind::Mixer)), cell(y, vw));
        if !(themed && crate::status::themes::speaker(dc, cx, y + vw / 2, icon_side, pal().text)) {
            let (vol, muted) = VOL.get();
            ink_glyph(dc, vol_glyph(vol, muted), cell(y, vw), if muted { BAD } else { pal().text });
        }
        y += vw;
    }
    if pct >= 0 {
        let slot_px = sc(g.slot);
        hover_pill(BAT_I, hot == BAT_I || fly::open_kind() == Some(fly::Kind::Quick), cell(y, slot_px + if opt(Opt::NoBatteryPct) == 0 { sc(VERT_BAT_PCT_H) } else { 0 }));
        let col = battery_color(pct, ac, SAVER.load(Relaxed), pal().text);
        if !crate::status::themes::battery(dc, cx, y + slot_px / 2, icon_side, col) {
            ink_glyph(dc, bat_glyph(pct, ac), cell(y, slot_px), col);
        }
        if opt(Opt::NoBatteryPct) == 0 {
            SelectObject(dc, f_small);
            ink_text(dc, &format!("{pct}%"), cell(y + slot_px, sc(VERT_BAT_PCT_H)), pal().text, DT_CENTER);
        }
    }
}
