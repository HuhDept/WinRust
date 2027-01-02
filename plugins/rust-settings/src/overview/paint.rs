//! Painting the sections of System overview.

use super::state::Disp;
use super::*;
use std::sync::Arc;

pub(crate) fn connected_text() -> &'static str {
    tr!("rust_settings.connected")
}

pub(crate) fn title() -> &'static str {
    tr!("rust_settings.system_overview")
}

pub(crate) fn subtitle() -> String {
    DISP.with_borrow(|d| d.name.clone())
}

/// "C: 338 of 476 GB used": how much of the drive is used, in one unit.
fn disk_text(letter: char, free: u64, total: u64) -> String {
    let gb = |b: u64| (b as f64 / (1u64 << 30) as f64).round() as u64;
    format!("{letter}: {}", drive_used_text(&gb(total.saturating_sub(free)).to_string(), &format!("{} GB", gb(total))))
}

fn control_label<'a>(rows: &'a [Row], want: &dyn Fn(&Row) -> bool) -> &'a str {
    rows.iter().map(|r| match r { Row::Hint(row, _) => row.as_ref(), _ => r })
        .find(|r| want(r)).and_then(find::label).unwrap_or_default()
}

pub(crate) unsafe fn paint(mem: HDC, a: &App, t: &Theme, cw: i32, ch: i32, scroll: i32, ink: &mut Ink) {
    let p = |v: i32| v * a.dpi / 96;
    let rd = |v: i32| if t.square { 0 } else { p(v) };
    let lay = geometry(cw, a.dpi);
    let (snap, d) = (SNAP.with_borrow(Arc::clone), DISP.with_borrow(Disp::clone));
    let (level, bt, wu) = (bright::level(), bt::state(), wu::state());
    let lit_k = fx::FX.with_borrow_mut(|f| f.row_hover(a.hover));
    let night = d.night.map(|on| fx::FX.with_borrow_mut(|f| f.knob(usize::MAX, on)));
    let on = |r: &RECT| place(r, cw, a.dpi, scroll);
    let visible = |r: &RECT| r.bottom > p(HEAD) && r.top < ch;
    let label = |page: usize, want: &dyn Fn(&Row) -> bool| control_label(&a.pages[page].rows, want);
    let above = |r: RECT, dy: i32| RECT { top: r.top - p(dy), bottom: r.top - p(dy) + p(20), ..r };
    let icon = mix(t.fg, t.accent, 0.35);
    unsafe {
        glass::with_canvas(mem, |g| {
            for c in lay.cards.iter().map(on).filter(visible) {
                glass::fill_rounded_on(g, c, t.group(), 1.0, rd(diameter::OVERVIEW));
            }
            for (i, (part, r)) in lay.parts.iter().enumerate() {
                let r = on(r);
                if !visible(&r) {
                    continue;
                }
                let bounds = layout::hit_rect(*part, r, a.dpi);
                let lit = if a.hover == Some(i) { lit_k } else { 0.0 };
                let open = a.pick.as_ref().is_some_and(|pk| pk.row == i);
                let box_text = RECT { left: r.left + p(control::TEXT_PAD), right: r.right - p(control::TEXT_PAD), ..r };
                let row = above(r, 20);
                match *part {
                    Part::Title(page) => {
                        let name = match page {
                            NET_PAGE => tr!("rust_settings.network_devices"),
                            _ => &a.pages[page].title,
                        };
                        let (slot, label) = icon_label(r, &p);
                        ink.icon(glyph_size::NAV, ICONS[page].0, slot, icon, DT_CENTER);
                        ink.bold(type_scale::BODY, name, RECT { right: r.right - p(20), ..label }, t.fg, DT_LEFT);
                        ink.icon(glyph_size::SMALL, "\u{E76C}", r, mix(t.dim, t.accent, lit), DT_RIGHT);
                    }
                    Part::Bright => {
                        glass::slider(g, r.left, r.right, (r.top + r.bottom) / 2, level, t, a.dpi, a.hover == Some(i), a.drag.as_ref().is_some_and(|d| d.dial == Dial::Bright));
                        ink.body(type_scale::COMPACT, brightness_text(), row, mix(t.dim, t.fg, 0.6), DT_LEFT);
                        ink.bold(type_scale::COMPACT, &percent_text(level), row, t.fg, DT_RIGHT);
                    }
                    Part::Vol => {
                        glass::slider(g, r.left, r.right, (r.top + r.bottom) / 2, snap.volume, t, a.dpi, a.hover == Some(i), a.drag.as_ref().is_some_and(|d| d.dial == Dial::Sound(audio::Src::Out)));
                        ink.body(type_scale::COMPACT, label(1, &|r| matches!(r, Row::Slider(_, Dial::Sound(audio::Src::Out), ..))), row, mix(t.dim, t.fg, 0.6), DT_LEFT);
                        ink.bold(type_scale::COMPACT, &percent_text(snap.volume), row, t.fg, DT_RIGHT);
                    }
                    Part::Scale | Part::Out => {
                        glass::combo(g, r, t, a.dpi);
                        let (value, name) = if *part == Part::Out {
                            (snap.out.as_str(), label(1, &|r| matches!(r, Row::Cycle(_, _, Op::OutDev))))
                        } else {
                            (d.scale.as_str(), label(0, &|r| matches!(r, Row::Cycle(_, _, Op::Scale))))
                        };
                        ink.body(type_scale::COMPACT, value, RECT { right: r.right - p(control::ICON_SLOT), ..box_text }, t.fg, DT_LEFT);
                        ink.icon(glyph_size::CHEVRON, if open { "\u{E70E}" } else { "\u{E70D}" }, RECT { left: r.right - p(control::ICON_SLOT), ..r }, if open { t.accent } else { t.dim }, DT_CENTER);
                        let name_at = if *part == Part::Out { above(r, 24) } else { RECT { left: 2 * r.left - r.right, right: r.left - p(8), ..r } };
                        ink.body(type_scale::COMPACT, name, name_at, mix(t.dim, t.fg, 0.6), DT_LEFT);
                    }
                    Part::Hz(k) => {
                        let hz = d.rates[d.segs[k]];
                        if k == 0 {
                            let band = RECT { right: r.left + p(lay.cards[lay.display_card].right - lay.cards[lay.display_card].left - 2 * PAD), ..r };
                            glass::fill_rounded_on(g, band, t.segment_track(), 1.0, rd(12));
                            ink.body(type_scale::COMPACT, label(0, &|r| matches!(r, Row::Cycle(_, _, Op::Hz))), above(band, 24), mix(t.dim, t.fg, 0.6), DT_LEFT);

                        }
                        let cur = d.cur.is_some_and(|c| c.hz == hz);
                        let cell = inset(r, p(3));
                        if cur {
                            glass::fill_rounded_on(g, cell, t.accent, 1.0, rd(8));
                        } else {
                            glass::fill_rounded_on(g, cell, t.fg, 0.07 * lit, rd(13));
                        }
                        let s = format!("{hz} Hz");
                        if cur { ink.bold(type_scale::COMPACT, &s, r, t.on_accent, DT_CENTER) } else { ink.body(type_scale::COMPACT, &s, r, mix(t.dim, t.fg, 0.4), DT_CENTER) }
                    }
                    Part::Night => {
                        ink.body(type_scale::COMPACT, label(0, &|r| matches!(r, Row::Switch(_, _, Op::Night))), RECT { right: r.right - p(56), ..r }, t.fg, DT_LEFT);
                        glass::switch(g, r.right, (r.top + r.bottom) / 2, night, t, a.dpi, true);
                        glass::fill_rounded_on(g, RECT { top: r.bottom + p(8), bottom: r.bottom + p(8) + 1, ..r }, t.fg, 0.12, 0);
                    }
                    Part::Res => {
                        let f = RECT { left: (r.left + r.right) / 2, top: r.top + p(2), bottom: r.bottom - p(2), ..r };
                        glass::combo(g, f, t, a.dpi);
                        let name = label(0, &|r| matches!(r, Row::Cycle(_, _, Op::Res)));
                        let best = d.cur.is_some_and(|c| d.best == Some((c.w, c.h)));
                        let lr = RECT { right: f.left - p(8), ..r };
                        ink.body(type_scale::COMPACT, name, if best { RECT { bottom: r.top + p(18), ..lr } } else { lr }, t.fg, DT_LEFT);
                        if best {
                            let note = tr!("rust_settings.recommended");
                            ink.body(type_scale::CAPTION, note.trim_matches([' ', '(', ')', '（', '）']), RECT { top: r.top + p(18), ..lr }, t.dim, DT_LEFT);
                        }
                        let text = d.cur.map_or("—".into(), |c| format!("{} × {}", c.w, c.h));
                        ink.body(type_scale::COMPACT, &text, RECT { left: f.left + p(control::TEXT_PAD), right: r.right - p(control::ICON_SLOT), ..f }, t.fg, DT_LEFT);
                        ink.icon(glyph_size::CHEVRON, if open { "\u{E70E}" } else { "\u{E70D}" }, RECT { left: r.right - p(control::ICON_SLOT), ..r }, if open { t.accent } else { t.dim }, DT_CENTER);
                    }
                    Part::Disk => {
                        glass::fill_rounded_on(g, bounds, t.fg, 0.06 * lit, rd(8));
                        if let Some((letter, free, total)) = snap.disk.filter(|d| d.2 > 0) {
                            let track = RECT { top: r.bottom - p(capacity::HEIGHT), ..r };
                            draw::storage::meter(g, track, t, free, total);
                            ink.body(type_scale::CAPTION, &disk_text(letter, free, total), RECT { bottom: r.bottom - p(6), ..r }, t.fg, DT_LEFT);
                        }
                    }
                    Part::Power => {
                        glass::fill_rounded_on(g, bounds, t.fg, 0.06 * lit, rd(8));
                        ink.body(type_scale::DETAIL, &snap.power, r, t.fg, DT_RIGHT);
                    }
                    Part::Net | Part::Bt | Part::Update => {
                        let (glyph, text, color, current) = match *part {
                            Part::Net => {
                                let (glyph, text, color) = status::network(snap.net.as_ref(), t);
                                (glyph, text, color, false)
                            }
                            Part::Bt => {
                                let (glyph, text, color) = status::bluetooth(&bt, t);
                                (glyph, text, color.unwrap_or(icon), false)
                            }
                            _ => {
                                let (glyph, text, current) = status::update(&wu, snap.checked.as_deref());
                                (glyph, text, if current { sidebar::good(t) } else { icon }, current)
                            }
                        };
                        let px = (type_scale::COMPACT.px() * a.dpi as f32 / 96.0).round() as i32;
                        let width = winrust_common::dwrite::measure_line(&text, winrust_common::style::ui_face(), type_scale::REGULAR, px, r.bottom - r.top)
                            .map_or_else(|| text_width(mem, a.fonts[0], &text), |(width, _)| width);
                        let (bg, slot, label) = layout::status_row(r, bounds, a.dpi, width);
                        glass::fill_rounded_on(g, bg, t.fg, 0.06 * lit, rd(8));
                        ink.icon(glyph_size::ACTION, glyph, slot, color, DT_CENTER);
                        ink.body(type_scale::COMPACT, &text, label, if current && t.themed { t.good } else { t.fg }, DT_LEFT);
                    }
                    Part::Check => {
                        let s = tr!("rust_settings.check_now");
                        let r = RECT { left: (r.right - p(32) - text_width(mem, a.fonts[0], s)).max(r.left), ..r };
                        glass::field(g, r, t, rd(diameter::CONTROL), lit);
                        ink.body(type_scale::COMPACT, s, r, if wu.busy.is_some() { t.dim } else { t.fg }, DT_CENTER);
                    }
                    Part::Tile(k) => {
                        let page = TILES[k];
                        glass::fill_rounded_on(g, bounds, t.fg, 0.06 * lit, rd(8));
                        let (sub, ok) = match page {
                            SECURITY_PAGE if t.themed && snap.secure.is_none() => (Some(tr!("rust_settings.unknown").into()), None),
                            SECURITY_PAGE => (snap.secure.map(|ok| if ok { tr!("rust_settings.system_protected") } else { tr!("rust_settings.needs_attention") }.to_string()), snap.secure),
                            SHORTCUTS_PAGE if snap.shortcuts > 0 => (Some(trf!("rust_settings.active", snap.shortcuts)), None),
                            _ => (None, None),
                        };
                        let color = match ok {
                            Some(true) => sidebar::good(t),
                            Some(false) => t.warn,
                            None => icon,
                        };
                        let glyph = match (t.themed, ok) {
                            (true, Some(true)) => "\u{E73E}",
                            (true, Some(false)) => "\u{E7BA}",
                            _ => ICONS[page].0,
                        };
                        let (slot, mut tr) = icon_label(r, &p);
                        ink.icon(glyph_size::NAV, glyph, slot, color, DT_CENTER);
                        tr.right -= p(space::SMALL);
                        if page == SHORTCUTS_PAGE {
                            let slot = RECT { left: tr.right - p(space::GROUP), ..tr };
                            ink.icon(glyph_size::ACTION, tokens::nav::EXTERNAL, slot, t.dim, DT_CENTER);
                            tr.right = slot.left - p(space::SMALL);
                        }
                        if let Some(sub) = sub {
                            ink.body(type_scale::COMPACT, &a.pages[page].title, RECT { top: r.top + p(6), bottom: r.top + p(26), ..tr }, t.fg, DT_LEFT);
                            let sr = RECT { top: r.top + p(24), bottom: r.top + p(42), ..tr };
                            if t.themed && ok.is_some() {
                                ink.bold(type_scale::CAPTION, &sub, sr, color, DT_LEFT);
                            } else {
                                ink.body(type_scale::CAPTION, &sub, sr, t.dim, DT_LEFT);
                            }
                        } else {
                            let title = &a.pages[page].title;
                            let wraps = text_width(mem, a.fonts[0], title) > tr.right - tr.left;
                            ink.body(type_scale::COMPACT, title, if wraps { RECT { top: tr.top + p(6), ..tr } } else { tr }, t.fg, if wraps { DT_LEFT | DT_WORDBREAK } else { DT_LEFT });
                        }
                    }
                    Part::DismissNew => {
                        let s = whats_new::dismiss_label();
                        let btn = RECT { left: (r.right - p(24) - text_width(mem, a.fonts[0], s)).max(r.left), ..r };
                        glass::field(g, btn, t, rd(14), lit);
                        ink.body(type_scale::HELPER, s, btn, if lit > 0.0 { t.fg } else { t.dim }, DT_CENTER);
                    }
                    Part::NewItem(k) => {
                        if let Some(entry) = whats_new::active_entry(k) {
                            glass::fill_rounded_on(g, bounds, t.fg, 0.06 * lit, rd(8));
                            let (slot, label) = icon_label(r, &p);
                            ink.icon(glyph_size::BUTTON, ICONS[entry.page].0, slot, icon, DT_CENTER);
                            let chip = whats_new::new_chip_label();
                            let cw_chip = (text_width(mem, a.fonts[3], chip) + p(14)).min(p(72));
                            let chip_r = RECT { left: r.right - p(24) - cw_chip, top: r.top + p(9), right: r.right - p(24), bottom: r.bottom - p(9) };
                            let title_r = RECT { right: (chip_r.left - p(space::COMPACT)).max(label.left), ..label };
                            ink.body(type_scale::DETAIL, whats_new::entry_title(entry.target), title_r, t.fg, DT_LEFT);
                            if chip_r.left > label.left + p(space::PANEL) {
                                glass::fill_rounded_on(g, chip_r, t.accent, if t.light { 0.16 } else { 0.24 }, rd(diameter::CONTROL));
                                ink.bold(type_scale::BADGE, chip, chip_r, t.accent, DT_CENTER);
                            }
                            ink.icon(glyph_size::SMALL, "\u{E76C}", RECT { right: r.right - p(10), ..r }, mix(t.dim, t.accent, lit), DT_RIGHT);
                        }
                    }
                }
            }
            if let Some(c) = lay.new_card.as_ref().map(on).filter(visible) {
                let dw = p(128).min((c.right - c.left - p(2 * PAD)) / 3).max(p(48));
                let hr = RECT { left: c.left + p(PAD), top: c.top + p(8), right: c.right - p(PAD) - dw, bottom: c.top + p(36) };
                let (slot, label) = icon_label(hr, &p);
                ink.icon(glyph_size::BUTTON, "\u{E734}", slot, t.accent, DT_CENTER);
                ink.bold(type_scale::BODY, &whats_new::card_title(), label, t.fg, DT_LEFT);
            }
            if let Some(c) = lay.cards.last().map(on).filter(visible) {
                ink.bold(type_scale::BODY, tr!("rust_settings.security_settings"), RECT { left: c.left + p(PAD), top: c.top + p(8), right: c.right - p(PAD), bottom: c.top + p(36) }, t.fg, DT_LEFT);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_rate_and_night_light_have_names_even_when_the_page_adds_hints() {
        let rows = [
            Row::Hint(Box::new(Row::Cycle("rate".into(), String::new, Op::Hz)), "hint".into()),
            Row::Hint(Box::new(Row::Switch("light".into(), || Some(false), Op::Night)), "hint".into()),
        ];
        assert_eq!(control_label(&rows, &|r| matches!(r, Row::Cycle(_, _, Op::Hz))), "rate");
        assert_eq!(control_label(&rows, &|r| matches!(r, Row::Switch(_, _, Op::Night))), "light");
    }

    #[test]
    fn disk_text_includes_drive_letter_and_used_of_total() {
        assert_eq!(disk_text('C', 190 << 30, 1862 << 30), format!("C: {}", drive_used_text("1672", "1862 GB")));
        assert_eq!(disk_text('D', 600 << 30, 500 << 30), format!("D: {}", drive_used_text("0", "500 GB")));
    }
}
