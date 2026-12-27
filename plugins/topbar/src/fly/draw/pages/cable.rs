#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use super::wifi::paint_footer;

/// The network panel of a PC without Wi-Fi: the traffic now, then what one looks up about a cable.
pub(super) unsafe fn paint_cable(dc: HDC, k: Kind, w: i32, f_txt: HFONT, f_small: HFONT, f_title: HFONT, f_semi: HFONT, f_gs: HFONT) {
    let card = card();
    let seen = cable();
    let c = seen.clone().flatten().unwrap_or_default();
    let sub = match seen {
        Some(None) => t!("Кабель не подключён", "No cable connected", ar: "لا يوجد كبل متصل", ja: "ケーブル未接続", pt: "Nenhum cabo conectado", zh: "未连接网线", es: "Ningún cable conectado", de: "Kein Kabel verbunden", fr: "Aucun câble branché", tr: "Kablo bağlı değil", tw: "未連接網路線", ko: "케이블이 연결되지 않음", uk: "Кабель не підключено", pl: "Kabel niepodłączony"),
        _ => c.name.as_str(),
    };
    SelectObject(dc, f_title);
    text(dc, "Ethernet", r(18, 13, w - 18, 33), pal().text, DT_LEFT);
    SelectObject(dc, f_small);
    text(dc, sub, r(18, 33, w - 18, 51), pal().dim, DT_LEFT);

    let down = t!("Загрузка", "Download", ar: "تنزيل", ja: "ダウンロード", pt: "Download", zh: "下载", es: "Descarga", de: "Download", fr: "Réception", tr: "İndirme", tw: "下載", ko: "다운로드", uk: "Завантаження", pl: "Pobieranie");
    let up = t!("Отдача", "Upload", ar: "رفع", ja: "アップロード", pt: "Upload", zh: "上传", es: "Subida", de: "Upload", fr: "Envoi", tr: "Yükleme", tw: "上傳", ko: "업로드", uk: "Вивантаження", pl: "Wysyłanie");
    let mid = w / 2;
    for (l, right, arrow, label, v) in [(12, mid - 4, "↓", down, c.rate.map(|x| x.0)), (mid + 4, w - 12, "↑", up, c.rate.map(|x| x.1))] {
        surface(dc, r(l, 62, right, 118), card, sc(14));
        SelectObject(dc, f_small);
        text(dc, &format!("{arrow} {label}"), r(l + 14, 69, right - 8, 87), pal().dim, DT_LEFT);
        SelectObject(dc, f_title);
        text(dc, &v.map_or("–".into(), |v| format!("{}/s", winrust_common::mft::human(v))), r(l + 14, 88, right - 8, 111), pal().accent, DT_LEFT);
    }

    let ip = |a: Option<std::net::Ipv4Addr>| a.map_or("–".into(), |a| a.to_string());
    let dns = c.dns.iter().take(2).map(|d| d.to_string()).collect::<Vec<_>>().join(", ");
    let bytes = |b: u64| if c.name.is_empty() { "–".into() } else { winrust_common::mft::human(b) };
    let rows = [
        (t!("Скорость линии", "Link speed", ar: "سرعة الارتباط", ja: "リンク速度", pt: "Velocidade do link", zh: "链接速度", es: "Velocidad del enlace", de: "Verbindungsgeschwindigkeit", fr: "Vitesse du câble", tr: "Bağlantı hızı", tw: "連結速度", ko: "링크 속도", uk: "Швидкість лінії", pl: "Szybkość łącza"), if c.speed > 0 { speed_text(c.speed) } else { "–".into() }),
        (t!("IP-адрес", "IP address", ar: "عنوان IP", ja: "IP アドレス", pt: "Endereço IP", zh: "IP 地址", es: "Dirección IP", de: "IP-Adresse", fr: "Adresse IP", tr: "IP adresi", tw: "IP 位址", ko: "IP 주소", uk: "IP-адреса", pl: "Adres IP"), ip(c.ip)),
        (t!("Роутер", "Router", ar: "جهاز التوجيه", ja: "ルーター", pt: "Roteador", zh: "路由器", es: "Router", de: "Router", fr: "Box / routeur", tr: "Yönlendirici", tw: "路由器", ko: "라우터", uk: "Роутер", pl: "Router"), ip(c.router)),
        ("DNS", if dns.is_empty() { "–".into() } else { dns }),
        (t!("Получено с запуска", "Received since startup", ar: "المستلم منذ بدء التشغيل", ja: "起動後の受信", pt: "Recebido desde o início", zh: "启动后已接收", es: "Recibido desde el inicio", de: "Seit Start empfangen", fr: "Reçu depuis le démarrage", tr: "Başlangıçtan beri alınan", tw: "啟動後已接收", ko: "시작 후 받음", uk: "Отримано від запуску", pl: "Odebrano od uruchomienia"), bytes(c.total.0)),
        (t!("Отправлено с запуска", "Sent since startup", ar: "المرسل منذ بدء التشغيل", ja: "起動後の送信", pt: "Enviado desde o início", zh: "启动后已发送", es: "Enviado desde el inicio", de: "Seit Start gesendet", fr: "Envoyé depuis le démarrage", tr: "Başlangıçtan beri gönderilen", tw: "啟動後已傳送", ko: "시작 후 보냄", uk: "Надіслано від запуску", pl: "Wysłano od uruchomienia"), bytes(c.total.1)),
    ];
    surface(dc, r(12, 126, w - 12, 126 + 30 * rows.len() as i32), card, sc(14));
    for (i, (label, value)) in rows.iter().enumerate() {
        let y = 126 + 30 * i as i32;
        if i > 0 { fill(dc, RECT { bottom: sc(y) + 1, ..r(26, y, w - 26, y) }, mix(card, pal().text, 0.08), 0); }
        SelectObject(dc, f_txt);
        text(dc, label, r(26, y, w - 150, y + 30), pal().dim, DT_LEFT);
        SelectObject(dc, f_semi);
        text(dc, value, r(w - 230, y, w - 26, y + 30), pal().text, DT_RIGHT);
    }
    paint_footer(dc, k, f_txt, f_gs);
}

/// The panel's height, logical px: down to the last row, then the links under it.
pub(in crate::fly) const CABLE_H: i32 = 126 + 30 * 6 + 10 + 44;
