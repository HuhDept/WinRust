//! Bar settings: section row dispatch and policy lock banner.

use super::*;

pub(super) unsafe fn rows(s: usize) -> Vec<Row> {
    let mut v = match s {
        0 => rows_look::theme_rows(),
        1 => rows_look::saved_looks_rows(),
        2 => rows_bar::position_rows(),
        3 => rows_bar::buttons_rows(),
        4 => rows_extra::windows_rows(),
        5 => rows_extra::island_rows(),
        6 => shot_rows(),
        7 => rows_extra::language_rows(),
        9 => rows_extra::barmenu_rows(),
        10 => clock_format::rows(),
        about::SECTION => about::rows(),
        _ => rows_extra::reset_rows(),
    };
    if s == 8 { v.splice(..0, snapshot::rows()); }
    if bar_settings_locked() && s != 7 && s != about::SECTION {
        v.insert(0, Row::new(t!("Настройки панели заблокированы политикой (NoSetTaskbar)", "Bar settings are locked by policy (NoSetTaskbar)", ar: "إعدادات الشريط مقفلة بموجب السياسة (NoSetTaskbar)", ja: "ポリシー (NoSetTaskbar) によりバー設定はロックされています", pt: "Configurações da barra bloqueadas pela política (NoSetTaskbar)", zh: "任务栏设置已被策略 (NoSetTaskbar) 锁定", es: "La configuración de la barra está bloqueada por directiva (NoSetTaskbar)", tw: "工作列設定已由原則 (NoSetTaskbar) 鎖定", uk: "Налаштування панелі заблоковано політикою (NoSetTaskbar)", fr: "Réglages de la barre verrouillés par une stratégie (NoSetTaskbar)", de: "Leisteneinstellungen sind per Richtlinie gesperrt (NoSetTaskbar)", tr: "Çubuk ayarları ilkeyle kilitli (NoSetTaskbar)"), Kind::Note, |_| {}));
    }
    v
}

/// Start menu power/session button visibility switches (backed by the `Opt::HideStartPower` bitmask).
pub(super) fn start_power_rows() -> Vec<Row> {
    let mask = crate::opt(Opt::HideStartPower);
    let mut v = vec![head(t!(
        "Кнопки питания в меню Пуск",
        "Start menu power buttons",
        ja: "スタートメニューの電源ボタン",
        pt: "Botões de energia no menu Iniciar",
        zh: "开始菜单电源按钮",
        cs: "Tlačítka napájení v nabídce Start",
        es: "Botones de energía en el menú Inicio",
        de: "Ein/Aus-Schaltflächen im Startmenü",
        fr: "Boutons d’alimentation du menu Démarrer",
        tr: "Başlat menüsü güç düğmeleri",
        tw: "開始功能表電源按鈕",
        ko: "시작 메뉴 전원 단추",
        uk: "Кнопки живлення в меню Пуск"
    ))];
    for &id in crate::fly::base_power_order() {
        let (_, label) = crate::fly::power_face(id);
        v.push(toggle(label, crate::start_power_shown(mask, id), move || {
            let next = crate::toggle_power_bit(crate::opt(Opt::HideStartPower), id);
            crate::set_opt(Opt::HideStartPower, next);
            crate::fly::preview_start_settings();
            unsafe { relook(false) };
        }));
    }
    v
}

pub(super) unsafe fn start_pinned_only_row() -> Row {
    toggle(
        t!(
            "Только закреплённые элементы в Пуске",
            "Pinned items only in Start",
            ja: "スタートにピン留め項目のみ表示",
            pt: "Mostrar apenas itens fixados no Iniciar",
            zh: "开始菜单仅显示固定项",
            cs: "V nabídce Start pouze připnuté položky",
            es: "Solo elementos anclados en Inicio",
            de: "Nur angeheftete Elemente im Startmenü",
            fr: "Uniquement les éléments épinglés dans Démarrer",
            tr: "Başlat'ta yalnızca sabitlenmiş öğeler",
            tw: "開始功能表僅顯示釘選項目",
            ko: "시작 메뉴에 고정된 항목만 표시",
            uk: "Лише закріплені елементи в Пуску",
            ar: "العناصر المثبّتة فقط في قائمة ابدأ"
        ),
        crate::opt(Opt::StartPinnedOnly) != 0,
        || {
            flip(Opt::StartPinnedOnly);
            unsafe { crate::fly::pinned_page_option_changed() };
            crate::fly::preview_start_settings();
            unsafe { relook(true) };
        },
    ).hint(t!(
        "Скрывает списки «Все» и «Недавние»; поиск по-прежнему находит все программы",
        "Hides All apps and Recent; typing to search still finds all installed apps",
        ja: "すべてのアプリと最近の項目を非表示にします。入力して検索すれば全アプリを探せます",
        pt: "Oculta Todos os apps e Recentes; digitar para pesquisar continua encontrando todos os apps",
        zh: "隐藏“全部”和“最近使用”；输入搜索仍可找到所有已安装的应用",
        cs: "Skryje Všechny aplikace a Nedávné; vyhledávání psaním nadále najde všechny aplikace",
        es: "Oculta Todas las aplicaciones y Recientes; al escribir se siguen buscando todas las apps",
        de: "Blendet Alle Apps und Zuletzt verwendet aus; die Suche findet weiterhin alle installierten Apps",
        fr: "Masque Toutes les applications et Récentes\u{00A0}; la recherche trouve toujours toutes les applications installées",
        tr: "Tüm uygulamalar ve Son kullanılanları gizler; yazarak arama yine tüm yüklü uygulamaları bulur",
        tw: "隱藏「全部」與「最近使用」；輸入搜尋仍可找到所有已安裝的應用程式",
        ko: "모든 앱과 최근 항목을 숨깁니다. 입력하여 검색하면 설치된 모든 앱을 계속 찾을 수 있습니다",
        uk: "Приховує списки «Усі» та «Нещодавні»; пошук і надалі знаходить усі програми",
        ar: "يُخفي كل التطبيقات والأخيرة؛ ويظل البحث بالكتابة يعثر على جميع التطبيقات المثبّتة"
    ))
}

pub(super) unsafe fn start_logo_row() -> Row {
    let logos = [
        (0u32, t!("Как в теме", "Follow theme", ja: "テーマに従う", pt: "Seguir tema", zh: "跟随主题", cs: "Podle motivu", es: "Seguir tema", de: "Wie Design", fr: "Selon le thème", tr: "Temaya göre", tw: "跟隨佈景主題", ko: "테마에 따름", uk: "Як у темі").to_string()),
        (1, t!("Windows 10", "Windows 10", ja: "Windows 10", pt: "Windows 10", zh: "Windows 10", cs: "Windows 10", es: "Windows 10", de: "Windows 10", fr: "Windows 10", tr: "Windows 10", tw: "Windows 10", ko: "Windows 10", uk: "Windows 10").to_string()),
        (2, t!("Windows 11", "Windows 11", ja: "Windows 11", pt: "Windows 11", zh: "Windows 11", cs: "Windows 11", es: "Windows 11", de: "Windows 11", fr: "Windows 11", tr: "Windows 11", tw: "Windows 11", ko: "Windows 11", uk: "Windows 11").to_string()),
    ];
    let cur = crate::paint::StartLogoStyle::from_opt(crate::opt(Opt::StartLogo)) as u32;
    choice(
        t!("Логотип кнопки «Пуск»", "Start button logo", ja: "スタート ボタンのロゴ", pt: "Logotipo do botão Iniciar", zh: "开始按钮图标", cs: "Logo tlačítka Start", es: "Logotipo del botón Inicio", de: "Start-Schaltflächenlogo", fr: "Logo du bouton Démarrer", tr: "Başlat düğmesi logosu", tw: "「開始」按鈕圖示", ko: "시작 버튼 로고", uk: "Логотип кнопки «Пуск»"),
        &logos,
        cur,
        |v| {
            crate::set_opt(Opt::StartLogo, v);
            second::invalidate();
            relook(false);
        },
    )
}
