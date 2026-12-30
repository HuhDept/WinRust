//! Settings panel for `rust-explorer`: opt-in `HKCU\...\Winlogon\Shell` toggle with mandatory trade-off warning.
use super::*;

pub(crate) fn rx_panel_boxes(w: f32) -> (Box4, Box4, Box4) {
    panel_boxes(w, 356.0)
}

pub(crate) fn rx_switch_box(w: f32) -> Box4 {
    let (d, _, _) = rx_panel_boxes(w);
    let mid = d[1] + 72.0 + 34.0;
    [d[2] - 24.0 - 16.0 - 40.0, mid - 12.0, d[2] - 24.0 - 16.0, mid + 12.0]
}

pub(crate) fn hit_rx_panel(w: f32, inside: impl Fn(Box4) -> bool) -> Option<usize> {
    let (_, _, closeb) = rx_panel_boxes(w);
    if inside(rx_switch_box(w)) {
        Some(ID_SWITCH)
    } else if inside(closeb) {
        Some(ID_CANCEL)
    } else {
        None
    }
}

/// Toggles the opt-in "Skip Windows Explorer on logon" switch off the UI thread.
pub(crate) fn switch_skip_explorer(hwnd: HWND) {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    let h = hwnd as isize;
    thread::spawn(move || {
        *MSG.lock().unwrap() = match set_skip_explorer_shell(!skip_explorer_shell()) {
            Ok(()) => (String::new(), true),
            Err(e) => (trf!("installer.error_6", e = e), false),
        };
        BUSY.store(false, Relaxed);
        unsafe { InvalidateRect(h as HWND, null(), 0) };
    });
}

pub(crate) fn rx_skip_explorer_warning() -> &'static str {
    tr!("installer.warning_advanced_native_virtual_desktops")
}

pub(crate) unsafe fn paint_rx_panel(ui: &Ui, w: f32, i: usize, hover: Option<usize>) {
    let hot = |id: usize| hover == Some(id);
    let (d, _, closeb) = rx_panel_boxes(w);
    ui.round(d, 4.0, PANEL, BORDER);
    ui.shape([d[0], d[1], d[2], d[1] + 3.0], 0.0, argb(ACCENT, 255));
    ui.text(
        &trf!("installer.settings", PLUGINS[i].title.get()),
        [d[0] + 24.0, d[1] + 22.0, d[2] - 24.0, d[1] + 50.0],
        16.0, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let group = [d[0] + 24.0, d[1] + 72.0, d[2] - 24.0, d[1] + 72.0 + 68.0];
    let inner = rgb(56, 56, 56);
    ui.round(group, 3.0, inner, inner);
    let (sw, t) = (rx_switch_box(w), group[1]);
    let label = tr!("installer.skip_windows_explorer_on_logon_advanced");
    let sub = tr!("installer.starts_rs_shell_directly_via_hkcu_winlog");
    ui.text(label, [group[0] + 16.0, t + 12.0, sw[0] - 12.0, t + 34.0], 13.5, 500, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    ui.text(sub, [group[0] + 16.0, t + 36.0, sw[0] - 12.0, t + 56.0], 11.5, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    switch(ui, sw, skip_explorer_shell(), BUSY.load(Relaxed));

    // Mandatory trade-off warning box right below the toggle.
    let (msg, ok) = MSG.lock().unwrap().clone();
    let show_err = !ok && !msg.is_empty();
    let warn_bottom = if show_err { closeb[1] - 34.0 } else { closeb[1] - 14.0 };
    let warn_box = [d[0] + 24.0, group[3] + 12.0, d[2] - 24.0, warn_bottom];
    let warn_bg = rgb(54, 46, 30);
    let warn_border = rgb(196, 152, 42);
    ui.round(warn_box, 3.0, warn_bg, warn_border);
    ui.text_in("\u{E7BA}", [warn_box[0] + 12.0, warn_box[1] + 10.0, warn_box[0] + 34.0, warn_box[1] + 34.0], 16.0, 400, rgb(255, 204, 0), DT_CENTER | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face());
    ui.text(
        rx_skip_explorer_warning(),
        [warn_box[0] + 40.0, warn_box[1] + 10.0, warn_box[2] - 14.0, warn_box[3] - 10.0],
        11.5, 400, SOFT, DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
    );
    if show_err {
        ui.text(&msg, [d[0] + 24.0, warn_bottom + 4.0, d[2] - 24.0, closeb[1] - 4.0], 11.5, 500, rgb(255, 176, 168), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }

    button(ui, closeb, tr!("installer.done"), 0, hot(ID_CANCEL));
}
