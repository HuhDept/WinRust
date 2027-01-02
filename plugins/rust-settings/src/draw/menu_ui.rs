//! Drawing of the Right-click menu rows: the handler row, its expanded detail lines, the file row's folder button,
//! and the command rows shared with the other pages.

use super::cache::program_icon;
use super::*;

/// The label, subtitle, quick-menu placement pill and expand arrow of a right-click menu handler; its switch is drawn by the caller.
pub(crate) fn menu_row(mem: HDC, ink: &mut Ink, e: &menu::Entry, r: RECT, inner: RECT, t: &Theme, p: &dyn Fn(i32) -> i32) {
    let open = menu::is_open(&e.clsid);
    let quick_right = crate::menu::QUICK_PILL_RIGHT;
    let quick_w = crate::menu::QUICK_PILL_W;
    let lr = RECT { right: inner.right - p(quick_right + quick_w + 8), ..inner };
    row_label(ink, &e.name, Some(&e.subtitle), r, lr, t.fg, t.dim, p);
    let arrow = RECT { left: inner.right - p(74), right: inner.right - p(50), ..inner };
    ink.icon(13.0, if open { "\u{E70D}" } else { "\u{E76C}" }, arrow, if open { t.accent } else { t.dim }, DT_CENTER);
    let placement = if e.on { e.placement } else { None };
    let (quick_label, quick_on) = match placement {
        None => (tr!("rust_settings.ctx_ext_quick_off"), false),
        Some(winrust_common::contextmenu::ExtensionPlacement::InMenu) => (tr!("rust_settings.ctx_ext_quick_menu"), true),
        Some(_) => (tr!("rust_settings.ctx_ext_quick_submenu"), true),
    };
    let pr = RECT {
        left: inner.right - p(quick_right + quick_w),
        right: inner.right - p(quick_right),
        top: (r.top + r.bottom) / 2 - p(13),
        bottom: (r.top + r.bottom) / 2 + p(13),
    };
    let rd = if t.square { 0 } else { p(13) };
    unsafe { glass::with_canvas(mem, |g| glass::field(g, pr, t, rd, if quick_on { 1.0 } else { 0.0 })); }
    ink.body(12.5, quick_label, pr, if quick_on { t.accent } else { t.dim }, DT_CENTER);
}

/// One indented, compact detail line under an expanded handler: a muted label on the left, its value on the right;
/// the file line gets the folder button that shows the module in Explorer.
pub(crate) unsafe fn paint_detail(ink: &mut Ink, mem: HDC, a: &App, t: &Theme, d: &menu::Detail, r: RECT, inner: RECT, p: &dyn Fn(i32) -> i32) {
    let inner = RECT { left: inner.left + p(DETAIL_INDENT), ..inner };
    let font = a.fonts[0];
    match d {
        menu::Detail::Info(label, value) => {
            let lw = unsafe { text_width(mem, font, label) }.min(((inner.right - inner.left) / 2).max(0));
            ink.body(13.0, label, RECT { right: inner.left + lw, ..inner }, t.dim, DT_LEFT);
            ink.body(13.0, value, RECT { left: inner.left + lw + p(12), ..inner }, t.fg, DT_RIGHT);
        }
        menu::Detail::File { label, path } => {
            let right = inner.right - p(SIDE_BTN) - p(10);
            let lw = unsafe { text_width(mem, font, label) }.min(((right - inner.left) / 2).max(0));
            ink.body(13.0, label, RECT { right: inner.left + lw, ..inner }, t.dim, DT_LEFT);
            ink.body(13.0, path, RECT { left: inner.left + lw + p(12), right, ..inner }, t.fg, DT_RIGHT);
            unsafe { side_button(ink, mem, r, inner.right, t, a.dpi, "\u{E8B7}", t.fg) };
        }
    }
}

/// The button at the right end of a row: a folder (shows the file in Explorer) or a trash can.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn side_button(ink: &mut Ink, mem: HDC, r: RECT, right: i32, t: &Theme, dpi: i32, glyph: &str, color: u32) {
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let (btn, bh) = (p(SIDE_BTN), p(26));
    let top = (r.top + r.bottom - bh) / 2;
    let br = RECT { left: right - btn, top, right, bottom: top + bh };
    unsafe { glass::with_canvas(mem, |g| glass::field(g, br, t, if t.square { 0 } else { p(8) }, 0.0)); }
    ink.icon(13.0, glyph, br, color, DT_CENTER);
}

/// A `Row::Item`: label (with an optional hint) on the left, the dim or accent value on the right, and either the
/// arrow of a clickable row, a check for a default, or the button of a reveal row (folder) or of a paired device (trash can).
pub(crate) unsafe fn paint_item(mem: HDC, ink: &mut Ink, a: &App, t: &Theme, r: RECT, inner: RECT, hint: Option<&str>, is_new: bool, label: &str, value: &str, cmd: &Cmd, p: &dyn Fn(i32) -> i32) {
    let mut inner = inner;
    if let Cmd::Uninstall(_, src) | Cmd::RemoveStoreApp(_, src) = cmd {
        // the program's icon on the left, as in Windows' list
        let sz = p(24);
        let ic = unsafe { program_icon(src, sz) };
        unsafe { DrawIconEx(mem, inner.left, (inner.top + inner.bottom - sz) / 2, ic, sz, sz, 0, null_mut(), DI_NORMAL); }
        inner.left += sz + p(12);
    }
    let bt = if let Cmd::BtDevice(id) = cmd { Some(id.as_str()) } else { None };
    let armed = a.armed.as_deref() == Some(bt.unwrap_or(label)) && !matches!(cmd, Cmd::RemoveStoreApp(..)); // two devices can have one name
    let value = if armed { tr!("rust_settings.click_again").to_string() } else { value.to_string() };
    let reveal = bt.is_some() || matches!(cmd, Cmd::Reveal(_));
    let btn = p(SIDE_BTN);
    let avail = (inner.right - inner.left - if reveal { btn + p(26) } else { p(38) }).max(0);
    let vw = unsafe { text_width(mem, a.fonts[0], &value) }.min(avail / 2);
    let lw = unsafe { text_width(mem, a.fonts[0], label) }.min((avail - vw).max(avail / 2));
    let lr = RECT { right: if hint.is_some() { (inner.right - if reveal { btn + p(16) } else { p(28) } - vw).max(inner.left + lw) } else { inner.left + lw }, ..inner };
    row_label(ink, label, hint, r, lr, if armed { t.bad } else { t.fg }, t.dim, p);
    let default = match cmd { Cmd::DefaultApps(_, done) => Some(*done), _ => None };
    let color = if armed { t.bad } else if default == Some(true) { sidebar::good(t) } else if default == Some(false) || matches!(cmd, Cmd::Portal) || matches!(cmd, Cmd::Vpn(v) if v.on) || value == tr!("rust_settings.connected") { t.accent } else { t.dim };
    let value_right = inner.right - if reveal { btn + p(12) } else { p(22) };
    if is_new {
        unsafe { paint_new_chip(mem, ink, a, t, r, inner.left, value_right - vw - p(8), label, hint.is_some(), p) };
    }
    ink.body(14.5, &value, RECT { left: inner.left + lw + p(16), right: value_right, ..inner }, color, DT_RIGHT);
    if reveal {
        let (glyph, color) = if bt.is_none() { ("\u{E8B7}", t.fg) } else { ("\u{E74D}", if armed { t.bad } else { t.dim }) };
        unsafe { side_button(ink, mem, r, inner.right, t, a.dpi, glyph, color) };
    } else {
        let (glyph, icon_ink) = match default {
            _ if matches!(cmd, Cmd::BtStop) => ("\u{E711}", t.dim),
            _ if matches!(cmd, Cmd::BtScan) => (if bt::picker_open() { "\u{E72C}" } else { "\u{E710}" }, t.accent),
            Some(true) => ("\u{E73E}", color),
            Some(false) => ("\u{E76C}", color),
            None => ("\u{E76C}", t.dim),
        };
        ink.icon(13.0, glyph, inner, icon_ink, DT_RIGHT);
    }
}

/// Draws a small accent "New" chip immediately after `label` when it fits inside `limit_right`.
pub(crate) unsafe fn paint_new_chip(
    mem: HDC,
    ink: &mut Ink,
    a: &App,
    t: &Theme,
    r: RECT,
    left: i32,
    limit_right: i32,
    label: &str,
    has_hint: bool,
    p: &dyn Fn(i32) -> i32,
) {
    let chip = whats_new::new_chip_label();
    let lw = unsafe { text_width(mem, a.fonts[0], label) };
    let cw = unsafe { text_width(mem, a.fonts[3], chip) } + p(14);
    let x = left + lw + p(10);
    if x + cw > limit_right {
        return;
    }
    let (top, bottom) = if has_hint {
        (r.top + p(8), r.top + p(28))
    } else {
        let h = p(20);
        let top = (r.top + r.bottom - h) / 2;
        (top, top + h)
    };
    let cr = RECT { left: x, top, right: x + cw, bottom };
    let rd = if t.square { 0 } else { p(10) };
    unsafe { glass::with_canvas(mem, |g| glass::fill_rounded_on(g, cr, t.accent, if t.light { 0.16 } else { 0.24 }, rd)); }
    ink.bold(11.0, chip, cr, t.accent, DT_CENTER);
}
