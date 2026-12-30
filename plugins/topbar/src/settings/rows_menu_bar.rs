#![allow(unsafe_op_in_unsafe_fn)]
//! The settings of the Oxid dock's bar at the top of the screen.

use super::*;

/// The Oxid dock's thin bar at the top of the screen.
pub(super) unsafe fn menu_bar_row() -> Row {
    toggle(t!("Панель вверху экрана, как в macOS", "Top bar, like in macOS", ar: "شريط علوي كما في macOS", ja: "macOS のような上部バー", pt: "Barra superior, como no macOS", zh: "顶部菜单栏，如同 macOS", es: "Barra superior, como en macOS", fr: "Barre en haut, comme sur macOS", de: "Leiste oben, wie bei macOS", tr: "macOS'taki gibi üst çubuk", ko: "macOS 스타일 상단 막대", tw: "頂端選單列，如同 macOS", uk: "Панель угорі екрана, як у macOS", pl: "Górny pasek jak w macOS"), crate::opt(Opt::MenuBar) != 0, || {
        flip(Opt::MenuBar);
        relook(true);
    })
    .hint(t!("Часы, уведомления, язык и значки переходят туда из дока", "The clock, notifications, language and icons move there from the dock", ar: "تنتقل إليه الساعة والإشعارات واللغة والأيقونات من Dock", ja: "時計、通知、言語、アイコンがドックからそこへ移ります", pt: "O relógio, as notificações, o idioma e os ícones passam da doca para lá", zh: "时钟、通知、语言和图标从停靠栏移到那里", es: "El reloj, las notificaciones, el idioma y los iconos pasan allí desde el dock", fr: "L’horloge, les notifications, la langue et les icônes y passent depuis le dock", de: "Uhr, Benachrichtigungen, Sprache und Symbole wandern vom Dock dorthin", tr: "Saat, bildirimler, dil ve simgeler dock'tan oraya taşınır", ko: "시계, 알림, 언어, 아이콘이 도크에서 그곳으로 옮겨집니다", tw: "時鐘、通知、語言和圖示會從 Dock 移到那裡", uk: "Годинник, сповіщення, мова та значки переходять туди з дока", pl: "Zegar, powiadomienia, język i ikony przenoszą się tam z Docka"))
}

/// Where the network speed stands in that bar.
pub(super) unsafe fn speed_row() -> Row {
    let places = [
        t!("Нет", "Off", ar: "إيقاف", ja: "オフ", pt: "Desligada", zh: "关闭", es: "No", de: "Aus", fr: "Non", tr: "Kapalı", tw: "關閉", uk: "Ні", pl: "Wył."),
        t!("У значков", "Tray icons", ar: "أيقونات العلبة", ja: "トレイ", pt: "Bandeja", zh: "托盘", es: "Bandeja", de: "Tray", fr: "Icônes", tr: "Tepsi", tw: "系統匣", uk: "Біля значків", pl: "Ikony zasobnika"),
        t!("У сети", "Network", ar: "الشبكة", ja: "ネットワーク", pt: "Rede", zh: "网络", es: "Red", de: "Netzwerk", fr: "Réseau", tr: "Ağ", tw: "網路", uk: "Біля мережі", pl: "Sieć"),
        t!("У часов", "Clock", ar: "الساعة", ja: "時計", pt: "Relógio", zh: "时钟", es: "Reloj", de: "Uhr", fr: "Horloge", tr: "Saat", tw: "時鐘", uk: "Біля годинника", pl: "Zegar"),
        t!("У имени", "App name", ar: "اسم التطبيق", ja: "アプリ名", pt: "Nome do app", zh: "应用名称", es: "Nombre de la app", de: "App-Name", fr: "Nom de l’app", tr: "Uygulama adı", tw: "應用程式名稱", uk: "Біля назви", pl: "Nazwa aplikacji"),
    ];
    let places: Vec<(u32, String)> = (0..).zip(places.map(str::to_string)).collect();
    choice(t!("Скорость сети в панели вверху: рядом с", "Network speed in the top bar, next to", ar: "سرعة الشبكة في الشريط العلوي بجوار", ja: "上部バーのネットワーク速度の位置", pt: "Velocidade da rede na barra superior, junto a", zh: "顶部菜单栏网速的位置", es: "Velocidad de red en la barra superior, junto a", de: "Netzwerkgeschwindigkeit in der oberen Leiste neben", fr: "Débit réseau dans la barre du haut, près de", tr: "Üst çubukta ağ hızının yeri", tw: "頂端列網路速度的位置", uk: "Швидкість мережі у верхній панелі", pl: "Prędkość sieci na górnym pasku, obok"), &places, crate::menubar::speed::place() as u32, |v| {
        crate::menubar::speed::set_own(v);
        relook(true);
    })
}

/// Where the clock stands in that bar; its calendar opens there.
pub(super) unsafe fn clock_row() -> Row {
    let places = [
        t!("Справа", "Right", ar: "يمين", ja: "右", pt: "Direita", zh: "右侧", es: "Derecha", de: "Rechts", fr: "Droite", tr: "Sağ", tw: "右側", uk: "Праворуч", pl: "Po prawej"),
        t!("По центру", "Center", ar: "الوسط", ja: "中央", pt: "Centro", zh: "居中", es: "Centro", de: "Mitte", fr: "Centre", tr: "Orta", tw: "置中", uk: "По центру", pl: "Na środku"),
        t!("Слева", "Left", ar: "يسار", ja: "左", pt: "Esquerda", zh: "左侧", es: "Izquierda", de: "Links", fr: "Gauche", tr: "Sol", tw: "左側", uk: "Ліворуч", pl: "Po lewej"),
    ];
    let places: Vec<(u32, String)> = (0..).zip(places.map(str::to_string)).collect();
    choice(t!("Часы в панели вверху", "Clock in the top bar", ar: "الساعة في الشريط العلوي", ja: "上部バーの時計", pt: "Relógio na barra superior", zh: "顶部菜单栏时钟的位置", es: "Reloj en la barra superior", de: "Uhr in der oberen Leiste", fr: "Horloge dans la barre du haut", tr: "Üst çubukta saat", tw: "頂端列時鐘的位置", uk: "Годинник у верхній панелі", pl: "Zegar na górnym pasku"), &places, crate::menubar::clock_place::chosen() as u32, |v| {
        set_opt(Opt::ClockPlace, v);
        relook(true);
    })
}

/// WhatsApp's and Discord's unread messages in that bar.
pub(super) unsafe fn unread_row() -> Row {
    toggle(t!("Непрочитанное из WhatsApp и Discord в панели вверху", "Unread WhatsApp and Discord messages in the top bar", ar: "رسائل WhatsApp وDiscord غير المقروءة في الشريط العلوي", ja: "上部バーに WhatsApp と Discord の未読を表示", pt: "Mensagens não lidas do WhatsApp e do Discord na barra superior", zh: "在顶部菜单栏显示 WhatsApp 和 Discord 未读消息", es: "Mensajes sin leer de WhatsApp y Discord en la barra superior", fr: "Messages WhatsApp et Discord non lus dans la barre du haut", de: "Ungelesenes aus WhatsApp und Discord in der oberen Leiste", tr: "Üst çubukta okunmamış WhatsApp ve Discord iletileri", ko: "상단 막대에 읽지 않은 WhatsApp 및 Discord 메시지 표시", tw: "在頂端列顯示 WhatsApp 和 Discord 未讀訊息", uk: "Непрочитане з WhatsApp і Discord у верхній панелі", pl: "Nieprzeczytane wiadomości z WhatsAppa i Discorda na górnym pasku"), crate::opt(Opt::NoUnread) == 0, || {
        flip(Opt::NoUnread);
        relook(true);
    })
}

/// The title bars of maximized apps in that bar.
pub(super) unsafe fn titles_row() -> Row {
    let (name, hint) = crate::menubar::title_words();
    toggle(name, crate::opt(Opt::NoTitles) == 0, || {
        flip(Opt::NoTitles);
        crate::menubar::title::update();
        relook(true);
    })
    .hint(hint)
}

/// The glass follows what moves behind it.
pub(super) unsafe fn live_row() -> Row {
    toggle(t!("Живое стекло", "Live glass", ar: "زجاج حي", ja: "ライブガラス", pt: "Vidro ao vivo", zh: "实时玻璃", es: "Cristal en vivo", de: "Live-Glas", fr: "Verre en direct", tr: "Canlı cam", tw: "即時玻璃", uk: "Живе скло", pl: "Szkło na żywo"), crate::opt(Opt::NoLiveGlass) == 0, || {
        flip(Opt::NoLiveGlass);
        relook(false);
    })
    .hint(t!("Видно всё, что движется позади. Пока экран транслируется, стекло замирает, чтобы панель было видно", "Shows what moves behind it at once. Rests while your screen is shared, so the dock is seen there", ar: "يُظهر ما يتحرك خلفه فورًا. يتوقف أثناء مشاركة الشاشة ليظهر الشريط فيها", ja: "背後の動きをすぐに映します。画面共有中は止まり、ドックも表示されます", pt: "Mostra na hora o que se move atrás. Pausa ao compartilhar a tela, para a dock aparecer nela", zh: "实时显示后方的变化。共享屏幕时会暂停，以便对方看到程序坞", es: "Muestra al instante lo que se mueve detrás. Se detiene al compartir la pantalla para que el dock se vea", de: "Zeigt sofort, was sich dahinter bewegt. Ruht beim Teilen des Bildschirms, damit das Dock dort zu sehen ist", fr: "Montre aussitôt ce qui bouge derrière. S’arrête lors d’un partage d’écran, pour que le dock y soit visible", tr: "Arkasında hareket edeni anında gösterir. Ekran paylaşılırken durur, böylece dock orada görünür", tw: "即時顯示後方的變化。分享螢幕時會暫停，讓對方看得到 Dock", uk: "Одразу показує, що рухається позаду. Під час показу екрана скло завмирає, щоб панель було видно", pl: "Od razu pokazuje ruch w tle. Podczas udostępniania ekranu zastyga, aby dock był widoczny"))
}
