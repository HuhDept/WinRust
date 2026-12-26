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
    choice(t!("Скорость сети в панели вверху: рядом с", "Network speed in the top bar, next to", ar: "سرعة الشبكة في الشريط العلوي بجوار", ja: "上部バーのネットワーク速度の位置", pt: "Velocidade da rede na barra superior, junto a", zh: "顶部菜单栏网速的位置", es: "Velocidad de red en la barra superior, junto a", de: "Netzwerkgeschwindigkeit in der oberen Leiste neben", fr: "Débit réseau dans la barre du haut, près de", tr: "Üst çubukta ağ hızının yeri", tw: "頂端列網路速度的位置", uk: "Швидкість мережі у верхній панелі", pl: "Prędkość sieci na górnym pasku, obok"), &places, crate::opt(Opt::BarSpeed), |v| {
        crate::set_opt(Opt::BarSpeed, v);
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
