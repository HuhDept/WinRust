//! Where the top strip, list viewport, footer, popups and their buttons are.
use super::*;

pub(crate) const WIN_W: f32 = DESK_W;
pub(crate) const WIN_H: f32 = DESK_H + 70.0;
pub(crate) const PAD: f32 = 20.0;
pub(crate) const UP_T: f32 = DESK_H + 12.0; // the footer's upper line: version, "new version"
pub(crate) const LINK_T: f32 = DESK_H + 36.0; // the lower one: links
pub(crate) const LINK_H: f32 = 22.0;
pub(crate) const BTN_H: f32 = 38.0;
pub(crate) const BTN_Y: f32 = DESK_H + 16.0;
pub(crate) const BTN_W: f32 = 150.0;
pub(crate) const PRIMARY_W: f32 = 200.0; // "Nothing selected" is long in some languages
pub(crate) const LIST_SUMMARY_H: f32 = 32.0;

pub(crate) fn view_seg_box() -> Box4 {
    [WIN_W - PAD - 224.0, 8.0, WIN_W - PAD, TOP_H - 8.0]
}

pub(crate) fn view_btn_box(mode: ViewMode) -> Box4 {
    let seg = view_seg_box();
    let mid = (seg[0] + seg[2]) / 2.0;
    match mode {
        ViewMode::Desktop => [seg[0] + 3.0, seg[1] + 3.0, mid - 1.5, seg[3] - 3.0],
        ViewMode::List => [mid + 1.5, seg[1] + 3.0, seg[2] - 3.0, seg[3] - 3.0],
    }
}

/// Quick preset pills along the left side of the top strip (`idx`: 0 = AppsOnly, 1 = Balanced, 2 = Ltsc).
pub(crate) fn preset_box(idx: usize) -> Box4 {
    let (x, w) = match idx {
        0 => (PAD, 134.0),
        1 => (PAD + 142.0, 136.0),
        _ => (PAD + 286.0, 198.0),
    };
    [x, 9.0, x + w, TOP_H - 9.0]
}

pub(crate) fn list_viewport() -> Box4 {
    [0.0, TOP_H, WIN_W, DESK_H - LIST_SUMMARY_H]
}

pub(crate) fn list_summary_box() -> Box4 {
    [0.0, DESK_H - LIST_SUMMARY_H, WIN_W, DESK_H]
}

pub(crate) fn list_scrollbar_box() -> Box4 {
    let vp = list_viewport();
    [WIN_W - 14.0, vp[1] + 6.0, WIN_W - 4.0, vp[3] - 6.0]
}

pub(crate) fn primary_box() -> Box4 {
    [WIN_W - PAD - PRIMARY_W, BTN_Y, WIN_W - PAD, BTN_Y + BTN_H]
}

pub(crate) fn back_box() -> Box4 {
    let p = primary_box();
    [p[0] - 10.0 - BTN_W, p[1], p[0] - 10.0, p[3]]
}

/// The language drop-down left of the buttons.
pub(crate) fn lang_box() -> Box4 {
    let b = back_box();
    [b[0] - 10.0 - 134.0, BTN_Y + 4.0, b[0] - 10.0, BTN_Y + BTN_H - 4.0]
}

/// "Remove WinRust": plain red text at the bottom left.
pub(crate) fn rollback_box() -> Box4 {
    [PAD, LINK_T, PAD + 180.0, LINK_T + LINK_H]
}

pub(crate) fn shortcuts_box() -> Box4 {
    [PAD + 190.0, LINK_T, PAD + 340.0, LINK_T + LINK_H]
}

/// The only link of its page: "Try for 15 minutes" while nothing is installed, "WinRust Notepad as default…" when done.
pub(crate) fn wide_link_box() -> Box4 {
    [PAD, LINK_T, lang_box()[0] - 10.0, LINK_T + LINK_H]
}

/// "New version v0.6.0" after the version.
pub(crate) fn update_box() -> Box4 {
    [PAD + 130.0, UP_T, lang_box()[0] - 10.0, UP_T + LINK_H]
}

thread_local! { pub(crate) static SHOW_DEFAULT: Cell<Option<bool>> = const { Cell::new(None) }; } // computed once per job

pub(crate) fn show_default_link() -> bool {
    SHOW_DEFAULT.with(|c| {
        c.get().unwrap_or_else(|| {
            let installed = RESULTS.lock().unwrap().iter().any(|(i, install, err)| *install && err.is_none() && PLUGINS[*i].name == "wintools");
            let notepad = wt_installed_selection().has(winrust_common::wintools::WtTool::Notepad);
            let v = installed && notepad && !text_default_is_ours();
            c.set(Some(v));
            v
        })
    })
}

pub(crate) fn text_default_is_ours() -> bool {
    let base = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.txt";
    let choice = reg_str(&format!(r"{base}\UserChoiceLatest\ProgId"), "ProgId").or_else(|| reg_str(&format!(r"{base}\UserChoice"), "ProgId"));
    choice.is_some_and(|p| p.eq_ignore_ascii_case("WinRustText"))
}

/// On/off switch inside the settings panel's `row` (0-indexed).
pub(crate) fn switch_box_row(w: f32, two_rows: bool, row: usize) -> Box4 {
    let (d, _, _) = settings_boxes_for(w, two_rows);
    let mid = d[1] + 72.0 + row as f32 * 74.0 + 32.0;
    [d[2] - 24.0 - 16.0 - 40.0, mid - 12.0, d[2] - 24.0 - 16.0, mid + 12.0]
}

pub(crate) const LANG_ITEM_H: f32 = 26.0; // one item of the open list
pub(crate) const LANG_LIST: &str = "WinRustLangList";

/// Dialog panel and its (cancel, ok) buttons. Grows with the text: warnings must not end in "...".
pub(crate) fn dialog_boxes(w: f32) -> (Box4, Box4, Box4) {
    let lines: usize = DIALOG.with_borrow(|d| d.as_ref().map_or(0, |d| d.text.lines().map(|l| l.chars().map(|c| if c >= '\u{2E80}' { 2 } else { 1 }).sum::<usize>().div_ceil(82).max(1)).sum()));
    panel_boxes(w, (lines as f32 * 17.5 + 150.0).clamp(240.0, WIN_H - 16.0))
}

/// The settings panel (one or two switches) and its (unused, done) buttons: a dialog's, shorter.
pub(crate) fn settings_boxes_for(w: f32, two_rows: bool) -> (Box4, Box4, Box4) {
    panel_boxes(w, if two_rows { 284.0 } else { 210.0 })
}

pub(crate) fn panel_boxes(w: f32, dh: f32) -> (Box4, Box4, Box4) {
    let dw = 640.0;
    let (l, t) = ((w - dw) / 2.0, (WIN_H - dh) / 2.0);
    let (bt, r) = (t + dh - 20.0 - BTN_H, l + dw - 20.0);
    ([l, t, l + dw, t + dh], [r - BTN_W - 8.0 - BTN_W, bt, r - BTN_W - 8.0, bt + BTN_H], [r - BTN_W, bt, r, bt + BTN_H])
}
