//! The rows of a page: their labels, switches, sliders, fields and pictures.

use super::cache::preview_picture;
use super::values::{value_switch, value_text};
use super::video::walls_row;
use super::*;

/// Restores the device context when a clipped animated row leaves scope.
struct DcSave(HDC, i32);
impl Drop for DcSave {
    fn drop(&mut self) {
        unsafe { RestoreDC(self.0, self.1); }
    }
}

fn unavailable(ink: &mut Ink, label: &str, r: RECT, t: &Theme, p: &dyn Fn(i32) -> i32) {
    ink.body(type_scale::BODY, label, RECT { right: r.right - p(28), ..r }, t.dim, DT_LEFT);
    ink.icon(glyph_size::ACTION, "\u{E72E}", r, t.dim, DT_RIGHT);
}

pub(super) unsafe fn paint_rows(mem: HDC, a: &App, t: Theme, view: RECT, scroll: i32, hover: Option<usize>, ink: &mut Ink) {
    unsafe {
        let Some(pg) = a.pages.get(a.page) else { return };
        let cw = view.right;
        let p = |v: i32| (v as f64 * (a.dpi as f64 / 96.0)) as i32;
        let rd = |v: i32| if t.square { 0 } else { p(v) };
        let body = a.fonts[0];
        let small = a.fonts[3];
        // a switch at the right end of `inner`: None is drawn disabled
        let switch_text = |r: RECT| RECT { right: r.right - p(control::SWITCH_SLOT), ..r };
        let switch = |i: usize, inner: RECT, r: RECT, on: Option<bool>| {
            let at = fx::FX.with_borrow_mut(|f| f.knob(i, on == Some(true))); // the knob glides
            glass::with_canvas(mem, |g| glass::switch(g, inner.right, (r.top + r.bottom) / 2, on.map(|_| at), &t, a.dpi, false));
        };
        let (cl, cr) = col(cw, a.dpi);
        let tops = row_tops(&pg.rows);
        let row_y = |i: usize| p(ROWS_TOP + tops[i]) - scroll;
        if form::grouped(a.page) {
            form::sections(mem, &t, view, &pg.rows, row_y, a.dpi);
        }
        let mut playing: Option<winrust_common::live_wallpaper::Live> = None;
        let mut preview: Option<(Option<std::path::PathBuf>, Option<std::time::SystemTime>)> = None;
        let found = a.found.as_ref().and_then(|(section, name)| find::place(&pg.rows, section, name));
        let first_row = (0..pg.rows.len()).find(|&i| row_y(i) + p(row_height(&pg.rows[i])) > view.top).unwrap_or(pg.rows.len());
        let mut top_ctx: Option<(RECT, bool, bool, &str, bool, f32)> = None;
        for (i, row) in pg.rows.iter().enumerate().skip(first_row) {
            let y = row_y(i);
            if y > view.bottom {
                break;
            }
            let anim_h = p(row_height(row));
            if anim_h <= 0 {
                continue;
            }
            let r = RECT { left: cl, top: y, right: cr, bottom: y + anim_h };
            let (ctx_off, ctx_flash) = match row {
                Row::CtxMenuItem(entry_idx, ..) => fx::FX.with_borrow_mut(|f| f.reorder_step(*entry_idx)),
                _ => (0.0, 0.0),
            };
            let ctx_dy = (ctx_off * p(row_height(row)) as f32).round() as i32;
            let r = RECT { top: r.top + ctx_dy, bottom: r.bottom + ctx_dy, ..r };
            let (row, _reveal_clip) = match row {
                Row::Reveal(_, _, inner) => {
                    let saved = SaveDC(mem);
                    IntersectClipRect(mem, view.left, r.top, view.right, r.bottom);
                    (inner.as_ref(), Some(DcSave(mem, saved)))
                }
                other => (other, None),
            };
            let r = if _reveal_clip.is_some() { RECT { bottom: r.top + p(row_height(row)), ..r } } else { r };
            let inner = RECT { left: r.left + p(FORM_PAD), right: r.right - p(FORM_PAD), ..r };
            if matches!(row, Row::MenuGap) { continue; }
            if let Row::Header(s) = row {
                ink.bold(type_scale::SECTION, s, RECT { top: r.top + p(5), ..inner }, t.fg, DT_LEFT);
                continue;
            }
            if let Row::CtxMenuItem(_, sep, first_item, label, custom) = row
                && ctx_flash > 0.0
            {
                top_ctx = Some((r, *sep, *first_item, label.as_str(), *custom, ctx_flash));
                continue;
            }
            let first = i == 0 || standalone(&pg.rows[i - 1]);
            glass::with_canvas(mem, |g| {
                if !first && ctx_dy == 0 && !matches!(row, Row::Styles(_) | Row::Walls(..) | Row::Swatches(_) | Row::Preview(1..) | Row::Arrange(1..) | Row::BarPreview(_, 1..) | Row::BarPosition(1..) | Row::BarMenuItem(_, true, _) | Row::Detail(_)) {
                    glass::fill_rounded_on(g, RECT { bottom: r.top + 1, ..inner }, t.fg, surface::RULE, 0);
                }
                if found == Some(i) {
                    // the row a search result opened, until another page opens
                    glass::fill_rounded_on(g, highlight(r, a.page, row, a.dpi), t.accent, 0.12, rd(diameter::CONTROL));
                }
                if hover == Some(i) {
                    let k = fx::FX.with_borrow_mut(|f| f.row_hover(hover));
                    glass::fill_rounded_on(g, highlight(r, a.page, row, a.dpi), t.fg, surface::ROW_HOVER * k, rd(diameter::CONTROL));
                }
            });
            let is_new = whats_new::is_row_new(a.page, row);
            let (row, hint) = match row { Row::Hint(inner, h) => (inner.as_ref(), Some(h.as_str())), r => (r, None) };
            match row {
                Row::Header(_) | Row::Hint(..) | Row::Reveal(..) | Row::MenuGap => {}
                Row::MenuGroup(group, count, _) => menu_ui::group_row(ink, *group, *count, inner, &t, &p),
                Row::Menu(e) => {
                    menu_row(mem, ink, e, r, inner, &t, &p);
                    switch(i, inner, r, Some(e.on));
                }
                Row::Detail(d) => paint_detail(ink, mem, a, &t, d, r, inner, &p),
                Row::Optional(_, title, on) => {
                    ink.body(type_scale::BODY, title, RECT { right: inner.right - p(60), ..inner }, t.fg, DT_LEFT);
                    switch(i, inner, r, Some(*on));
                }
                Row::Toggle { label, .. } => {
                    let lr = switch_text(inner);
                    row_label(ink, label, hint, r, lr, t.fg, t.dim, &p);
                    if is_new { menu_ui::paint_new_chip(mem, ink, a, &t, r, inner.left, inner.right - p(control::SWITCH_SLOT), label, hint.is_some(), &p); }
                    switch(i, inner, r, value_switch(i, row));
                }
                Row::Switch(label, _, op) => {
                    let v = value_switch(i, row);
                    if v.is_none() && matches!(op, Op::Appearance(_)) {
                        unavailable(ink, label, inner, &t, &p);
                        continue;
                    }
                    let lr = switch_text(inner);
                    row_label(ink, label, hint, r, lr, if v.is_some() { t.fg } else { t.dim }, t.dim, &p);
                    if is_new { menu_ui::paint_new_chip(mem, ink, a, &t, r, inner.left, inner.right - p(control::SWITCH_SLOT), label, hint.is_some(), &p); }
                    switch(i, inner, r, v);
                }
                Row::Drive { label, value, free, total } => {
                    let (name, text, track) = storage::columns(inner, a.dpi);
                    ink.body(type_scale::BODY, label, name, t.fg, DT_LEFT);
                    let size = if text_width(mem, body, value) > text.right - text.left { type_scale::HELPER } else { type_scale::BODY };
                    ink.body(size, value, if *total == 0 { RECT { left: text.left, ..inner } } else { text }, t.dim, DT_RIGHT);
                    glass::with_canvas(mem, |g| storage::meter(g, track, &t, *free, *total));
                }
                Row::Info(label, value) => {
                    // the label keeps what it needs (up to half the row), the value gets the rest
                    let lw = text_width(mem, body, label).min((inner.right - inner.left) / 2);
                    ink.body(type_scale::BODY, label, RECT { right: inner.left + lw, ..inner }, t.fg, DT_LEFT);
                    ink.body(type_scale::BODY, value, RECT { left: inner.left + lw + p(16), ..inner }, t.dim, DT_RIGHT);
                }
                Row::State(label, value, tone) => {
                    let (color, check) = match tone {
                        Tone::Good => (sidebar::good(&t), true),
                        Tone::Todo => (if t.themed { t.warn } else { t.accent }, false),
                        Tone::Off => (t.dim, false),
                    };
                    let vr = inner.right - if check { p(22) } else { 0 };
                    // with a hint the value is short and the label a long title: the label gets the rest
                    let lr = match hint {
                        Some(_) => (vr - text_width(mem, body, value) - p(16)).max(inner.left),
                        None => inner.left + text_width(mem, body, label).min((inner.right - inner.left) / 2),
                    };
                    row_label(ink, label, hint, r, RECT { right: lr, ..inner }, t.fg, t.dim, &p);
                    ink.body(type_scale::BODY, value, RECT { left: lr + p(16), right: vr, ..inner }, color, DT_RIGHT);
                    if check {
                        ink.icon(glyph_size::CHECK, "\u{E73E}", inner, color, DT_RIGHT);
                    }
                }
                Row::Progress(label, pct) => {
                    let pct_s = format!("{pct}%");
                    let pw = text_width(mem, body, &pct_s);
                    let top_r = RECT { top: r.top + p(6), bottom: r.top + p(28), ..inner };
                    ink.body(type_scale::BODY, label, RECT { right: top_r.right - pw - p(12), ..top_r }, t.fg, DT_LEFT);
                    ink.body(type_scale::BODY, &pct_s, top_r, t.accent, DT_RIGHT);
                    let bar = RECT { left: inner.left, top: r.bottom - p(14), right: inner.right, bottom: r.bottom - p(8) };
                    let w = (bar.right - bar.left) * i32::from((*pct).min(100)) / 100;
                    glass::with_canvas(mem, |g| {
                        glass::fill_rounded_on(g, bar, t.fg, 0.14, rd(6));
                        glass::fill_rounded_on(g, RECT { right: bar.left + w, ..bar }, t.accent, 1.0, rd(6));
                    });
                }
                Row::Cycle(label, _, op) => {
                    let inactive = matches!(op, Op::Appearance(_)) && !listed(*op);
                    let chev = !inactive && !matches!(op, Op::Nop | Op::Hidden) && (listed(*op) || !matches!(op, Op::Topology));
                    let vr = RECT { right: inner.right - if chev { p(22) } else { 0 }, ..inner };
                    let gallery = matches!(op, Op::Gallery);
                    let open = if gallery { matches!(pg.rows.get(i + 1), Some(Row::Styles(0))) }
                        else { a.pick.as_ref().is_some_and(|pk| pk.row == i) };
                    let value = value_text(i, row);
                    let list = gallery || listed(*op);
                    if inactive && matches!(op, Op::Appearance(look::Appearance::Transparency | look::Appearance::Grain)) {
                        unavailable(ink, label, inner, &t, &p);
                        continue;
                    }
                    let hint = if matches!(op, Op::Appearance(look::Appearance::Theme)) && !inactive && !t.themed {
                        Some(look::effects_hint())
                    } else { hint };
                    let f = combo_rect(r, a.dpi);
                    let fw = if list { f.right - f.left } else { (text_width(mem, body, &value) + p(if chev { 24 } else { 4 })).min((inner.right - inner.left) * 3 / 5) };
                    let lr = RECT { right: (inner.right - fw - p(control::LABEL_GAP)).max(inner.left), ..inner };
                    row_label(ink, label, hint, r, lr, if inactive { t.dim } else if matches!(op, Op::Hidden) { t.accent } else { t.fg }, t.dim, &p);
                    if is_new {
                        let lim = if list { inner.right - fw - p(8) } else { vr.right - text_width(mem, body, &value) - p(8) };
                        menu_ui::paint_new_chip(mem, ink, a, &t, r, inner.left, lim, label, hint.is_some(), &p);
                    }
                    if list {
                        glass::with_canvas(mem, |g| glass::combo(g, f, &t, a.dpi));
                    }
                    let vr = if list { RECT { left: f.left + p(control::TEXT_PAD), right: f.right - p(control::ICON_SLOT), ..f } } else { RECT { left: inner.right - fw, ..vr } };
                    ink.body(type_scale::BODY, &value, vr, if list { t.fg } else { t.dim }, if list { DT_LEFT } else { DT_RIGHT });
                    if chev {
                        // a list opens (chevron down, up while open); other rows act on a click
                        let g = if !list { "\u{E76C}" } else if open { "\u{E70E}" } else { "\u{E70D}" };
                        let arrow = if list { RECT { left: f.right - p(control::ICON_SLOT), ..f } } else { inner };
                        ink.icon(glyph_size::CHEVRON, g, arrow, if open { t.accent } else { t.dim }, if list { DT_CENTER } else { DT_RIGHT });
                    }
                }
                Row::Adapter(ad, open) => {
                    let lit = ad.up && ad.internet != Some(false);
                    let glyph = if ad.wifi { "\u{E701}" } else { "\u{E839}" };
                    let (slot, label) = icon_label(inner, &p);
                    ink.icon(glyph_size::NAV, glyph, slot, if lit { t.accent } else { t.dim }, DT_CENTER);
                    let st = ad.status(); let sw = text_width(mem, small, &st);
                    let right = inner.right - p(22) - sw - p(18);
                    row_label(ink, &ad.name, Some(&ad.summary()), r, RECT { right, ..label }, t.fg, t.dim, &p);
                    let sr = RECT { right: inner.right - p(22), ..inner };
                    let status = if ad.up && ad.internet == Some(true) { t.online.unwrap_or(t.dim) } else { t.dim };
                    ink.body(type_scale::CAPTION, &st, sr, status, DT_RIGHT);
                    let dot = p(7);
                    let (dx, cy) = (sr.right - sw - p(8) - dot, (r.top + r.bottom) / 2);
                    let dc = match (ad.up, ad.internet) {
                        (false, _) => t.off,
                        (_, Some(true)) => t.online.unwrap_or(t.good),
                        (_, Some(false)) => t.warn,
                        _ => t.accent,
                    };
                    shape(mem, RECT { left: dx, top: cy - dot / 2, right: dx + dot, bottom: cy - dot / 2 + dot }, dc, rd(dot));
                    ink.icon(glyph_size::CHECK, if *open { "\u{E70D}" } else { "\u{E76C}" }, inner, t.dim, DT_RIGHT);
                }
                Row::Wifi(nw, note) => {
                    let connected = t.online.unwrap_or(t.accent);
                    let busy = a.connecting.as_ref().is_some_and(|c| c.0 == nw.ssid);
                    // signal: four rising bars, the lit ones in the text colour (accent when connected)
                    let (slot, label) = icon_label(inner, &p);
                    let (gap, bh) = (p(2), p(14));
                    let by = (r.top + r.bottom + bh) / 2;
                    let span = slot.right - slot.left + gap;
                    for k in 0..4 {
                        let h = bh * (k + 1) / 4;
                        let lit = (k as u32) < bars(nw.quality);
                        let c = if !lit { t.off } else if nw.connected { connected } else { t.fg };
                        let x = slot.left + k * span / 4;
                        let right = slot.left + (k + 1) * span / 4 - gap;
                        shape(mem, RECT { left: x, top: by - h, right, bottom: by }, c, rd(2));
                    }
                    ink.body(type_scale::BODY, &nw.ssid, RECT { left: label.left, top: r.top + p(control::HINT_INSET), right: inner.right - p(52), bottom: r.top + p(control::LABEL_BOTTOM) }, t.fg, DT_LEFT);
                    let sub = if busy { tr!("rust_settings.connecting").into() } else { note.clone() };
                    ink.body(type_scale::CAPTION, &sub, RECT { left: label.left, top: r.top + p(control::HINT_TOP), right: inner.right - p(52), bottom: r.bottom - p(control::HINT_INSET) }, if busy { t.accent } else if nw.connected { connected } else { t.dim }, DT_LEFT);
                    if nw.connected {
                        ink.icon(glyph_size::CHECK, "\u{E73E}", inner, connected, DT_RIGHT);
                    } else if nw.sec.is_none_or(|s| s.needs_key()) && nw.profile.is_none() {
                        ink.icon(glyph_size::CHECK, "\u{E72E}", inner, t.dim, DT_RIGHT);
                    }
                }
                Row::Item(label, value, cmd) => paint_item(mem, ink, a, &t, r, inner, hint, is_new, label, value, cmd, &p),
                Row::Preview(k) => {
                    let top = r.top - p(ROW_H * *k as i32);
                    let (h, mid) = (p(ROW_H * 4 - 20), (r.left + r.right) / 2);
                    let w = (h * GetSystemMetrics(SM_CXSCREEN) / GetSystemMetrics(SM_CYSCREEN).max(1)).min(r.right - r.left - p(32));
                    let sv = SaveDC(mem);
                    IntersectClipRect(mem, r.left, r.top, r.right, r.bottom);
                    let (path, mtime) = preview.get_or_insert_with(|| {
                        backdrop::shown(playing.get_or_insert_with(winrust_common::live_wallpaper::Live::load))
                    });
                    preview_picture(mem, RECT { left: mid - w / 2, top: top + p(10), right: mid - w / 2 + w, bottom: top + p(10) + h }, rd(12), (path.as_deref(), *mtime));
                    RestoreDC(mem, sv);
                }
                Row::PowerOrder => topbar_opts::position_ui::paint_power_order(mem, ink, r, &t, a.dpi),
                Row::BarMenuItem(ci, sep, first) => topbar_opts::barmenu_ui::paint_row(mem, ink, r, *ci, *sep, *first, &t, a.dpi),
                Row::CtxMenuItem(_, sep, first, label, custom) => menu::custom_ui::paint_row(mem, ink, r, label, *sep, *first, *custom, &t, a.dpi),
                Row::CtxMenuMore => menu::custom_ui::paint_more_row(mem, ink, r, inner, &t, &p),
                Row::BarPreview(_, k) | Row::BarPosition(k) => {
                    let (top, sv, whole) = (r.top - p(ROW_H * *k as i32), SaveDC(mem), ink.clip);
                    IntersectClipRect(mem, r.left, r.top, r.right, r.bottom);
                    ink.clip = RECT { left: r.left, top: r.top.max(whole.top), right: r.right, bottom: r.bottom.min(whole.bottom) };
                    let pr = RECT { left: r.left, top, right: r.right, bottom: top + p(ROW_H * 2) };
                    if let Row::BarPreview(kind, _) = row { topbar_opts::preview::paint(mem, ink, pr, *kind, &t, a.dpi); } else { topbar_opts::position_ui::paint_position(mem, ink, pr, &t, a.dpi); }
                    (ink.clip, _) = (whole, RestoreDC(mem, sv));
                }
                Row::Walls(line, half) => walls_row(mem, a, &t, ink, r, line, *half, &mut playing),
                Row::Styles(k) | Row::Swatches(k) => {
                    // drawn whole in each of its two rows, clipped to it
                    let top = r.top - p(ROW_H * (*k % 2) as i32);
                    let sv = SaveDC(mem);
                    IntersectClipRect(mem, r.left, r.top, r.right, r.bottom);
                    let whole = ink.clip;
                    ink.clip = RECT { left: r.left, top: r.top.max(whole.top), right: r.right, bottom: r.bottom.min(whole.bottom) };
                    if matches!(row, Row::Swatches(_)) {
                        look::swatches(mem, ink, RECT { top, ..r }, &t, a.dpi);
                    } else {
                        let w = (r.right - r.left) / look::GALLERY_COLS as i32;
                        for c in 0..look::GALLERY_COLS {
                            let x = r.left + w * c as i32;
                            look::card(mem, ink, RECT { left: x, top, right: x + w, bottom: top + p(ROW_H * 2) }, *k as usize / 2 * look::GALLERY_COLS + c, &t, a.dpi);
                        }
                    }
                    ink.clip = whole;
                    RestoreDC(mem, sv);
                }
                Row::Arrange(k) => {
                    // the whole picture is drawn in every slot, clipped to it: scrolling shows the right part of it
                    let top = r.top - p(ROW_H * *k as i32);
                    let bx = arr_bounds(r.left, r.right, top, a.dpi);
                    let sv = SaveDC(mem);
                    IntersectClipRect(mem, r.left, r.top, r.right, r.bottom);
                    let whole = ink.clip;
                    ink.clip = RECT { left: r.left, top: r.top.max(whole.top), right: r.right, bottom: r.bottom.min(whole.bottom) };
                    let map = arr_map(&a.layout, bx);
                    let sel = display::selected_index();
                    for (j, m) in a.layout.iter().enumerate() {
                        let (x, y) = match &a.arr {
                            Some(d) if d.idx == j => d.cur,
                            _ => (m.x, m.y),
                        };
                        let (x0, y0) = map.dev(x, y);
                        let (x1, y1) = map.dev(x + m.w, y + m.h);
                        let mr = RECT { left: x0, top: y0, right: x1, bottom: y1 };
                        let dragging = a.arr.as_ref().is_some_and(|d| d.idx == j);
                        shape(mem, mr, if j == sel { t.accent } else { t.off }, rd(6));
                        shape(mem, inset(mr, p(2)), if j == sel { mix(t.accent, t.bg, if dragging { 0.0 } else { 0.25 }) } else { mix(t.card, t.fg, 0.1) }, rd(5));
                        ink.bold(type_scale::PAGE, &(j + 1).to_string(), mr, if j == sel { t.on_accent } else { t.fg }, DT_CENTER);
                        if m.primary {
                            shape(mem, RECT { left: x0 + (x1 - x0) / 2 - p(14), top: y1 - p(10), right: x0 + (x1 - x0) / 2 + p(14), bottom: y1 - p(6) }, if j == sel { t.on_accent } else { t.dim }, rd(4));
                        }
                    }
                    ink.clip = whole;
                    RestoreDC(mem, sv);
                }
                Row::Slider(label, dial, icon) => paint_slider(mem, ink, &t, cw, a, inner, i, row, label, *dial, icon),
            }
        }
        if let Some((r, sep, first_item, label, custom, flash)) = top_ctx {
            glass::with_canvas(mem, |g| {
                glass::fill_rounded_on(g, inset(r, p(3)), t.card, 0.94 * flash, rd(18));
                glass::fill_rounded_on(g, inset(r, p(3)), t.accent, 0.14 * flash, rd(18));
                glass::fill_rounded_on(g, RECT { left: r.left + p(6), top: r.top + p(12), right: r.left + p(9), bottom: r.bottom - p(12) }, t.accent, flash, rd(3));
            });
            menu::custom_ui::paint_row(mem, ink, r, label, sep, first_item, custom, &t, a.dpi);
        }
    }
}
