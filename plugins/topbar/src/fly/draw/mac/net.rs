//! The network panel on glass: a graph over the apps, the traffic and the connection.

use super::*;
use crate::fly::net::{self, View};
use crate::mac::{draw_icon, fill_round, glass_card, wash};

const DOWN: (u8, u8, u8) = (52, 170, 255);
const UP: (u8, u8, u8) = (255, 120, 190);

/// An app's name and icon, looked up once.
unsafe fn face(exe: &str) -> (String, HICON) {
    thread_local! { static FACES: RefCell<HashMap<String, (String, HICON)>> = RefCell::new(HashMap::new()); }
    if let Some(f) = FACES.with_borrow(|m| m.get(exe).cloned()) { return f; }
    let mut name = crate::mac::real_name(exe, null_mut(), "");
    if name.is_empty() { name = exe.rsplit('\\').next().unwrap_or(exe).trim_end_matches(".exe").to_string(); }
    let f = (name, crate::item_icon(exe, sc(32).max(32)));
    FACES.with_borrow_mut(|m| m.insert(exe.to_string(), f.clone()));
    f
}

/// The heights of the graph's columns, 0 to 1, the newest last: `pick` is one direction, `top` the highest of both.
pub(super) fn columns(past: &[(u64, u64)], top: u64, pick: impl Fn(&(u64, u64)) -> u64) -> Vec<f32> {
    let mut v = vec![0.0; net::POINTS.saturating_sub(past.len())];
    v.extend(past.iter().map(|p| (pick(p) as f32 / top.max(1) as f32).clamp(0.0, 1.0)));
    v
}

unsafe fn graph(dc: HDC, rc: RECT, past: &[(u64, u64)]) {
    glass_card(dc, rc, 0.0, sc(14));
    let top = past.iter().map(|p| p.0.max(p.1)).max().unwrap_or(0).max(64 * 1024); // a quiet line stays low
    let (l, rr) = ((rc.left + sc(10)) as f32, (rc.right - sc(10)) as f32);
    let (high, foot) = ((rc.bottom - rc.top - sc(20)) as f32, (rc.bottom - sc(10)) as f32);
    let step = (rr - l) / net::POINTS as f32;
    for (c, a, col) in [(DOWN, 0.9, columns(past, top, |p| p.0)), (UP, 0.85, columns(past, top, |p| p.1))] {
        for (i, v) in col.iter().enumerate() {
            let h = (v * high).max(sc(1) as f32);
            let w = (step * if c == DOWN { 0.72 } else { 0.36 }).max(1.0);
            fill_round(dc, l + step * i as f32 + (step - w) / 2.0, foot - h, w, h, w / 2.0, rgb(c.0, c.1, c.2), if *v > 0.0 { a } else { 0.25 });
        }
    }
}

pub(in crate::fly::draw) unsafe fn mac_net(dc: HDC, w: i32, h: i32, hot: &dyn Fn(Act) -> bool, [f_txt, f_small, f_semi, f_title]: [HFONT; 4]) {
    let View { past, apps, today, month, link } = net::view();
    let (down, up) = past.last().copied().unwrap_or_default();
    let (blue, pink) = (rgb(DOWN.0, DOWN.1, DOWN.2), rgb(UP.0, UP.1, UP.2));
    let half = w / 2;
    let word_down = t!("Загрузка", "Download", ar: "تنزيل", ja: "ダウンロード", pt: "Download", zh: "下载", es: "Descarga", de: "Download", fr: "Réception", tr: "İndirme", tw: "下載", uk: "Завантаження", pl: "Pobieranie");
    let word_up = t!("Отдача", "Upload", ar: "رفع", ja: "アップロード", pt: "Upload", zh: "上传", es: "Subida", de: "Upload", fr: "Envoi", tr: "Yükleme", tw: "上傳", uk: "Віддача", pl: "Przesyłanie");
    for (x, c, name, v) in [(18, blue, word_down, down), (half + 6, pink, word_up, up)] {
        fill_round(dc, sc(x) as f32, sc(20) as f32, sc(8) as f32, sc(8) as f32, sc(4) as f32, c, 1.0);
        SelectObject(dc, f_small);
        text(dc, name, r(x + 14, 14, x + half - 24, 34), pal().dim, DT_LEFT);
        SelectObject(dc, f_title);
        text(dc, &net::speed(v), r(x, 34, x + half - 24, 60), pal().text, DT_LEFT);
    }
    graph(dc, r(12, net::GRAPH.0, w - 12, net::GRAPH.1), &past);

    if let Some(apps) = &apps {
        SelectObject(dc, f_semi);
        text(dc, t!("Приложения", "Apps", ar: "التطبيقات", ja: "アプリ", pt: "Aplicativos", zh: "应用", es: "Aplicaciones", de: "Apps", fr: "Applications", tr: "Uygulamalar", tw: "應用程式", uk: "Програми", pl: "Aplikacje"), r(18, net::APPS_Y, w - 18, net::APPS_Y + 22), pal().text, DT_LEFT);
        if apps.is_empty() {
            SelectObject(dc, f_small);
            let y = net::APPS_Y + 24;
            text(dc, t!("Сеть никто не использует", "Nothing is using the network", ar: "لا شيء يستخدم الشبكة", ja: "ネットワークを使用中のアプリはありません", pt: "Nada está usando a rede", zh: "没有应用在使用网络", es: "Nada está usando la red", de: "Nichts nutzt gerade das Netzwerk", fr: "Rien n’utilise le réseau", tr: "Ağı kullanan bir şey yok", tw: "沒有應用程式使用網路", uk: "Мережу ніхто не використовує", pl: "Nic nie korzysta z sieci"), r(18, y, w - 18, y + net::ROW * 2), pal().dim, DT_LEFT);
        }
        for (i, a) in apps.iter().enumerate() {
            let y = net::APPS_Y + 24 + net::ROW * i as i32;
            let (name, icon) = face(&a.exe);
            if !icon.is_null() { draw_icon(dc, icon, sc(18) as f32, sc(y + 5) as f32, sc(20) as f32, 0.0); }
            let idle = a.down + a.up == 0;
            SelectObject(dc, f_txt);
            text(dc, &name, r(46, y, w - 176, y + net::ROW), if idle { pal().dim } else { pal().text }, DT_LEFT);
            SelectObject(dc, f_small);
            for (x, arrow, c, v) in [(w - 172, "↓", blue, a.down), (w - 92, "↑", pink, a.up)] {
                text(dc, arrow, r(x, y, x + 12, y + net::ROW), if v > 0 { c } else { pal().dim }, DT_LEFT);
                text(dc, &if v > 0 { net::speed(v) } else { "–".into() }, r(x + 13, y, x + 78, y + net::ROW), if v > 0 { pal().text } else { pal().dim }, DT_LEFT);
            }
        }
    }

    let (y, rows, _) = net::below(apps.is_some());
    let used = [
        (t!("Сегодня", "Today", ar: "اليوم", ja: "今日", pt: "Hoje", zh: "今天", es: "Hoy", de: "Heute", fr: "Aujourd’hui", tr: "Bugün", tw: "今天", uk: "Сьогодні", pl: "Dzisiaj"), today),
        (t!("В этом месяце", "This month", ar: "هذا الشهر", ja: "今月", pt: "Este mês", zh: "本月", es: "Este mes", de: "Diesen Monat", fr: "Ce mois-ci", tr: "Bu ay", tw: "本月", uk: "Цього місяця", pl: "Ten miesiąc"), month),
    ];
    for (i, (name, (d, u))) in used.into_iter().enumerate() {
        let x = 12 + i as i32 * (half - 8);
        glass_card(dc, r(x, y, x + half - 16, y + 62), 0.0, sc(14));
        SelectObject(dc, f_small);
        text(dc, name, r(x + 12, y + 6, x + half - 24, y + 24), pal().dim, DT_LEFT);
        text(dc, &format!("↓ {}   ↑ {}", net::amount(d), net::amount(u)), r(x + 12, y + 40, x + half - 20, y + 58), pal().dim, DT_LEFT);
        SelectObject(dc, f_semi);
        text(dc, &net::amount(d.saturating_add(u)), r(x + 12, y + 23, x + half - 24, y + 42), pal().text, DT_LEFT);
    }

    let none = || "–".to_string();
    let lines = [
        (if link.wifi { "Wi-Fi" } else { t!("Подключение", "Connection", ar: "الاتصال", ja: "接続", pt: "Conexão", zh: "连接", es: "Conexión", de: "Verbindung", fr: "Connexion", tr: "Bağlantı", tw: "連線", uk: "Підключення", pl: "Połączenie") },
            if link.name.is_empty() { t!("Нет подключения", "Not connected", ar: "غير متصل", ja: "未接続", pt: "Desconectado", zh: "未连接", es: "Sin conexión", de: "Nicht verbunden", fr: "Non connecté", tr: "Bağlı değil", tw: "未連線", uk: "Немає підключення", pl: "Nie połączono").to_string() } else { link.name.clone() }),
        (t!("Скорость канала", "Link speed", ar: "سرعة الارتباط", ja: "リンク速度", pt: "Velocidade do link", zh: "链接速度", es: "Velocidad del enlace", de: "Verbindungsrate", fr: "Vitesse du lien", tr: "Bağlantı hızı", tw: "連結速度", uk: "Швидкість каналу", pl: "Szybkość łącza"),
            match link.bits { 0 | u64::MAX => none(), b if b >= 1_000_000_000 => format!("{:.1} Gb/s", b as f64 / 1e9), b => format!("{} Mb/s", b / 1_000_000) }),
        (t!("Адрес", "IP address", ar: "عنوان IP", ja: "IP アドレス", pt: "Endereço IP", zh: "IP 地址", es: "Dirección IP", de: "IP-Adresse", fr: "Adresse IP", tr: "IP adresi", tw: "IP 位址", uk: "Адреса", pl: "Adres IP"), if link.ip.is_empty() { none() } else { link.ip.clone() }),
        (t!("Ответ роутера", "Router ping", ar: "استجابة الموجّه", ja: "ルーターの応答", pt: "Ping do roteador", zh: "路由器延迟", es: "Ping del router", de: "Router-Ping", fr: "Ping du routeur", tr: "Yönlendirici gecikmesi", tw: "路由器延遲", uk: "Відповідь роутера", pl: "Ping do routera"),
            link.ping.map_or_else(none, |ms| if ms == 0 { "< 1 ms".into() } else { format!("{ms} ms") })),
    ];
    SelectObject(dc, f_small);
    for (i, (name, value)) in lines.iter().enumerate() {
        let y = rows + 22 * i as i32;
        text(dc, name, r(18, y, half, y + 22), pal().dim, DT_LEFT);
        text(dc, value, r(half - 20, y, w - 18, y + 22), pal().text, DT_RIGHT);
    }

    let go = Act::Settings("ms-settings:network");
    let b = r(12, h - 44, w - 12, h - 10);
    glass_card(dc, b, 0.0, (b.bottom - b.top) / 2);
    wash(dc, b, if hot(go) { 0.1 } else { 0.0 }, (b.bottom - b.top) / 2);
    SelectObject(dc, f_txt);
    text(dc, t!("Параметры сети", "Network settings", ar: "إعدادات الشبكة", ja: "ネットワーク設定", pt: "Configurações de rede", zh: "网络设置", es: "Configuración de red", de: "Netzwerkeinstellungen", fr: "Paramètres réseau", tr: "Ağ ayarları", tw: "網路設定", uk: "Параметри мережі", pl: "Ustawienia sieci"), b, pal().text, DT_CENTER);
}

#[test]
fn the_graph_grows_from_the_right() {
    let v = columns(&[(50, 5), (100, 0)], 100, |p| p.0);
    assert_eq!((v.len(), v[57], v[58], v[59]), (net::POINTS, 0.0, 0.5, 1.0));
}
