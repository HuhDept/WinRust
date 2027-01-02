#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use crate::fly::mixer::{
    devices::{self, Change, Page}, hidden, labels, names, parts,
    MIXER_APPS, MIXER_BACK, MIXER_READY, MIXER_SCROLL, app_row_y, app_span, apps_card_top, clamp_scroll, current_metrics, first,
    icon_for, scrollbar_thumb, sound_settings_label, title,
};

#[allow(clippy::too_many_arguments)]
pub(in crate::fly::draw) unsafe fn paint_mixer(
    dc: HDC, k: Kind, w: i32,
    f_txt: HFONT, f_small: HFONT, f_glyph: HFONT,
    f_title: HFONT, f_semi: HFONT, f_gs: HFONT,
) {
    let glass = style().glass();
    let card = card();
    let over = OVER.get();
    let hot = |a: Act| over == Some(a);
    let g = |a: Act, rc: RECT, from: u32, to: u32, rad: i32| {
        if glass {
            if hot(a) {
                crate::mac::wash(dc, rc, 0.16, rad / 2);
            }
        } else {
            glow(dc, rc.top * 4096 + rc.left + 1_000_000, hot(a), rc, from, to, rad);
        }
    };
    let draw_card = |rc: RECT, rad: i32| {
        if glass {
            crate::mac::wash(dc, rc, 0.09, rad / 2);
        } else {
            panel(dc, rc, card, edge(card), rad);
        }
    };
    let line_col = if glass { crate::mac::hair() } else { mix(card, pal().text, 0.08) };
    let icon_dim = mix(pal().dim, pal().text, 0.5);

    // Header: accent-tinted icon tile on the left, centered title, and optional Back button on the right.
    let rs = rects(k);
    let badge = r(14, 12, 48, 46);
    if glass {
        crate::mac::wash(dc, badge, 0.14, sc(8));
    } else {
        fill(dc, badge, mix(pal().bg, pal().accent, 0.16), sc(10));
    }
    SelectObject(dc, f_glyph);
    let glyph = if winrust_common::style::icon_face() == "Segoe Fluent Icons" { "\u{F4C3}" } else { "\u{E9E9}" };
    crate::status::themes::control(dc, glyph, badge, pal().accent, DT_CENTER);
    let page = devices::PAGE.get();
    let has_back = MIXER_BACK.get() || page != Page::Apps;
    SelectObject(dc, f_title);
    let heading = r(60, 12, if has_back { w - 52 } else { w - 16 }, 46);
    if let Page::Route(id) = page {
        MIXER_APPS.with_borrow(|apps| {
            let name = apps.iter().find(|a| a.id == id).map_or("", |a| a.name.as_str());
            text(dc, &format!("{} · {name}", labels::output()), heading, pal().text, DT_LEFT | DT_END_ELLIPSIS);
        });
    } else {
        let name = if !parts::untabbed(page) { title() } else if page == Page::Input { labels::input() } else { labels::output() };
        text(dc, name, heading, pal().text, DT_LEFT | DT_END_ELLIPSIS);
    }
    if has_back {
        let back_rc = r(w - 46, 13, w - 14, 45);
        g(Act::MixerBack, back_rc, pal().bg, mix(pal().bg, pal().text, 0.08), sc(32));
        SelectObject(dc, f_glyph);
        text(dc, "\u{E72B}", back_rc, if hot(Act::MixerBack) { pal().text } else { icon_dim }, DT_CENTER);
    }

    // The card with the main volume and the outputs, and the one with the inputs.
    let at = parts::now();
    let (rows_h, volume_h, inputs_h) = (first::rows_h(&at.lists[0]), first::volume_h(&at.lists[0]), first::inputs_h(&at.lists[1]));
    if volume_h > 0 { draw_card(r(16, at.outputs, w - 16, at.outputs + volume_h), sc(20)); }
    if inputs_h > 0 { draw_card(r(16, at.inputs, w - 16, at.inputs + inputs_h), sc(20)); }
    for (dev, list, icon) in at.lists.iter().zip(["\u{E7F5}", "\u{E720}"]).flat_map(|(l, icon)| l.iter().map(move |d| (d, l, icon))) {
        let action = Act::MixerDevice(devices::key(dev));
        let Some(&(row, _)) = rs.iter().find(|(_, a)| *a == action) else { continue };
        g(action, row, card, mix(card, pal().text, 0.08), sc(12));
        SelectObject(dc, f_gs);
        let (symbol, ink) = if dev.default { ("\u{E73E}", pal().accent) } else { (icon, icon_dim) };
        crate::status::themes::control(dc, symbol, RECT { right: row.left + sc(30), ..row }, ink, DT_CENTER);
        SelectObject(dc, if dev.default { f_semi } else { f_txt });
        let ink = if hidden::is(dev) { pal().dim } else { pal().text };
        text(dc, names::in_list(dev, list), RECT { left: row.left + sc(32), right: row.right - sc(8), ..row }, ink, DT_LEFT | DT_END_ELLIPSIS);
    }
    if let Some(&(row, _)) = rs.iter().find(|(_, a)| *a == Act::MixerOutputs) {
        g(Act::MixerOutputs, row, card, mix(card, pal().text, 0.08), sc(12));
        SelectObject(dc, f_gs);
        crate::status::themes::control(dc, "\u{E7F5}", RECT { right: row.left + sc(30), ..row }, icon_dim, DT_CENTER);
        SelectObject(dc, f_txt);
        OUTPUT_NAME.with_borrow(|name| {
            let label = if name.is_empty() { output_title() } else { names::alone(name) };
            text(dc, label, RECT { left: row.left + sc(32), right: row.right - sc(30), ..row }, pal().text, DT_LEFT | DT_END_ELLIPSIS);
        });
        SelectObject(dc, f_gs);
        crate::status::themes::control(dc, "\u{E76C}", RECT { left: row.right - sc(30), ..row }, pal().dim, DT_CENTER);
    }
    if rows_h > 0 {
        let sep_y = at.outputs + 4 + rows_h + 1;
        fill(dc, r(26, sep_y, w - 26, sep_y + 1), line_col, 0);
    }

    let (vol, muted) = VOL.get();
    if let Some(&(mute_rc, _)) = rs.iter().find(|(_, a)| *a == Act::Mute) {
        g(Act::Mute, mute_rc, card, mix(card, pal().text, 0.08), sc(36));
        SelectObject(dc, f_glyph);
        let mg = if muted || vol <= 0 { "\u{E74F}" } else { "\u{E767}" };
        crate::status::themes::control(dc, mg, mute_rc, if muted { BAD } else { icon_dim }, DT_CENTER);
    }
    if let Some(&(vrc, _)) = rs.iter().find(|(_, a)| *a == Act::VolSlide) {
        let vpct = crate::slider::shown_volume((vol, muted));
        track(dc, vrc, vpct as f32 / 100.0);
        SelectObject(dc, f_semi);
        text(dc, &format!("{vpct}%"), RECT { left: vrc.right - sc(SL_PCT_W), right: vrc.right - sc(4), ..vrc }, pal().dim, DT_RIGHT);
    }

    let card_top = apps_card_top();
    // Apps section caption + card (omitted when a tiny work area leaves no room for the apps viewport).
    let m = current_metrics();
    let scroll = clamp_scroll(MIXER_SCROLL.get(), m.max_scroll);
    if m.apps_h > 0 {
        for &tab in &at.tabs {
            let label = match tab { Page::Output => labels::output(), Page::Input => labels::input(), _ => labels::apps() };
            let action = Act::MixerPage(tab);
            let Some(&(rc, _)) = rs.iter().find(|(_, a)| *a == action) else { continue };
            let selected = tab == page || (page.route() && tab == Page::Apps);
            if selected {
                if glass { crate::mac::wash(dc, rc, 0.16, sc(8)); }
                else { fill(dc, rc, mix(pal().bg, pal().accent, 0.14), sc(14)); }
                let middle = (rc.left + rc.right) / 2;
                fill(dc, RECT { left: middle - sc(12), right: middle + sc(12), top: rc.bottom - sc(3), bottom: rc.bottom }, pal().accent, sc(3));
            } else {
                g(action, rc, pal().bg, mix(pal().bg, pal().text, 0.07), sc(14));
            }
            SelectObject(dc, if selected { f_semi } else { f_txt });
            text(dc, label, rc, if selected { pal().text } else { icon_dim }, DT_CENTER | DT_END_ELLIPSIS);
        }

        let apps_card = r(16, card_top, w - 16, card_top + m.apps_h);
        draw_card(apps_card, sc(20));

        let ready = MIXER_READY.get();
        let pad_r = if m.max_scroll > 0 { 26 } else { 22 };
        let clip = inset(apps_card, sc(2));
        if clip.bottom > clip.top {
            winrust_common::dwrite::flush_text_frame();
            let saved = SaveDC(dc);
            IntersectClipRect(dc, clip.left, clip.top, clip.right, clip.bottom);

            if page != Page::Apps {
                paint_devices(dc, page, w - pad_r, scroll, card_top + m.apps_h, glass, [f_semi, f_small, f_glyph]);
            } else { MIXER_APPS.with_borrow(|apps| {
                if apps.is_empty() {
                    SelectObject(dc, f_txt);
                    let msg = if !ready {
                        tr!("topbar.loading")
                    } else {
                        tr!("topbar.no_apps_playing_sound")
                    };
                    text(dc, msg, RECT { left: apps_card.left + sc(16), right: apps_card.right - sc(16), ..apps_card }, pal().dim, DT_LEFT);
                    return;
                }
                let vp_top = card_top;
                let vp_bot = card_top + m.apps_h;
                for (i, app) in apps.iter().enumerate() {
                    let (rt, rb) = app_row_y(i, scroll);
                    if rb <= vp_top || rt >= vp_bot {
                        continue;
                    }
                    let on = |a: Act| hot(a);
                    let (mute, slide, route) = (Act::AppMute(app.id), Act::AppSlide(app.id), Act::MixerPage(Page::Route(app.id)));
                    // The icon mutes the app: under the pointer, and while the app is muted, it is a speaker.
                    let icon_rc = r(22, rt + 8, 56, rt + 42);
                    g(mute, icon_rc, card, mix(card, pal().text, 0.08), sc(34));
                    let (ic, side) = (icon_for(&app.exe), sc(24));
                    let (x, y) = ((icon_rc.left + icon_rc.right - side) / 2, (icon_rc.top + icon_rc.bottom - side) / 2);
                    if app.muted || on(mute) {
                        SelectObject(dc, f_glyph);
                        crate::status::themes::speaker_level(dc, icon_rc, if app.muted { BAD } else { icon_dim }, app.vol, app.muted);
                    } else if ic.is_null() {
                        SelectObject(dc, f_glyph);
                        text(dc, if app.id == 0 { "\u{E7F3}" } else { "\u{E767}" }, icon_rc, icon_dim, DT_CENTER);
                    } else if !glass || !crate::mac::draw_icon_temp(dc, ic, x as f32, y as f32, side as f32) {
                        DrawIconEx(dc, x, y, ic, side, side, 0, null_mut(), DI_NORMAL);
                    }

                    // The name and the volume, and under the pointer the way to the app's own output.
                    let slide_rc = r(58, rt + 25, w - pad_r, rb);
                    let span = app_span(slide_rc);
                    let pct = crate::slider::shown_volume((app.vol, app.muted));
                    let track = crate::slider::track_draw(span, pct as f32 / 100.0);
                    let line = RECT { left: track.left, right: track.right, ..r(0, rt + 4, 0, rt + 26) };
                    let routed = devices::routable(app) && [mute, slide, route].into_iter().any(on);
                    let ends = [sc(38), if routed { sc(78) } else { 0 }];
                    SelectObject(dc, f_small);
                    text(dc, &format!("{pct}%"), RECT { left: line.right - ends[0], ..line }, pal().dim, DT_RIGHT);
                    if routed {
                        let ink = if on(route) { pal().accent } else { pal().dim };
                        let end = line.right - ends[0] - sc(6);
                        text(dc, labels::output(), RECT { left: end - ends[1], right: end - sc(16), ..line }, ink, DT_RIGHT | DT_END_ELLIPSIS);
                        SelectObject(dc, f_gs);
                        crate::status::themes::control(dc, "\u{E76C}", RECT { left: end - sc(16), right: end, ..line }, ink, DT_CENTER);
                    }
                    SelectObject(dc, f_txt);
                    text(dc, &app.name, RECT { right: line.right - ends[0] - ends[1] - sc(8), ..line }, if app.muted { pal().dim } else { pal().text }, DT_LEFT | DT_END_ELLIPSIS);
                    slim_track(dc, slide_rc, span, pct as f32 / 100.0, if app.muted { pal().dim } else { pal().accent }, on(slide));
                }
            }); }

            winrust_common::dwrite::flush_text_frame();
            RestoreDC(dc, saved);
        }

        // Subtle scrollbar thumb when the app list overflows the card.
        if let Some((tt, tb)) = scrollbar_thumb(scroll, m.content_h, m.apps_h, card_top + 8, m.apps_h - 16) {
            let col = if glass { mix(pal().text, pal().dim, 0.5) } else { mix(card, pal().text, 0.25) };
            fill(dc, r(w - 22, tt, w - 19, tb), col, sc(3));
        }
    }

    // Footer link to Sound settings, matching Wi-Fi and Bluetooth flyouts.
    if let Some(&(lr, la)) = rs.iter().find(|(_, a)| matches!(a, Act::Settings(_))) {
        g(la, lr, pal().bg, mix(pal().bg, pal().text, 0.05), sc(10));
        SelectObject(dc, f_txt);
        let failed = devices::failed();
        let label = if failed { labels::error() } else if devices::busy() { "…" } else { sound_settings_label() };
        text(dc, label, RECT { left: lr.left + sc(8), right: lr.right - sc(34), ..lr }, if failed { BAD } else { pal().accent }, DT_LEFT | DT_END_ELLIPSIS);
        SelectObject(dc, f_gs);
        crate::status::themes::control(dc, "\u{E76C}", RECT { left: lr.right - sc(34), ..lr }, pal().dim, DT_CENTER);
    }
    paint_ctx(dc, [f_txt, f_gs], card, &g);
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_devices(dc: HDC, page: Page, right: i32, scroll: i32, bottom: i32, glass: bool,
    [name, small, glyph]: [HFONT; 3]) {
    use winrust_common::audio::EndpointState;
    let hot = OVER.get();
    let tint = |rc: RECT, active: bool, danger: bool| {
        if glass { crate::mac::wash(dc, rc, if active { 0.20 } else { 0.09 }, sc(8)); }
        else { fill(dc, rc, mix(card(), if danger { BAD } else { pal().accent }, if active { 0.20 } else { 0.09 }), sc(12)); }
    };
    let card_top = apps_card_top();
    devices::LIST.with_borrow(|s| {
        if s.rows.is_empty() {
            SelectObject(dc, small);
            let msg = if devices::failed() { labels::error() } else if MIXER_READY.get() { labels::empty() } else { "…" };
            text(dc, msg, r(30, card_top, right, bottom), pal().dim, DT_CENTER | DT_END_ELLIPSIS);
            return;
        }
        for (i, dev) in s.rows.iter().enumerate() {
            let (t, b) = app_row_y(i, scroll);
            if b <= card_top || t >= bottom { continue; }
            let id = devices::key(dev);
            let gone = hidden::is(dev);
            let action = Act::Endpoint(id, Change::Choose);
            let button = devices::toggle(dev).filter(|_| !page.route());
            let end = if button.is_some() { right - 96 } else { right };
            let active = dev.state == EndpointState::Active;
            if hot == Some(action) && active { tint(r(22, t + 3, end, b - 3), true, false); }
            SelectObject(dc, glyph);
            let symbol = if dev.default { "\u{E73E}" } else if page == Page::Input { "\u{E720}" } else { "\u{E7F5}" };
            crate::status::themes::control(dc, symbol, r(24, t, 50, b), if dev.default { pal().accent } else { pal().dim }, DT_CENTER);
            let status = match dev.state {
                _ if gone => labels::hidden(),
                EndpointState::Disabled => labels::disabled(),
                EndpointState::Unplugged => labels::unplugged(),
                EndpointState::Missing => labels::missing(),
                EndpointState::Active if page.route() => if dev.default { labels::selected() } else { "" },
                EndpointState::Active => if dev.default { labels::default() } else { labels::make_default() },
            };
            SelectObject(dc, name);
            let label = if status.is_empty() { r(54, t, end - 4, b) } else { r(54, t + 4, end - 4, t + 26) };
            text(dc, names::in_list(dev, &s.rows), label, if active { pal().text } else { pal().dim }, DT_LEFT | DT_END_ELLIPSIS);
            SelectObject(dc, small);
            text(dc, status, r(54, t + 25, end - 4, b - 5), if active { pal().accent } else { pal().dim }, DT_LEFT | DT_END_ELLIPSIS);
            if let Some(change) = button {
                let armed = devices::CONFIRM.get() == Some(id) && change == Change::Disable;
                let rc = r(right - 92, t + 10, right, b - 10);
                tint(rc, armed || hot == Some(Act::Endpoint(id, change)), armed);
                let label = match change {
                    _ if armed => labels::confirm(),
                    Change::Show => labels::show(),
                    Change::Enable => labels::enable(),
                    _ => labels::disable(),
                };
                text(dc, label, inset(rc, sc(3)), if armed { BAD } else { pal().text }, DT_CENTER | DT_END_ELLIPSIS);
            }
        }
    });
}
