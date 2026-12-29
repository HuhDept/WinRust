//! Top bar (quick presets + Desktop/List view switcher) and the Desktop `?` details popover.
use super::*;

pub(crate) fn risk_stripe(risk: Risk) -> Option<u32> {
    match risk {
        Risk::App => None,
        Risk::Replace => Some(AMBER_RISK),
        Risk::Permanent => Some(RUST_PERM),
    }
}

pub(crate) fn hit_topbar(s: &State, inside: impl Fn(Box4) -> bool) -> Option<usize> {
    if s.page != 0 {
        return None;
    }
    if inside(view_btn_box(ViewMode::Desktop)) {
        return Some(ID_VIEW_DESK);
    }
    if inside(view_btn_box(ViewMode::List)) {
        return Some(ID_VIEW_LIST);
    }
    if !s.upd {
        for idx in 0..Preset::ALL.len() {
            if inside(preset_box(idx)) {
                return Some(ID_PRESET + idx);
            }
        }
    }
    None
}

pub(crate) unsafe fn paint_topbar(ui: &Ui, s: &State, hover: Option<usize>) {
    let hot = |id: usize| hover == Some(id);
    let icons = winrust_common::style::icon_face();
    ui.shape([0.0, 0.0, WIN_W, TOP_H], 0.0, argb(HEAD, 255));
    ui.shape([0.0, TOP_H - 1.0, WIN_W, TOP_H], 0.0, argb(rgb(30, 50, 72), 255));

    if s.page == 0 && !s.upd {
        let active = current_preset();
        for (idx, preset) in Preset::ALL.into_iter().enumerate() {
            let b = preset_box(idx);
            let is_on = active == Some(preset);
            let is_hot = hot(ID_PRESET + idx);
            let (fill, line, fg) = if is_on {
                let accent = if preset == Preset::Ltsc { AMBER_RISK } else { ACCENT };
                (lerp(HEAD, accent, 0.28), accent, ON_ACCENT)
            } else if is_hot {
                (rgb(28, 46, 66), rgb(92, 114, 138), TEXT)
            } else {
                (rgb(20, 36, 54), rgb(48, 68, 90), SOFT)
            };
            ui.round(b, 5.0, fill, line);
            ui.text(preset_label(preset), [b[0] + 6.0, b[1], b[2] - 6.0, b[3]], 11.5, if is_on { 600 } else { 500 }, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }

    if s.page == 0 {
        let seg = view_seg_box();
        ui.round(seg, 6.0, rgb(18, 32, 48), rgb(50, 70, 92));
        let cur = VIEW_MODE.get();
        for (mode, id, glyph) in [(ViewMode::Desktop, ID_VIEW_DESK, "\u{E7F4}"), (ViewMode::List, ID_VIEW_LIST, "\u{E8FD}")] {
            let b = view_btn_box(mode);
            let is_on = cur == mode;
            let is_hot = hot(id);
            if is_on {
                ui.round(b, 4.0, ACCENT, ACCENT);
            } else if is_hot {
                ui.round(b, 4.0, rgb(32, 50, 70), rgb(32, 50, 70));
            }
            let fg = if is_on { ON_ACCENT } else if is_hot { TEXT } else { SOFT };
            ui.text_in(glyph, [b[0] + 8.0, b[1], b[0] + 24.0, b[3]], 11.5, 400, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
            ui.text(view_label(mode), [b[0] + 25.0, b[1], b[2] - 6.0, b[3]], 11.5, if is_on { 600 } else { 500 }, fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }
}

pub(crate) fn popover_box(i: usize) -> Box4 {
    let anchor = desk::help_box(PLUGINS[i].name);
    popover_rect(anchor, 324.0, 206.0, [0.0, TOP_H, DESK_W, DESK_H])
}

pub(crate) fn popover_close_box(p: Box4) -> Box4 {
    [p[2] - 78.0, p[3] - 32.0, p[2] - 12.0, p[3] - 10.0]
}

pub(crate) fn popover_settings_box(p: Box4) -> Box4 {
    [p[0] + 14.0, p[3] - 32.0, p[0] + 148.0, p[3] - 10.0]
}

pub(crate) fn hit_popover(i: usize, inside: impl Fn(Box4) -> bool) -> Option<usize> {
    let p = popover_box(i);
    if !inside(p) {
        return None;
    }
    if inside(popover_close_box(p)) {
        return Some(ID_POP_CLOSE);
    }
    if PLUGINS[i].settings && PAGE.get() == 0 && !UPD_ONLY.get() && inside(popover_settings_box(p)) {
        return Some(ID_POP_SETTINGS);
    }
    Some(ID_POP_BODY) // consume click inside popover without closing it
}

pub(crate) unsafe fn paint_popover(ui: &Ui, i: usize, hover: Option<usize>) {
    let p = popover_box(i);
    let plugin = &PLUGINS[i];
    let risk = risk_of(plugin.name);
    let info = plugin_info(plugin.name, keep_windows_search());
    let (l_what, l_touches, l_undo) = detail_labels();
    let icons = winrust_common::style::icon_face();

    ui.shape([p[0] + 2.0, p[1] + 5.0, p[2] + 2.0, p[3] + 7.0], 8.0, argb(0, 110));
    ui.round(p, 7.0, rgb(26, 31, 39), rgb(70, 82, 98));
    let bar_c = risk_stripe(risk).unwrap_or(ACCENT);
    ui.shape([p[0] + 1.0, p[1] + 1.0, p[2] - 1.0, p[1] + 4.0], 2.0, argb(bar_c, 255));

    let mut tx = p[0] + 14.0;
    if risk == Risk::Permanent {
        ui.text_in("\u{E72E}", [tx, p[1] + 12.0, tx + 16.0, p[1] + 32.0], 12.0, 400, rgb(235, 130, 115), DT_LEFT | DT_VCENTER | DT_SINGLELINE, icons);
        tx += 18.0;
    }
    ui.text(plugin.title.get(), [tx, p[1] + 12.0, p[2] - 14.0, p[1] + 32.0], 13.5, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

    let y1 = p[1] + 38.0;
    let y2 = p[1] + 82.0;
    let y3 = p[1] + 126.0;
    let row = |y: f32, lbl: &str, body: &str| {
        let line = format!("{lbl} {body}");
        ui.text(&line, [p[0] + 14.0, y, p[2] - 14.0, y + 40.0], 11.5, 400, SOFT, DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
    };
    row(y1, l_what, info.what);
    row(y2, l_touches, info.touches);
    row(y3, l_undo, info.undo);

    ui.shape([p[0] + 12.0, p[3] - 38.0, p[2] - 12.0, p[3] - 37.0], 0.0, argb(rgb(54, 64, 78), 255));
    if plugin.settings && PAGE.get() == 0 && !UPD_ONLY.get() {
        let sb = popover_settings_box(p);
        let fg = if hover == Some(ID_POP_SETTINGS) { TEXT } else { LIT };
        ui.text(options_link_label(), sb, 12.0, 600, fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
    }
    let cb = popover_close_box(p);
    let fg = if hover == Some(ID_POP_CLOSE) { TEXT } else { DIM };
    ui.text(close_label(), cb, 12.0, 500, fg, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
}
