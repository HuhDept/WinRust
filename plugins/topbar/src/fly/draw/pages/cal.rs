#![allow(unsafe_op_in_unsafe_fn)]

use super::*;

mod notes;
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
        if notes_only() {
            if style().glass() { plate(dc, r(6, 6, w - 6, cm.total_h - 6), card, sc(30)); }
            return notes::paint(dc, w, &cm, [f_small, f_semi, f_gs, f_label]);
        }
        let cy = cm.clock_h;
        let glass = style().glass();
        if glass && !CAL_MINI.get() {
            // the clock with the month, the reminders and the notifications, each that is shown on a pane of its own
            plate(dc, r(6, 6, w - 6, cm.rem_y - 5), card, sc(30));
            if cm.show_rem { plate(dc, r(6, cm.rem_y + 1, w - 6, cm.note_y - 4), card, sc(30)); }
            if cm.show_notifs { plate(dc, r(6, cm.note_y + 2, w - 6, cm.note_y + cm.note_h - 6), card, sc(30)); }
        }
        if cm.show_clock {
            let now = display_now();
            SelectObject(dc, f_big);
            text(dc, &cal_clock_time(&now), r(18, 10, w - 18, 48), pal().text, DT_LEFT);
            SelectObject(dc, f_small);
            text(dc, &cal_clock_date(&now), r(18, 48, w - 18, 68), accent_ink(), DT_LEFT);
            fill(dc, r(16, CAL_CLOCK_H - 2, w - 16, CAL_CLOCK_H - 1), pal().line, 0);
        }
        let (y, m) = CAL.get();
        SelectObject(dc, f_title);
        let (start, end) = if cal_rtl() { (DT_RIGHT, DT_LEFT) } else { (DT_LEFT, DT_RIGHT) };
        // the month is laid out for CAL_W and zoomed by rm()/mz(): larger in the island's month alone
        text(dc, &month_title(y, m), head_rect(16, cy + 10, CAL_W - 100, cy + 42), pal().text, start);
        if let Some(tw) = lunar_ui() {
            if let Some(lt) = lunar_today(y, m, tw) {
                SelectObject(dc, f_small);
                text(dc, &lt, head_rect(120, cy + 12, CAL_W - 88, cy + 42), pal().dim, end);
                SelectObject(dc, f_title);
            }
        }
        SelectObject(dc, f_glyph);
        text(dc, "\u{E70E}", head_rect(CAL_W - 84, cy + 10, CAL_W - 52, cy + 42), icon_ink(), DT_CENTER);
        text(dc, "\u{E70D}", head_rect(CAL_W - 48, cy + 10, CAL_W - 16, cy + 42), icon_ink(), DT_CENTER);
        SelectObject(dc, f_small);
        let picked = pick_day();
        if SELDAY.get().0 != 0 && (picked.0, picked.1) == (y, m) {
            if let Some(label) = day_distance(cal_today(), picked) {
                text(dc, &label, rm(18, cy + 37, CAL_W - 18, cy + 55), accent_ink(), start);
            }
        }
        for (i, d) in crate::fly::cal_wheel::glide::header(week_rule().first_day).iter().enumerate() {
            text(dc, d, rm(col_left(i as i32, cal_rtl()), cy + 54, col_left(i as i32, cal_rtl()) + 42, cy + 78), pal().dim, DT_CENTER);
        }
        SelectObject(dc, f_txt);
        weeks::paint(dc, cy, &g, picked, if glass && !CAL_MINI.get() { 4 } else { 0 }, f_txt, f_tiny);
        let page = calendar_page();
        if !cm.show_rem && !cm.show_notifs {
            return;
        }
        if cm.show_rem {
            // reminders for the picked day
            let ry = cm.rem_y;
            if !glass { fill(dc, r(16, ry - 2, w - 16, ry - 1), pal().line, 0); }
            SelectObject(dc, f_semi);
            let (rems, first, total) = &page.reminders;
            if REM_PAST.get() { // in place of the day: the reminders are right under the field
                SelectObject(dc, f_small);
                let why = if crate::rem::bad_time(&REM_TEXT.with_borrow(|t| t.clone())) {
                    t!("Такого времени нет: часы от 0 до 23, минуты от 0 до 59", "No such time: hours are 0 to 23, minutes 0 to 59", ar: "وقت غير صحيح: الساعات من 0 إلى 23، والدقائق من 0 إلى 59", ja: "その時刻はありません: 時は 0～23、分は 0～59 です", pt: "Esse horário não existe: horas de 0 a 23, minutos de 0 a 59", zh: "没有这个时间：小时为 0 至 23，分钟为 0 至 59", es: "Esa hora no existe: horas de 0 a 23, minutos de 0 a 59", de: "Diese Uhrzeit gibt es nicht: Stunden 0 bis 23, Minuten 0 bis 59", fr: "Cette heure n’existe pas : heures de 0 à 23, minutes de 0 à 59", tr: "Böyle bir saat yok: saat 0-23, dakika 0-59", tw: "沒有這個時間：小時為 0 至 23，分鐘為 0 至 59", uk: "Такого часу немає: години від 0 до 23, хвилини від 0 до 59", pl: "Nie ma takiej godziny: godziny od 0 do 23, minuty od 0 do 59")
                } else {
                    t!("Это время уже прошло: выберите другое", "That time has already passed: pick a later one", ja: "その時刻は過ぎています: 後の時刻を指定してください", pt: "Esse horário já passou: escolha um mais tarde", zh: "该时间已过：请选择之后的时间", es: "Esa hora ya pasó: elige una más tarde", tw: "該時間已過：請選擇較晚的時間", uk: "Цей час уже минув: виберіть інший", fr: "Cette heure est déjà passée : choisissez-en une plus tard", de: "Diese Zeit ist schon vorbei: Wählen Sie eine spätere", tr: "Bu saat geçti: daha geç bir saat seçin", pl: "Ta godzina już minęła: wybierz późniejszą")
                };
                text(dc, why, r(20, ry + 6, w - 20, ry + 34), readable(WARN), start);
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
                        text(dc, label, rem_every(w), accent_ink(), DT_CENTER);
                    }
                }
            }
            let (inp, add) = (rem_input(w), rem_add(w));
            if glass { crate::mac::field(dc, inp, 0.2, sc(9)) } else { tint(dc, inp, card, mix(card, pal().text, 0.06), sc(10)) }
            SelectObject(dc, f_small);
            let typed = REM_TEXT.with_borrow(|t| t.clone());
            let inner = RECT { left: inp.left + sc(10), right: inp.right - sc(8), ..inp };
            if !ime::paint(dc, &typed, inner) {
                text(dc, t!("Напр. 15:30 позвонить — Enter", "e.g. 15:30 call mum, then Enter", ja: "例: 15:30 電話 — Enter", pt: "ex.: 15:30 ligar — Enter", zh: "例如 15:30 打电话，回车", es: "p. ej., 15:30 llamar a mamá, luego Enter", tw: "例如：15:30 打電話，按 Enter", uk: "Напр. 15:30 зателефонувати — Enter", fr: "15:30 appeler maman, Entrée", de: "z. B. 15:30 Mama anrufen, dann Enter", tr: "15:30 annemi ara, Enter", pl: "np. 15:30 zadzwonić do mamy, potem Enter"), inner, pal().dim, DT_LEFT);
            }
            // g() only paints while hovered, so the button itself is drawn first
            let (add_bg, add_ink) = if glass { (pal().accent, over_accent()) } else { (mix(card, pal().text, 0.08), pal().accent) };
            if glass { crate::mac::glass_accent(dc, add, add_bg, 0.2, sc(10)) } else { fill(dc, add, add_bg, sc(10)) }
            g(Act::RemAdd, add, add_bg, if glass { mix(add_bg, pal().text, 0.25) } else { mix(card, pal().text, 0.16) }, sc(10));
            text(dc, t!("Добавить", "Add", ja: "追加", pt: "Add", zh: "添加", es: "Agregar", tw: "新增", uk: "Додати", fr: "Ajouter", de: "Hinzufügen", tr: "Ekle", pl: "Dodaj"), add, add_ink, DT_CENTER);
            for (i, rm) in rems.iter().enumerate() {
                let top = ry + 74 + 30 * i as i32;
                if glass { crate::mac::glass_button(dc, rem_del(w, i as i32), 0.0) } else { tint(dc, rem_del(w, i as i32), card, mix(card, pal().text, 0.08), sc(13)) } // the delete button, visible without hover
                text(dc, &format!("{:02}:{:02}", rm.at.3, rm.at.4), side_r(w, 20, top, 64, top + 26), if crate::rem::missed(rm.at, crate::rem::now()) { readable(WARN) } else { accent_ink() }, start);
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
        if cm.show_notifs { notes::paint(dc, w, &cm, [f_small, f_semi, f_gs, f_label]); }
}
