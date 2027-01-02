#![allow(unsafe_op_in_unsafe_fn)]

use super::*;

mod weeks;

/// The scroll mark at the right edge of a list from `top`, `height` tall, that shows `rows` of `total` from the one at `first`.
unsafe fn scroll_mark(dc: HDC, w: i32, top: i32, height: i32, rows: usize, first: usize, total: usize) {
    let thumb = (height * rows as i32 / total as i32).max(12);
    let y = top + (height - thumb) * first as i32 / (total - rows) as i32;
    fill(dc, side_r(w, w - 10, y, w - 7, y + thumb), pal().dim, sc(2));
}

#[allow(clippy::too_many_arguments)]
pub(in crate::fly::draw) unsafe fn paint_cal(dc: HDC, w: i32, f_txt: HFONT, f_small: HFONT, f_glyph: HFONT, f_title: HFONT, f_big: HFONT, f_semi: HFONT, f_gs: HFONT, f_label: HFONT, f_tiny: HFONT) {
    let card = card();
    let over = OVER.get();
    let hot = |a: Act| over == Some(a);
    let g = |a: Act, rc: RECT, from: u32, to: u32, rad: i32| glow(dc, rc.top * 4096 + rc.left + 1_000_000, hot(a), rc, from, to, rad);
        let cm = cal_metrics();
        let cy = cm.clock_h;
        if cm.show_clock {
            let now = display_now();
            SelectObject(dc, f_big);
            text(dc, &cal_clock_time(&now), r(18, 10, w - 18, 48), pal().text, DT_LEFT);
            SelectObject(dc, f_small);
            text(dc, &cal_clock_date(&now), r(18, 48, w - 18, 68), pal().accent, DT_LEFT);
            fill(dc, r(16, CAL_CLOCK_H - 2, w - 16, CAL_CLOCK_H - 1), pal().line, 0);
        }
        let (y, m) = CAL.get();
        SelectObject(dc, f_title);
        let (start, end) = if cal_rtl() { (DT_RIGHT, DT_LEFT) } else { (DT_LEFT, DT_RIGHT) };
        // the month is laid out for CAL_W and zoomed by rm()/mz(): larger in the island's month alone
        text(dc, &month_title(y, m), head_rect(16, cy + 10, CAL_W - 100, cy + 42), pal().text, start);
        if let Some(tw) = lunar_ui()
            && let Some(lt) = lunar_today(y, m, tw) {
                SelectObject(dc, f_small);
                text(dc, &lt, head_rect(120, cy + 12, CAL_W - 88, cy + 42), pal().dim, end);
                SelectObject(dc, f_title);
            }
        SelectObject(dc, f_glyph);
        text(dc, "\u{E70E}", head_rect(CAL_W - 84, cy + 10, CAL_W - 52, cy + 42), icon_ink(), DT_CENTER);
        text(dc, "\u{E70D}", head_rect(CAL_W - 48, cy + 10, CAL_W - 16, cy + 42), icon_ink(), DT_CENTER);
        SelectObject(dc, f_small);
        let picked = pick_day();
        if SELDAY.get().0 != 0 && (picked.0, picked.1) == (y, m)
            && let Some(label) = day_distance(cal_today(), picked) {
                text(dc, &label, rm(18, cy + 37, CAL_W - 18, cy + 55), pal().accent, start);
            }
        for (i, d) in crate::fly::cal_wheel::glide::header(week_rule().first_day).iter().enumerate() {
            text(dc, d, rm(col_left(i as i32, cal_rtl()), cy + 54, col_left(i as i32, cal_rtl()) + 42, cy + 78), pal().dim, DT_CENTER);
        }
        SelectObject(dc, f_txt);
        weeks::paint(dc, cy, &g, picked, f_txt, f_tiny);
        let page = calendar_page();
        if !cm.show_rem && !cm.show_notifs {
            return;
        }
        if cm.show_rem {
            // reminders for the picked day
            let ry = cm.rem_y;
            fill(dc, r(16, ry - 2, w - 16, ry - 1), pal().line, 0);
            SelectObject(dc, f_semi);
            let (rems, first, total) = &page.reminders;
            if REM_PAST.get() { // in place of the day: the reminders are right under the field
                SelectObject(dc, f_small);
                let why = if crate::rem::bad_time(&REM_TEXT.with_borrow(|t| t.clone())) {
                    tr!("topbar.no_such_time_hours_are_0_to_23_minutes_0")
                } else {
                    tr!("topbar.that_time_has_already_passed_pick_a_late")
                };
                text(dc, why, r(20, ry + 6, w - 20, ry + 34), WARN, start);
            } else {
                let every = rem_every(w);
                let title = if cal_rtl() { RECT { left: every.right + sc(4), ..r(0, ry + 6, w - 20, ry + 34) } } else { RECT { right: every.left - sc(4), ..r(20, ry + 6, w, ry + 34) } };
                text(dc, &day_heading(picked, page.picked_day.as_ref()), title, pal().text, start);
                g(Act::RemEvery, rem_every(w), pal().bg, pal().hover, sc(8));
                match every_label(REM_EVERY.get()) {
                    "" => {
                        SelectObject(dc, f_gs);
                        text(dc, "\u{E8EE}", rem_every(w), pal().dim, DT_CENTER); // repeat
                    }
                    label => {
                        SelectObject(dc, f_small);
                        text(dc, label, rem_every(w), pal().accent, DT_CENTER);
                    }
                }
            }
            let (inp, add) = (rem_input(w), rem_add(w));
            fill(dc, inp, mix(card, pal().text, 0.06), sc(10));
            SelectObject(dc, f_small);
            let typed = REM_TEXT.with_borrow(|t| t.clone());
            let inner = RECT { left: inp.left + sc(10), right: inp.right - sc(8), ..inp };
            if !ime::paint(dc, &typed, inner) {
                text(dc, tr!("topbar.e_g_15_30_call_mum_then_enter"), inner, pal().dim, start);
            }
            let add_bg = mix(card, pal().text, 0.08);
            fill(dc, add, add_bg, sc(10)); // g() only paints while hovered, so the button itself is drawn first
            g(Act::RemAdd, add, add_bg, mix(card, pal().text, 0.16), sc(10));
            text(dc, tr!("topbar.add"), add, pal().accent, DT_CENTER);
            for (i, line) in rems.iter().enumerate() {
                let top = ry + 74 + 30 * i as i32;
                let rm = match line {
                    rem_rows::Line::Rem(rm) => rm,
                    rem_rows::Line::Event(at, title) => {
                        event_line(dc, w, top, *at, title, f_gs, f_small);
                        continue;
                    }
                };
                fill(dc, rem_del(w, i as i32), mix(card, pal().text, 0.08), sc(13)); // the delete button, visible without hover
                text(dc, &format!("{:02}:{:02}", rm.at.3, rm.at.4), side_r(w, 20, top, 64, top + 26), if crate::rem::missed(rm.at, crate::rem::now()) { WARN } else { pal().accent }, start);
                let label = every_label(rm.every);
                text(dc, &if label.is_empty() { rm.text.clone() } else { format!("{label} · {}", rm.text) }, side_r(w, 66, top, w - 48, top + 26), pal().text, start);
                let x = rem_del(w, i as i32);
                g(Act::RemDel(i), x, pal().bg, mix(pal().bg, pal().text, 0.12), sc(13));
                SelectObject(dc, f_gs);
                text(dc, "\u{E711}", x, pal().dim, DT_CENTER);
                SelectObject(dc, f_small);
            }
            if *total > REM_ROWS {
                scroll_mark(dc, w, ry + 74, 30 * REM_ROWS as i32 - 4, REM_ROWS, *first, *total);
            }
        }
        if !cm.show_notifs {
            return;
        }
        // notifications
        let ny = cm.note_y;
        fill(dc, r(16, ny - 2, w - 16, ny - 1), pal().line, 0);
        SelectObject(dc, f_semi);
        text(dc, tr!("topbar.notifications"), side_r(w, 20, ny + 6, w - 120, ny + 34), pal().text, start);
        let list = &page.notes;
        match list.as_deref() {
            Some(notes @ [_, ..]) => {
                let clear = side_r(w, w - 110, ny + 6, w - 16, ny + 34);
                g(Act::NoteClear, clear, pal().bg, pal().hover, sc(8));
                SelectObject(dc, f_small);
                text(dc, tr!("topbar.clear_all"), clear, pal().dim, DT_CENTER);
                if READING.get().is_none() && page.total > crate::notif::ROWS {
                    scroll_mark(dc, w, ny + 40, cm.note_h - 48, crate::notif::ROWS, page.first, page.total);
                }
                for (n, rect, x) in note_cards(notes, w) {
                    g(Act::NoteOpen(n.id), rect, card, mix(card, pal().text, 0.06), sc(10));
                    SelectObject(dc, f_label);
                    let (left, right) = mirror_span(w, 24, w - 56, cal_rtl());
                    let title = RECT { left: sc(left), top: rect.top + sc(6), right: sc(right), bottom: rect.top + sc(24) };
                    if let Some(t) = i18n::style::atmos::current() {
                        let (left, right) = if cal_rtl() { (rect.right - sc(5), rect.right - sc(2)) } else { (rect.left + sc(2), rect.left + sc(5)) };
                        let tab = RECT { left, right, top: title.top, bottom: title.bottom };
                        fill(dc, tab, t.pal.accent, sc(2));
                    }
                    text(dc, &n.app, title, pal().text, start);
                    SelectObject(dc, f_small);
                    let area = RECT { left: title.left, top: rect.top + sc(26), right: title.right, bottom: rect.bottom - sc(6) };
                    if READING.get() == Some(n.id) {
                        let flags = DT_WORDBREAK | DT_NOPREFIX | start;
                        let (_, h) = winrust_common::dwrite::measure_text(dc, &n.text, area.right - area.left, flags);
                        let offset = NOTE_SCROLL.get().min((h - (area.bottom - area.top)).max(0));
                        NOTE_SCROLL.set(offset);
                        let height = area.bottom - area.top;
                        if h > height {
                            let thumb = (height * height / h).max(sc(12));
                            let y = area.top + (height - thumb) * offset / (h - height);
                            let (left, right) = mirror_span(w, w - 10, w - 7, cal_rtl());
                            fill(dc, RECT { left: sc(left), top: y, right: sc(right), bottom: y + thumb }, pal().dim, sc(2));
                        }
                        let body = RECT { top: area.top - offset, bottom: area.top + h - offset, ..area };
                        winrust_common::dwrite::draw_text_clipped(dc, &n.text, body, area, pal().dim, flags);
                    } else {
                        text(dc, &n.text, area, pal().dim, start);
                    }
                    g(Act::Note(n.id), x, card, mix(card, pal().text, 0.12), sc(14));
                    SelectObject(dc, f_gs);
                    text(dc, "\u{E711}", x, pal().dim, DT_CENTER);
                }
            }
            other => {
                SelectObject(dc, f_small);
                let msg = if other.is_some() { tr!("topbar.no_new_notifications") } else { tr!("topbar.windows_does_not_share_notifications") };
                text(dc, msg, r(16, ny + 38, w - 16, ny + 66), pal().dim, DT_CENTER);
            }
        }
}

/// An event from a calendar by link: its time, or the calendar's glyph for one of the whole day. It has no button: it is only shown.
unsafe fn event_line(dc: HDC, w: i32, top: i32, at: Option<i32>, title: &str, f_gs: HFONT, f_small: HFONT) {
    let start = if cal_rtl() { DT_RIGHT } else { DT_LEFT };
    let time = side_r(w, 20, top, 64, top + 26);
    match at {
        Some(m) => text(dc, &format!("{:02}:{:02}", m / 60, m % 60), time, pal().text, start),
        None => {
            SelectObject(dc, f_gs);
            text(dc, "\u{E787}", time, pal().text, start);
            SelectObject(dc, f_small);
        }
    }
    text(dc, title, side_r(w, 66, top, w - 18, top + 26), pal().text, start | DT_END_ELLIPSIS);
}
