//! The `wintools` tile customize pill and 8-app sub-selection overlay panel.
use super::*;
use winrust_common::wintools::WtTool;

pub(crate) const ID_WT_TOOL: usize = 200; // + 0..8: individual app checkbox in the wintools panel
pub(crate) const ID_WT_TOGGLE_ALL: usize = 210; // "Select all" / "Clear all" in the wintools panel
pub(crate) const ID_WT_PILL: usize = 211; // clickable "Choose apps / N of 8" pill on the wintools tile

pub(crate) fn wt_panel_boxes(w: f32) -> (Box4, Box4, Box4) {
    panel_boxes(w, 376.0)
}

pub(crate) fn wt_tool_box(w: f32, index: usize) -> Box4 {
    let (d, _, _) = wt_panel_boxes(w);
    let col = (index / 4) as f32;
    let row = (index % 4) as f32;
    let gap_x = 12.0;
    let gap_y = 8.0;
    let cell_w = (d[2] - d[0] - 48.0 - gap_x) / 2.0;
    let cell_h = 48.0;
    let x = d[0] + 24.0 + col * (cell_w + gap_x);
    let y = d[1] + 82.0 + row * (cell_h + gap_y);
    [x, y, x + cell_w, y + cell_h]
}

pub(crate) fn wt_toggle_all_box(w: f32) -> Box4 {
    let (d, _, closeb) = wt_panel_boxes(w);
    [d[0] + 24.0, closeb[1], d[0] + 24.0 + 170.0, closeb[3]]
}

/// Compact customize pill on the `wintools` desktop tile (only visible on page 0 outside update mode).
pub(crate) fn wt_pill_box() -> Box4 {
    let b = part_box("wintools");
    [b[0] + 10.0, b[3] - 43.0, b[2] - 10.0, b[3] - 23.0]
}

/// Whether the settings panel of plugin `i` has a second switch.
pub(crate) fn two_switches(i: usize) -> bool {
    match PLUGINS[i].name {
        "rust-search" => true,
        "topbar" => feeds_policy_supported(),
        _ => false,
    }
}

pub(crate) fn settings_panel_rect(w: f32, i: usize) -> Box4 {
    if PLUGINS[i].name == "wintools" {
        wt_panel_boxes(w).0
    } else if PLUGINS[i].name == RUST_EXPLORER {
        rx_panel_boxes(w).0
    } else {
        settings_boxes_for(w, two_switches(i)).0
    }
}

pub(crate) unsafe fn close_settings_if_outside(hwnd: HWND, lp: isize) {
    let Some(i) = SETTINGS.get() else { return };
    let (x, y) = ((lp & 0xFFFF) as i16 as f32, ((lp >> 16) & 0xFFFF) as i16 as f32);
    let mut rc: RECT = zeroed();
    let s = scale();
    GetClientRect(hwnd, &mut rc);
    let b = settings_panel_rect(rc.right as f32 / s, i);
    if x < b[0] * s || x > b[2] * s || y < b[1] * s || y > b[3] * s {
        SETTINGS.set(None);
        HOVER.set(None);
        InvalidateRect(hwnd, null(), 0);
    }
}

pub(crate) fn hit_settings_panel(w: f32, i: usize, inside: impl Fn(Box4) -> bool) -> Option<usize> {
    if PLUGINS[i].name == "wintools" {
        return hit_wt_panel(w, inside);
    }
    if PLUGINS[i].name == RUST_EXPLORER {
        return hit_rx_panel(w, inside);
    }
    let two_rows = two_switches(i);
    let (_, _, closeb) = settings_boxes_for(w, two_rows);
    if inside(switch_box_row(w, two_rows, 0)) {
        Some(ID_SWITCH)
    } else if two_rows && inside(switch_box_row(w, true, 1)) {
        Some(ID_SWITCH2)
    } else if inside(closeb) {
        Some(ID_CANCEL)
    } else {
        None
    }
}

pub(crate) unsafe fn click_settings_panel(hwnd: HWND, i: usize, id: usize) {
    if PLUGINS[i].name == "wintools" {
        if click_wt_panel(id) {
            MSG.lock().unwrap().0.clear();
        }
    } else if id == ID_SWITCH && PLUGINS[i].name == RUST_EXPLORER {
        switch_skip_explorer(hwnd);
    } else if id == ID_SWITCH && PLUGINS[i].name == "rust-search" {
        switch_windows_search(hwnd);
    } else if id == ID_SWITCH {
        if let Err(e) = set_od_hidden(!od_hidden()) {
            *MSG.lock().unwrap() = (trf!("installer.error_7", e = e), false);
        }
    } else if id == ID_SWITCH2 && PLUGINS[i].name == "rust-search" {
        if !BUSY.load(Relaxed) {
            if let Err(e) = set_pause_on_battery(!pause_on_battery()) {
                *MSG.lock().unwrap() = (trf!("installer.error_7", e = e), false);
            }
        }
    } else if id == ID_SWITCH2 && PLUGINS[i].name == "topbar" {
        if let Err(e) = set_feeds_hidden(!feeds_hidden()) {
            *MSG.lock().unwrap() = (trf!("installer.error_7", e = e), false);
        }
    } else if id == ID_CANCEL {
        SETTINGS.set(None);
    }
    HOVER.set(None);
    InvalidateRect(hwnd, null(), 0);
}

pub(crate) fn hit_wt_panel(w: f32, inside: impl Fn(Box4) -> bool) -> Option<usize> {
    let (_, _, closeb) = wt_panel_boxes(w);
    if inside(closeb) {
        return Some(ID_CANCEL);
    }
    if inside(wt_toggle_all_box(w)) {
        return Some(ID_WT_TOGGLE_ALL);
    }
    for idx in 0..WtTool::ALL.len() {
        if inside(wt_tool_box(w, idx)) {
            return Some(ID_WT_TOOL + idx);
        }
    }
    None
}

pub(crate) fn click_wt_panel(id: usize) -> bool {
    if (ID_WT_TOOL..ID_WT_TOOL + WtTool::ALL.len()).contains(&id) {
        let tool = WtTool::ALL[id - ID_WT_TOOL];
        wt_toggle_tool(tool);
        return true;
    }
    if id == ID_WT_TOGGLE_ALL {
        wt_toggle_all();
        return true;
    }
    if id == ID_CANCEL {
        SETTINGS.set(None);
        return true;
    }
    false
}

/// Subtitle shown when hovering the `wintools` tile with a custom subset picked.
pub(crate) fn wt_hover_desc(default_desc: &str) -> String {
    let sel = wt_selected();
    if sel.is_empty() || sel.is_all() {
        return default_desc.to_string();
    }
    let list = sel.tools().into_iter().map(WtTool::label).collect::<Vec<_>>().join(", ");
    let n = sel.count();
    trf!("installer.selected_of_8_click_the_pill_or_gear_on", list = list, n = n)
}

pub(crate) unsafe fn paint_wt_pill(ui: &Ui, on: bool, hot: bool) {
    let b = wt_pill_box();
    let sel = wt_selected();
    let count = sel.count();
    let label = if count == 0 {
        tr!("installer.choose_apps").to_string()
    } else if count == WtTool::ALL.len() {
        tr!("installer.all_8_apps").to_string()
    } else {
        trf!("installer.of_8_apps", count = count)
    };
    let (fill, line, fg) = match (on, hot) {
        (true, true) => (rgb(66, 74, 82), ACCENT, ON_ACCENT),
        (true, false) => (rgb(44, 49, 54), rgb(76, 84, 92), SOFT),
        (false, true) => (rgb(206, 214, 222), ACCENT, INK),
        (false, false) => (rgb(218, 223, 228), rgb(186, 193, 200), INK),
    };
    ui.round(b, 4.0, fill, line);
    ui.text(&label, [b[0] + 6.0, b[1], b[2] - 6.0, b[3]], 10.5, 600, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

pub(crate) unsafe fn paint_wt_panel(ui: &Ui, w: f32, i: usize, hover: Option<usize>) {
    let hot = |id: usize| hover == Some(id);
    let sel = wt_selected();
    let count = sel.count();
    let (d, _, closeb) = wt_panel_boxes(w);
    ui.round(d, 4.0, PANEL, BORDER);
    ui.shape([d[0], d[1], d[2], d[1] + 3.0], 0.0, argb(ACCENT, 255));
    ui.text(PLUGINS[i].title.get(), [d[0] + 24.0, d[1] + 20.0, d[2] - 24.0, d[1] + 48.0], 16.0, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    let sub = trf!("installer.selected_of_8_unchecked_apps_are_skipped", count = count);
    ui.text(&sub, [d[0] + 24.0, d[1] + 50.0, d[2] - 24.0, d[1] + 72.0], 12.0, 400, DIM, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

    let start_only = tr!("installer.start_menu_shortcut_only");

    for (idx, tool) in WtTool::ALL.into_iter().enumerate() {
        let cell = wt_tool_box(w, idx);
        let checked = sel.has(tool);
        let is_hot = hot(ID_WT_TOOL + idx);
        let fill = if is_hot { rgb(62, 62, 66) } else { rgb(52, 52, 54) };
        let line = if checked { lerp(ACCENT, fill, 0.45) } else if is_hot { rgb(96, 96, 102) } else { rgb(66, 66, 70) };
        ui.round(cell, 4.0, fill, line);

        let cy = (cell[1] + cell[3]) / 2.0;
        let cb = [cell[0] + 14.0, cy - 9.0, cell[0] + 32.0, cy + 9.0];
        if checked {
            ui.round(cb, 3.0, ACCENT, ACCENT);
            ui.text_in("\u{E73E}", cb, 11.0, 600, ON_ACCENT, DT_CENTER | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face());
        } else {
            ui.round(cb, 3.0, rgb(34, 34, 36), rgb(108, 108, 114));
        }

        let tx = cell[0] + 44.0;
        ui.text(tool.label(), [tx, cell[1] + 6.0, cell[2] - 12.0, cell[1] + 26.0], 13.0, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        let hint = tool.replaces_hint().unwrap_or(start_only);
        ui.text(hint, [tx, cell[1] + 26.0, cell[2] - 12.0, cell[3] - 5.0], 11.0, 400, DIM, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }

    let toggle_label = if sel.is_all() {
        tr!("installer.clear_all")
    } else {
        tr!("installer.select_all")
    };
    button(ui, wt_toggle_all_box(w), toggle_label, 1, hot(ID_WT_TOGGLE_ALL));
    button(ui, closeb, tr!("installer.done_3"), 0, hot(ID_CANCEL));
}
