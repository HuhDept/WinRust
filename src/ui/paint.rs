//! The window: top strip, active view (Desktop or Fluent List), footer, popover and modal overlays.
use super::*;

/// Pixels per logical px: the screen's DPI, shrunk so the whole window fits the work area (small screens, big DPI).
pub(crate) fn scale() -> f32 {
    unsafe {
        let dc = GetDC(null_mut());
        let mut s = GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0;
        ReleaseDC(null_mut(), dc);
        let mut wa: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0) != 0 {
            let frame = GetSystemMetrics(SM_CYCAPTION) + 2 * GetSystemMetrics(SM_CYFIXEDFRAME) + 8;
            s = s.min(((wa.bottom - wa.top - frame) as f32 / WIN_H).min((wa.right - wa.left - 8) as f32 / WIN_W).max(0.5));
        }
        s
    }
}

pub(crate) unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    let (cw, ch) = (rc.right, rc.bottom);
    let mem = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, cw, ch);
    let ob = SelectObject(mem, bmp);
    let s = scale();
    let bgb = CreateSolidBrush(BG);
    FillRect(mem, &rc, bgb);
    DeleteObject(bgb);
    let mut g = null_mut::<GpGraphics>();
    GdipCreateFromHDC(mem, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let ui = Ui { dc: mem, g, s };
    let w = cw as f32 / s;
    let hover = HOVER.get();
    let hot = |id: usize| hover == Some(id);
    let st = State::read();

    paint_topbar(&ui, &st, hover);
    match VIEW_MODE.get() {
        ViewMode::Desktop => desk::paint(&ui, &st, hover),
        ViewMode::List => list_view::paint(&ui, &st, hover),
    }
    footer(&ui, &st, hover);

    if VIEW_MODE.get() == ViewMode::Desktop
        && let Some(i) = INFO_OPEN.get() {
            paint_popover(&ui, i, hover);
        }

    // confirmation dialog over the dimmed window
    let dialog = DIALOG.with_borrow(|d| d.as_ref().map(|d| (d.title.clone(), d.text.clone(), d.ok.clone(), d.danger)));
    if let Some((title, text, ok_label, danger)) = dialog {
        ui.shape([0.0, 0.0, w, WIN_H + 1.0], 0.0, argb(0, 160));
        let (d, cancel, okb) = dialog_boxes(w);
        ui.round(d, 4.0, PANEL, BORDER);
        ui.shape([d[0], d[1], d[2], d[1] + 3.0], 0.0, argb(if danger { BAD } else { ACCENT }, 255));
        let tl = if danger { d[0] + 54.0 } else { d[0] + 24.0 };
        if danger {
            ui.text_in("\u{E7BA}", [d[0] + 24.0, d[1] + 22.0, tl, d[1] + 50.0], 20.0, 400, rgb(255, 204, 0), DT_LEFT | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face());
        }
        ui.text(&title, [tl, d[1] + 22.0, d[2] - 24.0, d[1] + 50.0], 16.0, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        ui.text(&text, [d[0] + 24.0, d[1] + 60.0, d[2] - 24.0, cancel[1] - 14.0], 12.5, 400, DIM, DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
        button(&ui, cancel, tr!("installer.cancel"), 1, hot(ID_CANCEL));
        button(&ui, okb, &ok_label, if danger { 2 } else { 0 }, hot(ID_OK));
    }

    // settings panel of a plugin (topbar: the OneDrive icon, rust-search: Windows' own search and indexing on battery, rust-explorer: logon shell, wintools: app list)
    if let Some(i) = SETTINGS.get() {
        ui.shape([0.0, 0.0, w, WIN_H + 1.0], 0.0, argb(0, 160));
        if PLUGINS[i].name == "wintools" {
            paint_wt_panel(&ui, w, i, hover);
        } else if PLUGINS[i].name == RUST_EXPLORER {
            paint_rx_panel(&ui, w, i, hover);
        } else {
            let two_rows = two_switches(i);
            let (d, _, closeb) = settings_boxes_for(w, two_rows);
            ui.round(d, 4.0, PANEL, BORDER);
            ui.shape([d[0], d[1], d[2], d[1] + 3.0], 0.0, argb(ACCENT, 255));
            ui.text(&trf!("installer.settings_2", PLUGINS[i].title.get()), [d[0] + 24.0, d[1] + 22.0, d[2] - 24.0, d[1] + 50.0], 16.0, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            let group = [d[0] + 24.0, d[1] + 72.0, d[2] - 24.0, d[1] + 72.0 + 64.0];
            let inner = rgb(56, 56, 56);
            ui.round(group, 3.0, inner, inner);
            let (sw, t) = (switch_box_row(w, two_rows, 0), group[1]);
            let (label, sub, on) = if PLUGINS[i].name == "rust-search" {
                (tr!("installer.keep_windows_search_on"), tr!("installer.it_works_next_to_winrust_s_search_instea"), keep_windows_search())
            } else {
                (tr!("installer.hide_the_onedrive_icon"), tr!("installer.sync_keeps_working"), od_hidden())
            };
            ui.text(label, [group[0] + 16.0, t + 12.0, sw[0] - 12.0, t + 32.0], 14.0, 500, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
            ui.text(sub, [group[0] + 16.0, t + 32.0, sw[0] - 12.0, t + 52.0], 12.0, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
            switch(&ui, sw, on, BUSY.load(Relaxed));
            if two_rows {
                let g2 = [d[0] + 24.0, d[1] + 72.0 + 74.0, d[2] - 24.0, d[1] + 72.0 + 74.0 + 64.0];
                ui.round(g2, 3.0, inner, inner);
                let (sw2, t2) = (switch_box_row(w, true, 1), g2[1]);
                let (l2, s2, on2) = if PLUGINS[i].name == "rust-search" {
                    (tr!("installer.pause_indexing_on_battery"), tr!("installer.search_keeps_working_the_index_catches_u"), pause_on_battery())
                } else {
                    let l2 = tr!("installer.disable_windows_feeds_widgets");
                    let s2 = tr!("installer.writes_a_machine_wide_hklm_policy_remove");
                    (l2, s2, feeds_hidden())
                };
                ui.text(l2, [g2[0] + 16.0, t2 + 12.0, sw2[0] - 12.0, t2 + 32.0], 14.0, 500, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
                ui.text(s2, [g2[0] + 16.0, t2 + 32.0, sw2[0] - 12.0, t2 + 52.0], 12.0, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
                switch(&ui, sw2, on2, BUSY.load(Relaxed));
            }
            button(&ui, closeb, tr!("installer.done_2"), 0, hot(ID_CANCEL));
        }
    }

    GdipDeleteGraphics(g);
    BitBlt(hdc, 0, 0, cw, ch, mem, 0, 0, SRCCOPY);
    SelectObject(mem, ob);
    DeleteObject(bmp);
    DeleteDC(mem);
    EndPaint(hwnd, &ps);
}

pub(crate) unsafe fn footer(ui: &Ui, s: &State, hover: Option<usize>) {
    let hot = |id: usize| hover == Some(id);
    let icons = winrust_common::style::icon_face();
    ui.shape([0.0, DESK_H, WIN_W, WIN_H + 1.0], 0.0, argb(HEAD, 255));
    let link = |id: usize| if hot(id) { TEXT } else { LIT };
    let left = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;

    ui.text(&format!("WinRust {}", update::current()), [PAD, UP_T, PAD + 130.0, UP_T + LINK_H], 12.0, 400, lerp(DIM, HEAD, 0.15), left);
    if let Some(v) = update::NEWER.lock().unwrap().clone() {
        ui.text(&trf!("installer.new_version", v), update_box(), 12.0, 600, link(ID_UPDATE), left);
    }
    match s.page {
        0 if s.upd => {}
        0 if rows().any(|i| INSTALLED[i].load(Relaxed)) => {
            ui.text(tr!("installer.remove_winrust_2"), rollback_box(), 13.0, 400, if hot(ID_ROLLBACK) { TEXT } else { rgb(255, 138, 128) }, left);
            if winrust_common::shortcuts::tool_exe().is_some() {
                ui.text(tr!("installer.shortcuts"), shortcuts_box(), 13.0, 600, link(ID_SHORTCUTS), left);
            }
        }
        0 => if let Some(i) = trial_component(s.upd) {
            let label = format!("{}: {}", PLUGINS[i].title.get(), tr!("installer.try_for_15_minutes_without_installing"));
            ui.text(&label, wide_link_box(), 13.0, 600, link(ID_TRY), left);
        },
        3 if show_default_link() => ui.text(tr!("installer.make_winrust_notepad_the_default_app"), wide_link_box(), 13.0, 600, link(ID_DEFAULT_APPS), left),
        _ => {}
    }

    if s.page == 2 {
        let (a, b) = match s.steps.iter().position(|&(i, _)| i == s.job) {
            Some(q) if !REMOVING_ALL.get() => (0.0, (q as f32 + 0.5) / s.steps.len() as f32),
            _ => ((-0.3 + 1.3 * clock(1400)).max(0.0), (1.3 * clock(1400)).min(1.0)),
        };
        ui.shape([0.0, DESK_H, WIN_W, DESK_H + 5.0], 0.0, argb(rgb(52, 66, 82), 255));
        ui.shape([WIN_W * a, DESK_H, WIN_W * b, DESK_H + 5.0], 0.0, argb(ACCENT, 255));
        return;
    }
    let lb = lang_box();
    let open = LANG_OPEN.get().is_some();
    ui.round(lb, 4.0, if hot(ID_LANG) || open { rgb(38, 54, 72) } else { HEAD }, if open { LIT } else { rgb(82, 98, 116) });
    ui.text(i18n::lang().name(), [lb[0] + 10.0, lb[1], lb[2] - 26.0, lb[3]], 13.0, 400, TEXT, left);
    ui.text_in(if open { "\u{E70D}" } else { "\u{E70E}" }, [lb[2] - 22.0, lb[1], lb[2] - 8.0, lb[3]], 9.0, 400, DIM, DT_RIGHT | DT_SINGLELINE | DT_VCENTER, icons);
    if let Some((id, label)) = secondary() {
        button(ui, back_box(), label, 1, hot(id));
    }
    let (label, kind) = primary();
    button(ui, primary_box(), &label, kind, hot(ID_MAIN));
}
