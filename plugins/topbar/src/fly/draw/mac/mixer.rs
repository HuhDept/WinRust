//! The volume mixer on glass, out of the parts of the Control Center.

use super::*;
use crate::fly::mixer::{
    APPS_CARD_TOP, APPS_LABEL_TOP, MIXER_APPS, MIXER_DRAG_ID, app_row_y, current_metrics, icon_for, scrollbar_thumb, shown_scroll, sound_settings_label, title,
};
use crate::mac::{draw_icon_temp, glass_card, hair};
use crate::status::themes::{control, speaker_level};

/// An app's slider and button among the panel's `drops`, apart from the main volume's.
fn drop_id(app: u64) -> i32 { 1000 + (app & 0x3FFF_FFFF) as i32 }

pub(in crate::fly::draw) unsafe fn mac_mixer(dc: HDC, w: i32, hot: &dyn Fn(Act) -> bool, [f_txt, f_small, f_glyph, f_title, f_semi, f_gs]: [HFONT; 6]) {
    let rs = rects(Kind::Mixer);
    let at = |a: Act| rs.iter().find(|x| x.1 == a).map(|x| x.0);
    let soft = mix(pal().text, pal().dim, 0.45);
    let percent = |rc: RECT, pct: i32| {
        SelectObject(dc, f_semi);
        text(dc, &format!("{pct}%"), RECT { left: rc.right - sc(SL_PCT_W), right: rc.right - sc(4), ..rc }, pal().text, DT_RIGHT);
    };

    let badge = r(16, 12, 50, 46);
    glass_card(dc, badge, 0.0, sc(17));
    SelectObject(dc, f_glyph);
    control(dc, if winrust_common::style::icon_face() == "Segoe Fluent Icons" { "\u{F4C3}" } else { "\u{E9E9}" }, badge, pal().accent, DT_CENTER);
    let back = at(Act::MixerBack);
    SelectObject(dc, f_title);
    text(dc, title(), r(60, 12, if back.is_some() { w - 52 } else { w - 16 }, 46), pal().text, DT_LEFT);
    if let Some(rc) = back {
        drops::button(dc, 101, rc, false, hot(Act::MixerBack));
        SelectObject(dc, f_glyph);
        control(dc, "\u{E72B}", rc, icon_ink(), DT_CENTER);
    }

    // where the sound goes, and how loud all of it is
    if let Some(row) = at(Act::MixerOutputs) {
        glass_card(dc, row, hot(Act::MixerOutputs) as i32 as f32, (row.bottom - row.top) / 2);
        SelectObject(dc, f_gs);
        control(dc, "\u{E7F5}", RECT { right: row.left + sc(38), ..row }, soft, DT_CENTER);
        control(dc, "\u{E76C}", RECT { left: row.right - sc(32), ..row }, soft, DT_CENTER);
        SelectObject(dc, f_small);
        crate::OUTPUT_NAME.with_borrow(|name| {
            let label = if name.is_empty() { output_title() } else { name.as_str() };
            text(dc, label, RECT { left: row.left + sc(38), right: row.right - sc(32), ..row }, pal().text, DT_LEFT | DT_END_ELLIPSIS);
        });
    }
    let (vol, muted) = VOL.get();
    if let Some(rc) = at(Act::Mute) {
        let b = round(rc);
        drops::button(dc, 100, b, false, hot(Act::Mute));
        SelectObject(dc, f_glyph);
        control(dc, if muted || vol <= 0 { "\u{E74F}" } else { "\u{E767}" }, b, if muted { BAD } else { icon_ink() }, DT_CENTER);
    }
    if let Some(rc) = at(Act::VolSlide) {
        let pct = crate::slider::shown_volume((vol, muted));
        drops::slider(dc, 1, slider_capsule(Kind::Mixer, rc), pct as f32 / 100.0, DRAG.get() == 1);
        percent(rc, pct);
    }

    let m = current_metrics();
    if m.apps_h > 0 {
        SelectObject(dc, f_small);
        text(dc, apps_label(), r(20, APPS_LABEL_TOP, w - 20, APPS_LABEL_TOP + 20), pal().dim, DT_LEFT);
        let card = r(16, APPS_CARD_TOP, w - 16, APPS_CARD_TOP + m.apps_h);
        glass_card(dc, card, 0.0, sc(20));
        let scroll = shown_scroll(&m);
        MIXER_APPS.with_borrow(|apps| {
            if apps.is_empty() {
                SelectObject(dc, f_txt);
                text(dc, no_apps(), RECT { left: card.left + sc(16), right: card.right - sc(16), ..card }, pal().dim, DT_LEFT);
            }
            // whole rows only (`shown_scroll`): a drop is not cut off at the card's edge
            let rows = apps.iter().enumerate().map(|(i, app)| (app_row_y(i, scroll), app));
            for ((top, _), app) in rows.filter(|((t, b), _)| *t >= APPS_CARD_TOP && *b <= APPS_CARD_TOP + m.apps_h) {
                let (Some(mute), Some(line)) = (at(Act::AppMute(app.id)), at(Act::AppSlide(app.id))) else { continue };
                if top > APPS_CARD_TOP + 8 { fill(dc, r(30, top, w - 30, top + 1), hair(), 0); }
                let (icon, at) = (icon_for(&app.exe), r(30, top + 8, 46, top + 24));
                if icon.is_null() || !draw_icon_temp(dc, icon, at.left as f32, at.top as f32, sc(16) as f32) {
                    SelectObject(dc, f_gs);
                    text(dc, if app.id == 0 { "\u{E7F3}" } else { "\u{E767}" }, inset(at, -sc(2)), if app.id == 0 { pal().accent } else { soft }, DT_CENTER);
                }
                SelectObject(dc, f_semi);
                text(dc, &app.name, r(54, top + 6, w - 30, top + 26), pal().text, DT_LEFT | DT_END_ELLIPSIS);
                let b = round(mute);
                drops::button(dc, drop_id(app.id), b, false, hot(Act::AppMute(app.id)));
                SelectObject(dc, f_gs);
                speaker_level(dc, b, if app.muted { BAD } else { icon_ink() }, app.vol, app.muted);
                let pct = crate::slider::shown_volume((app.vol, app.muted));
                drops::slider(dc, drop_id(app.id), slider_capsule(Kind::Mixer, line), pct as f32 / 100.0, MIXER_DRAG_ID.get() == Some(app.id));
                percent(line, pct);
            }
        });
        if let Some((t, b)) = scrollbar_thumb(scroll, m.content_h, m.apps_h, APPS_CARD_TOP + 12, m.apps_h - 24) {
            crate::mac::wash(dc, r(w - 23, t, w - 20, b), 0.35, sc(2));
        }
    }

    if let Some(&(row, a)) = rs.iter().find(|(_, a)| matches!(a, Act::Settings(_))) {
        glass_card(dc, row, hot(a) as i32 as f32, (row.bottom - row.top) / 2);
        SelectObject(dc, f_txt);
        text(dc, sound_settings_label(), RECT { left: row.left + sc(16), right: row.right - sc(32), ..row }, pal().text, DT_LEFT);
        SelectObject(dc, f_gs);
        control(dc, "\u{E76C}", RECT { left: row.right - sc(32), ..row }, soft, DT_CENTER);
    }
}

/// The largest circle in the middle of a button's room, a little smaller than the room.
fn round(rc: RECT) -> RECT {
    let d = (rc.right - rc.left).min(rc.bottom - rc.top) - sc(4);
    let (x, y) = ((rc.left + rc.right - d) / 2, (rc.top + rc.bottom - d) / 2);
    RECT { left: x, top: y, right: x + d, bottom: y + d }
}
