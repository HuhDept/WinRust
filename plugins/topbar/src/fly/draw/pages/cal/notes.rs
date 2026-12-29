//! The notifications: under the month, or in the bell's own panel.

use super::*;

pub(super) unsafe fn paint(dc: HDC, w: i32, cm: &CalMetrics, [f_small, f_semi, f_gs, f_label]: [HFONT; 4]) {
    let (card, over, glass) = (card(), OVER.get(), style().glass());
    let g = |a: Act, rc: RECT, from: u32, to: u32, rad: i32| glow(dc, rc.top * 4096 + rc.left + 1_000_000, over == Some(a), rc, from, to, rad);
    let start = if cal_rtl() { DT_RIGHT } else { DT_LEFT };
    let page = calendar_page();
    let ny = cm.note_y;
    if !glass && !notes_only() { fill(dc, r(16, ny - 2, w - 16, ny - 1), pal().line, 0); }
    SelectObject(dc, f_semi);
    text(dc, t!("Уведомления", "Notifications", ar: "الإشعارات", ja: "通知", pt: "Notificações", zh: "通知", es: "Notificaciones", de: "Benachrichtigungen", tr: "Bildirimler", tw: "通知", ko: "알림", uk: "Сповіщення", fr: "Notifications", ar: "الإشعارات", de: "Benachrichtigungen", tr: "Bildirimler", pl: "Powiadomienia"), side_r(w, 20, ny + 6, w - 120, ny + 34), pal().text, start);
    let list = &page.notes;
    match list.as_deref() {
        Some(notes @ [_, ..]) => {
            let clear = side_r(w, w - 110, ny + 6, w - 16, ny + 34);
            g(Act::NoteClear, clear, pal().bg, pal().hover, sc(8));
            SelectObject(dc, f_small);
            text(dc, t!("Очистить", "Clear all", ar: "مسح الكل", ja: "すべて消去", pt: "Limpar tudo", zh: "全部清除", es: "Borrar todo", de: "Alle löschen", fr: "Tout effacer", tr: "Hepsini temizle", tw: "全部清除", uk: "Очистити", pl: "Wyczyść wszystko"), clear, pal().dim, DT_CENTER);
            if READING.get().is_none() && page.total > crate::fly::notes::rows() {
                scroll_mark(dc, w, ny + 40, cm.note_h - 48, crate::fly::notes::rows(), page.first, page.total);
            }
            for (n, rect, x) in note_cards(notes, w) {
                if glass { crate::mac::glass_card(dc, rect, 0.1, sc(10)); }
                g(Act::NoteOpen(n.id), rect, card, mix(card, pal().text, 0.06), if glass { sc(20) } else { sc(10) });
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
            let msg = if other.is_some() { t!("Новых уведомлений нет", "No new notifications", ar: "لا توجد إشعارات جديدة", ja: "新しい通知はありません", pt: "Nenhuma notificação nova", zh: "没有新通知", es: "No hay notificaciones nuevas", de: "Keine neuen Benachrichtigungen", fr: "Aucune nouvelle notification", tr: "Yeni bildirim yok", tw: "沒有新通知", uk: "Нових сповіщень немає", pl: "Brak nowych powiadomień") } else { t!("Windows не отдаёт уведомления", "Windows does not share notifications", ar: "لا يشارك Windows الإشعارات", ja: "Windows が通知を共有していません", pt: "O Windows não compartilha as notificações", zh: "Windows 未提供通知", es: "Windows no comparte las notificaciones", de: "Windows gibt keine Benachrichtigungen weiter", fr: "Windows ne partage pas les notifications", tr: "Windows bildirimleri paylaşmıyor", tw: "Windows 未提供通知", uk: "Windows не передає сповіщення", pl: "Windows nie udostępnia powiadomień") };
            text(dc, msg, r(16, ny + 38, w - 16, ny + 66), pal().dim, DT_CENTER);
        }
    }
}
