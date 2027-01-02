use super::layout::{*, ID_CHECK, ID_UPDATE};
use crate::*;

// ---------- formatting & drawing helpers ----------

#[path = "paint_labels.rs"]
mod labels;
use labels::fmt_age;
pub(super) use labels::restart_banner;

unsafe fn round_fill(g: *mut GpGraphics, b: Box4, rad: f32, color: u32) {
    let s = SCALE.get();
    let (x, y, w, h) = (b[0] * s, b[1] * s, (b[2] - b[0]) * s, (b[3] - b[1]) * s);
    let d = (rad * 2.0 * s).min(h).min(w).max(0.01);
    let mut path = null_mut::<GpPath>();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut br = null_mut::<GpSolidFill>();
    GdipCreateSolidFill(argb(color, 255), &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
}

unsafe fn round_box(g: *mut GpGraphics, b: Box4, rad: f32, fill: u32, line: u32) {
    if line != fill {
        round_fill(g, b, rad, line);
        let i = 1.0 / SCALE.get();
        round_fill(g, [b[0] + i, b[1] + i, b[2] - i, b[3] - i], rad - i, fill);
    } else {
        round_fill(g, b, rad, fill);
    }
}

unsafe fn draw_txt(dc: HDC, s: &str, b: Box4, size: f32, wt: i32, color: u32, flags: u32) {
    let f = CreateFontW(-px(size), 0, 0, 0, wt, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::sans_face()).as_ptr());
    let of = SelectObject(dc, f);
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT as i32);
    let mut r = RECT { left: px(b[0]), top: px(b[1]), right: px(b[2]), bottom: px(b[3]) };
    DrawTextW(dc, wide(&winrust_common::bidi::display(s)).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
    SelectObject(dc, of);
    DeleteObject(f);
}

unsafe fn draw_check(g: *mut GpGraphics, dc: HDC, b: Box4, checked: bool) {
    if checked {
        round_box(g, b, 3.0, ACCENT, ACCENT);
        draw_txt(dc, "\u{2713}", b, 11.0, 700, rgb(18, 18, 18), DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    } else {
        round_box(g, b, 3.0, rgb(32, 32, 32), rgb(110, 110, 110));
    }
}

pub(super) unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut rc = RECT::default();
    GetClientRect(hwnd, &mut rc);
    let (cw, ch) = (rc.right, rc.bottom);
    if cw <= 0 || ch <= 0 {
        EndPaint(hwnd, &ps);
        return;
    }
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, cw, ch);
    let old = SelectObject(mem, bmp);
    let mut g = null_mut::<GpGraphics>();
    GdipCreateFromHDC(mem, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);

    let snap = ST.with_borrow(|c| c.as_ref().map(|a| a.lock().unwrap().clone())).unwrap_or_default();
    let snap_ref = &snap;
    #[cfg(debug_assertions)]
    let is_demo = snap.demo;
    #[cfg(not(debug_assertions))]
    let is_demo = false;
    let State {
        busy, has_error, status, latest, checked, auto_on, notify_on, dev_on, retry_refresh,
        prev_backup, prog_active, prog_label, prog_pct,
        components, row_state, restart_needed, restart_checked, hover, ..
    } = snap.clone();
    let restart_mode = !restart_needed.is_empty();
    let sel_count = restart_needed.iter().filter(|id| restart_checked.contains(*id)).count();

    // Background & top header
    let bg_br = CreateSolidBrush(BG);
    FillRect(mem, &rc, bg_br);
    DeleteObject(bg_br);
    let head = RECT { left: 0, top: 0, right: cw, bottom: px(64.0) };
    let hbr = CreateSolidBrush(rgb(24, 24, 24));
    FillRect(mem, &head, hbr);
    DeleteObject(hbr);
    let abr = CreateSolidBrush(ACCENT);
    FillRect(mem, &RECT { left: 0, top: px(63.0), right: cw, bottom: px(65.0) }, abr);
    DeleteObject(abr);

    let title = if is_demo { "WinRust Updater (Demo)" } else { "WinRust Updater" };
    draw_txt(mem, title, [24.0, 12.0, UW_W - 24.0, 38.0], 19.0, 600, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    let ver_label = super::channel::installed_label();
    let ver_line = trf!("installer.installed_last_check", ver_label, fmt_age(checked));
    let ver_box = [24.0, 38.0, UW_W - 24.0, 58.0];
    draw_txt(mem, &ver_line, ver_box, 12.0, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    super::channel::set_header_ver_box(mem, &ver_line, &ver_label, ver_box, 12.0);

    // Status banner (2-line wrapped): red on error, amber when apps need restart, green on update available
    let (sc_border, status_fg) = if has_error {
        (BAD, BAD)
    } else if restart_mode {
        (WARN_AMBER, WARN_AMBER)
    } else if latest.is_some() {
        (ACCENT, GOOD)
    } else {
        (BORDER, TEXT)
    };
    let sb = status_box();
    round_box(g, sb, 6.0, PANEL, sc_border);
    draw_txt(mem, &status, [sb[0] + 12.0, sb[1] + 5.0, sb[2] - 12.0, sb[3] - 5.0], 11.8, 400, status_fg, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS);

    if dev_on {
        super::dev_panel::paint_dev_rows(g, mem, snap_ref, round_box, round_fill, draw_txt);
    } else {
        // Auto-update, notify-only, and Developer channel toggle rows
        let auto_bg = if hover == Some(ID_AUTO) { lerp(PANEL, TEXT, 0.04) } else { PANEL };
        let ab = row_auto();
        round_box(g, ab, 6.0, auto_bg, BORDER);
        draw_txt(mem, tr!("installer.automatic_background_checks"), [36.0, ab[1] + 4.0, UW_W - 92.0, ab[1] + 24.0], 13.0, 600, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
        draw_txt(mem, tr!("installer.at_boot_and_hourly_when_online_no_tray_i"), [36.0, ab[1] + 22.0, UW_W - 92.0, ab[1] + 41.0], 11.5, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        let tr = [UW_W - 76.0, ab[1] + 13.0, UW_W - 36.0, ab[1] + 31.0];
        round_box(g, tr, 9.0, if auto_on { ACCENT } else { rgb(70, 70, 70) }, if auto_on { ACCENT } else { BORDER });
        let kx = if auto_on { tr[2] - 11.0 } else { tr[0] + 11.0 };
        round_fill(g, [kx - 6.0, tr[1] + 3.0, kx + 6.0, tr[1] + 15.0], 6.0, TEXT);
        let notify_bg = if hover == Some(ID_NOTIFY) { lerp(PANEL, TEXT, 0.04) } else { PANEL };
        let nb = row_notify();
        round_box(g, nb, 6.0, notify_bg, BORDER);
        draw_txt(mem, tr!("installer.notify_only_ask_before_installing"), [36.0, nb[1] + 4.0, UW_W - 92.0, nb[1] + 24.0], 13.0, 600, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        draw_txt(mem, tr!("installer.show_an_update_notification_instead_of_i"), [36.0, nb[1] + 22.0, UW_W - 92.0, nb[1] + 41.0], 11.5, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        let ntr = [UW_W - 76.0, nb[1] + 13.0, UW_W - 36.0, nb[1] + 31.0];
        round_box(g, ntr, 9.0, if notify_on { ACCENT } else { rgb(70, 70, 70) }, if notify_on { ACCENT } else { BORDER });
        let nkx = if notify_on { ntr[2] - 11.0 } else { ntr[0] + 11.0 };
        round_fill(g, [nkx - 6.0, ntr[1] + 3.0, nkx + 6.0, ntr[1] + 15.0], 6.0, TEXT);
        let dev_bg = if hover == Some(ID_DEV) { lerp(PANEL, TEXT, 0.04) } else { PANEL };
        let db = super::channel::row_dev();
        round_box(g, db, 6.0, dev_bg, BORDER);
        draw_txt(mem, tr!("installer.receive_developer_builds"), [36.0, db[1] + 4.0, UW_W - 92.0, db[1] + 24.0], 13.0, 600, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        draw_txt(mem, tr!("installer.latest_main_builds_signed_auto_update_or"), [36.0, db[1] + 22.0, UW_W - 92.0, db[1] + 41.0], 11.5, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        let dtr = [UW_W - 76.0, db[1] + 13.0, UW_W - 36.0, db[1] + 31.0];
        round_box(g, dtr, 9.0, if dev_on { ACCENT } else { rgb(70, 70, 70) }, if dev_on { ACCENT } else { BORDER });
        let dkx = if dev_on { dtr[2] - 11.0 } else { dtr[0] + 11.0 };
        round_fill(g, [dkx - 6.0, dtr[1] + 3.0, dkx + 6.0, dtr[1] + 15.0], 6.0, TEXT);
    }

    // Single clean progress bar matching WinRust Setup (label left, lime percentage right, 1 bar below)
    if prog_active {
        draw_txt(mem, &prog_label, [24.0, 286.0, UW_W - 84.0, 306.0], 12.0, 400, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        draw_txt(mem, &format!("{prog_pct}%"), [UW_W - 80.0, 286.0, UW_W - 24.0, 306.0], 12.0, 600, ACCENT, DT_RIGHT | DT_SINGLELINE | DT_VCENTER);
        let bar_l = 24.0;
        let bar_r = UW_W - 24.0;
        let bar_t = 310.0;
        let bar_b = 317.0;
        round_fill(g, [bar_l, bar_t, bar_r, bar_b], 3.0, rgb(56, 56, 56));
        if prog_pct > 0 {
            let fill_r = (bar_l + (bar_r - bar_l) * (prog_pct.min(100) as f32 / 100.0)).max(bar_l + 6.0);
            round_fill(g, [bar_l, bar_t, fill_r.min(bar_r), bar_b], 3.0, ACCENT);
        }
    } else {
        let sec_title = if restart_mode {
            tr!("installer.installed_components_select_apps_to_rest")
        } else {
            tr!("installer.installed_components")
        };
        draw_txt(mem, sec_title, [24.0, 284.0, UW_W - 24.0, 306.0], 12.5, 600, if restart_mode { WARN_AMBER } else { DIM }, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    }

    // Component list (clean rows — no per-row % spam or mini bars)
    let lb = list_box(prog_active);
    round_box(g, lb, 6.0, PANEL, BORDER);
    if components.is_empty() {
        draw_txt(mem, tr!("installer.no_winrust_components_installed"), [36.0, lb[1] + 10.0, UW_W - 36.0, lb[1] + 38.0], 13.0, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    } else {
        let rh = row_h();
        let max_rows = max_visible_rows(prog_active);
        for (i, (id, label)) in components.iter().take(max_rows).enumerate() {
            let rr = row_rect(i, prog_active);
            let y0 = rr[1];
            let needs_r = restart_needed.contains(id);
            let rs = row_state.get(id).copied();
            if needs_r && hover == Some(ID_ROW_BASE + i) {
                round_fill(g, rr, 4.0, lerp(PANEL, TEXT, 0.05));
            }
            if i > 0 {
                let sbr = CreateSolidBrush(rgb(52, 52, 52));
                FillRect(mem, &RECT { left: px(36.0), top: px(y0), right: px(UW_W - 36.0), bottom: px(y0) + 1 }, sbr);
                DeleteObject(sbr);
            }
            let label_x = if needs_r {
                draw_check(g, mem, [36.0, y0 + 4.5, 50.0, y0 + 18.5], restart_checked.contains(id));
                58.0
            } else if rs == Some(RowBadge::Updating) {
                draw_txt(mem, "\u{25B8}", [35.0, y0, 50.0, y0 + rh], 12.5, 600, ACCENT, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
                54.0
            } else {
                38.0
            };
            draw_txt(mem, label, [label_x, y0, UW_W - 180.0, y0 + rh], 12.0, 400, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
            let (badge, badge_color) = match rs {
                Some(RowBadge::Updating) => (tr!("installer.updating"), DIM),
                Some(RowBadge::Waiting) => (tr!("installer.waiting"), DIM),
                Some(RowBadge::Updated) => (tr!("installer.updated_5"), GOOD),
                Some(RowBadge::Restarted) => (tr!("installer.restarted"), GOOD),
                Some(RowBadge::Failed) => (tr!("installer.failed_2"), BAD),
                None if needs_r => (tr!("installer.restart_needed"), WARN_AMBER),
                None if latest.is_some() => (tr!("installer.update_available"), GOOD),
                None => (tr!("installer.installed_4"), DIM),
            };
            draw_txt(mem, badge, [UW_W - 180.0, y0, UW_W - 38.0, y0 + rh], 11.5, 400, badge_color, DT_RIGHT | DT_SINGLELINE | DT_VCENTER);
        }
    }

    // Bottom buttons
    let cb = btn_check(restart_mode);
    let check_bg = if busy { rgb(48, 48, 48) } else if hover == Some(ID_CHECK) { lerp(PANEL, TEXT, 0.08) } else { PANEL };
    round_box(g, cb, 6.0, check_bg, BORDER);
    draw_txt(mem, if busy { tr!("installer.working") } else { tr!("installer.check") }, cb, 12.5, 600, if busy { DIM } else { TEXT }, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);

    if restart_mode {
        let can_sel = !busy && sel_count > 0;
        let sb_rect = btn_restart_sel();
        let sel_bg = if !can_sel { rgb(48, 48, 48) } else if hover == Some(ID_RESTART_SEL) { lerp(PANEL, TEXT, 0.08) } else { PANEL };
        round_box(g, sb_rect, 6.0, sel_bg, if can_sel { WARN_AMBER } else { BORDER });
        let sel_txt = trf!("installer.restart_selected", sel_count = sel_count);
        draw_txt(mem, &sel_txt, sb_rect, 12.0, 600, if can_sel { WARN_AMBER } else { DIM }, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);

        let can_all = !busy;
        let ab_rect = btn_restart_all();
        let all_bg = if !can_all { rgb(48, 48, 48) } else if hover == Some(ID_RESTART_ALL) { lerp(ACCENT, TEXT, 0.14) } else { ACCENT };
        round_box(g, ab_rect, 6.0, all_bg, if can_all { all_bg } else { BORDER });
        draw_txt(mem, tr!("installer.restart_all"), ab_rect, 12.0, 600, if can_all { rgb(20, 20, 20) } else { DIM }, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    } else {
        if !dev_on && let Some(prev) = &prev_backup {
            let rb = btn_restore_prev();
            let r_bg = if busy { rgb(48, 48, 48) } else if hover == Some(ID_RESTORE_PREV) { lerp(PANEL, TEXT, 0.08) } else { PANEL };
            round_box(g, rb, 6.0, r_bg, BORDER);
            let r_txt = trf!("installer.restore_previous_btn", v = prev.from_version);
            draw_txt(mem, &r_txt, rb, 12.0, 600, if busy { DIM } else { TEXT }, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        }
        let (can_upd, upd_txt) = if dev_on {
            super::dev_panel::primary_button(snap_ref)
        } else {
            (!busy && latest.is_some(), if retry_refresh { super::channel::retry_label() } else { tr!("installer.update_now") })
        };
        let upd_bg = if !can_upd { rgb(48, 48, 48) } else if hover == Some(ID_UPDATE) { lerp(ACCENT, TEXT, 0.14) } else { ACCENT };
        round_box(g, btn_update(), 6.0, upd_bg, if can_upd { upd_bg } else { BORDER });
        draw_txt(mem, upd_txt, btn_update(), 12.5, 600, if can_upd { rgb(20, 20, 20) } else { DIM }, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    GdipDeleteGraphics(g);
    BitBlt(dc, 0, 0, cw, ch, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
    EndPaint(hwnd, &ps);
}
