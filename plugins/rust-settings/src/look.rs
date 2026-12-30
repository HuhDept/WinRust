//! Personalization: the WinRust look (a gallery of styles, own colours, the bar) over the files in %ProgramData%\WinRust
//! that every WinRust program reads. The bar creates most of them elevated; it lets users write them (topbar/src/shared.rs),
//! an older bar does not, and then a change is refused with a note.
use super::*;
use winrust_common::style::{self as st, ALL, AUTOHIDES, CORNERS, ICON_SIZES, OPACITIES, PALS, SIDES};

mod appearance;
pub(crate) mod caelestia;
pub(crate) mod colors;
pub(crate) use appearance::{Appearance, appearance_rows};

/// The gallery: GALLERY_COLS cards a line, each line two rows tall.
pub(super) const GALLERY_COLS: usize = 4;
pub(super) const GALLERY_SLOTS: u8 = (ALL.len().div_ceil(GALLERY_COLS) * 2) as u8;
pub(super) const SWATCHES: usize = 8;
/// The looks offered for wintools: the bar's, or light / dark with Windows' apps.
const TOOLS_STYLES: [st::OwnStyle; 2] = [st::OwnStyle::Bar, st::OwnStyle::Windows];

fn write_denied_note() {
    note(t!("Этот параметр пока закрыт для записи: обновите и перезапустите панель задач WinRust.", "This setting cannot be written yet: update and restart the WinRust taskbar.", fa: "این تنظیم هنوز ذخیره نمی‌شود. نوار وظیفهٔ WinRust را به‌روزرسانی و دوباره راه‌اندازی کنید.", ar: "لا يمكن كتابة هذا الإعداد بعد: حدّث شريط مهام WinRust وأعد تشغيله.", ja: "この設定はまだ書き込めません。WinRust タスクバーを更新して再起動してください。", pt: "Ainda não é possível gravar: atualize e reinicie a barra WinRust.", zh: "暂时无法写入：请更新并重启 WinRust 任务栏。", es: "Aún no se puede guardar: actualiza y reinicia la barra de WinRust.", de: "Noch nicht speicherbar: WinRust-Taskleiste aktualisieren und neu starten.", fr: "Écriture impossible : mettez à jour et relancez la barre WinRust.", tr: "Henüz yazılamıyor: WinRust çubuğunu güncelleyip yeniden başlatın.", tw: "暫時無法寫入：請更新並重新啟動 WinRust 工作列。", ko: "아직 쓸 수 없습니다. WinRust 작업 표시줄을 업데이트하고 다시 시작하세요.", uk: "Цей параметр поки закритий для запису: оновіть і перезапустіть панель завдань WinRust.", pl: "Tego ustawienia nie można jeszcze zapisać: zaktualizuj i uruchom ponownie pasek zadań WinRust.").to_string());
}

fn aurora_switch() -> Option<bool> {
    st::atmos::current().is_none().then(glass::aurora_enabled)
}

fn terminal_switch() -> Option<bool> {
    Some(winrust_common::terminal::enabled())
}

/// The Aurora backdrop toggle, icon variant, corner and wintools theme rows on Personalization (`Op::Aurora`, `Op::Look(7..=10)`).
pub(super) fn personal_rows() -> Vec<Row> {
    fn row(label: &str, value: fn() -> String, id: u8) -> Row {
        Row::Cycle(label.into(), value, Op::Look(id))
    }
    vec![
        Row::Hint(
            Box::new(Row::Switch(
                t!("Фон «Аврора»", "Aurora background", fa: "پس‌زمینهٔ شفق قطبی", ja: "オーロラ背景", pt: "Fundo Aurora", zh: "极光背景", cs: "Pozadí Aurora", es: "Fondo Aurora", de: "Aurora-Hintergrund", fr: "Arrière-plan Aurora", tr: "Aurora arka planı", tw: "極光背景", ko: "오로라 배경", uk: "Тло «Аврора»", pl: "Tło „Zorza”").into(),
                aurora_switch,
                Op::Aurora,
            )),
            t!("Отключите для сплошного цвета фона из «Своих цветов» или темы", "Turn off for a solid background from Your colors or the theme", fa: "برای استفاده از رنگ یکدستِ پوسته یا رنگ‌های دلخواه، این گزینه را خاموش کنید", ja: "オフにするとカスタム カラーまたはテーマの単色背景になります", pt: "Desative para usar a cor sólida de Suas cores ou do tema", zh: "关闭以使用“自定义颜色”或主题的纯色背景", cs: "Vypnutím použijete plnou barvu pozadí z Vašich barev nebo motivu", es: "Desactívalo para usar un color sólido de Tus colores o del tema", de: "Ausschalten für einen einfarbigen Hintergrund aus Eigene Farben oder dem Design", fr: "Désactivez pour un fond uni issu de Vos couleurs ou du thème", tr: "Renkleriniz veya temadan düz bir arka plan için kapatın", tw: "關閉以使用「自訂色彩」或佈景主題的純色背景", ko: "끄면 사용자 색상 또는 테마의 단색 배경을 사용합니다", uk: "Вимкніть для суцільного кольору тла з «Власних кольорів» або теми", pl: "Wyłącz, aby używać jednolitego tła z Twoich kolorów lub motywu").into(),
        ),
        Row::Hint(
            Box::new(Row::Switch(
                t!("Терминал в стиле WinRust", "WinRust look in Terminal", fa: "ظاهر WinRust در پایانه", ar: "مظهر WinRust في الطرفية", ja: "ターミナルを WinRust 風に", pt: "Visual WinRust no Terminal", zh: "终端使用 WinRust 外观", cs: "Vzhled WinRust v Terminálu", es: "Estilo WinRust en Terminal", de: "WinRust-Look im Terminal", fr: "Style WinRust dans le Terminal", tr: "Terminalde WinRust görünümü", tw: "終端機使用 WinRust 外觀", ko: "터미널에 WinRust 모양 적용", uk: "Термінал у стилі WinRust", pl: "Wygląd WinRust w Terminalu").into(),
                terminal_switch,
                Op::Terminal,
            )),
            t!("Windows Terminal: цвета темы для cmd и PowerShell, логотип при открытии cmd. Перезапустите Терминал", "Windows Terminal: theme colors for cmd and PowerShell, the logo when cmd opens. Restart Terminal", fa: "پایانهٔ ویندوز: رنگ‌های پوسته برای cmd و PowerShell و نشان هنگام باز کردن cmd. پایانه را دوباره راه‌اندازی کنید", ar: "‏Windows Terminal: ألوان السمة لـ cmd وPowerShell، والشعار عند فتح cmd. أعد تشغيل الطرفية", ja: "Windows Terminal: cmd と PowerShell にテーマの色を適用し、cmd を開くとロゴを表示します。ターミナルを再起動してください", pt: "Windows Terminal: cores do tema no cmd e no PowerShell, o logotipo ao abrir o cmd. Reinicie o Terminal", zh: "Windows 终端：为 cmd 和 PowerShell 使用主题颜色，打开 cmd 时显示徽标。请重启终端", cs: "Windows Terminal: barvy motivu pro cmd a PowerShell, logo při otevření cmd. Restartujte Terminál", es: "Windows Terminal: colores del tema para cmd y PowerShell, el logotipo al abrir cmd. Reinicia Terminal", de: "Windows Terminal: Designfarben für cmd und PowerShell, das Logo beim Öffnen von cmd. Terminal neu starten", fr: "Windows Terminal : couleurs du thème pour cmd et PowerShell, le logo à l’ouverture de cmd. Redémarrez le Terminal", tr: "Windows Terminal: cmd ve PowerShell için tema renkleri, cmd açılınca logo. Terminali yeniden başlatın", tw: "Windows 終端機：為 cmd 和 PowerShell 套用佈景主題色彩，開啟 cmd 時顯示標誌。請重新啟動終端機", ko: "Windows 터미널: cmd와 PowerShell에 테마 색을 적용하고 cmd를 열면 로고를 표시합니다. 터미널을 다시 시작하세요", uk: "Windows Terminal: кольори теми для cmd і PowerShell, логотип під час відкриття cmd. Перезапустіть Термінал", pl: "Windows Terminal: kolory motywu dla cmd i PowerShell, logo przy otwieraniu cmd. Uruchom Terminal ponownie").into(),
        ),
        rows::hinted(row(t!("Значки программ", "App icons", fa: "نماد برنامه‌ها", ar: "أيقونات التطبيقات", ja: "アプリのアイコン", pt: "Ícones dos aplicativos", zh: "应用图标", es: "Iconos de las apps", de: "App-Symbole", fr: "Icônes des applications", tr: "Uygulama simgeleri", tw: "應用程式圖示", ko: "앱 아이콘", uk: "Значки програм", pl: "Ikony aplikacji"), value::<7>, 7),
            t!("Стиль значков WinRust на панели задач и в окнах программ", "Icon style used across WinRust tools and the taskbar", fa: "سبک نمادهای ابزارهای WinRust و نوار وظیفه", ar: "نمط الأيقونات المستخدم في أدوات WinRust وشريط المهام", ja: "WinRust ツールとタスクバーで使用するアイコンのスタイル", pt: "Estilo dos ícones usados nas ferramentas WinRust e na barra de tarefas", zh: "WinRust 工具和任务栏使用的图标样式", es: "Estilo de iconos usado en las herramientas de WinRust y la barra de tareas", de: "Symbolstil für WinRust-Tools und die Taskleiste", fr: "Style d’icônes utilisé dans les outils WinRust et la barre des tâches", tr: "WinRust araçlarında ve görev çubuğunda kullanılan simge stili", tw: "WinRust 工具與工作列所使用的圖示樣式", ko: "WinRust 도구 및 작업 표시줄에 사용되는 아이콘 스타일", uk: "Стиль значків WinRust на панелі завдань і в інструментах", pl: "Styl ikon używany w narzędziach WinRust i na pasku zadań")),
        row(t!("Значок Rust Explorer", "Rust Explorer icon", fa: "نماد کاوشگر Rust", ar: "أيقونة Rust Explorer", ja: "Rust Explorer のアイコン", pt: "Ícone do Rust Explorer", zh: "Rust Explorer 图标", es: "Icono de Rust Explorer", de: "Rust-Explorer-Symbol", fr: "Icône de Rust Explorer", tr: "Rust Explorer simgesi", tw: "Rust Explorer 圖示", ko: "Rust Explorer 아이콘", uk: "Значок Rust Explorer", pl: "Ikona Rust Explorera"), value::<10>, 10),
        rows::hinted(row(t!("Углы", "Corners", fa: "گوشه‌ها", ar: "الزوايا", ja: "角の形", pt: "Cantos", zh: "边角", es: "Esquinas", de: "Ecken", fr: "Coins", tr: "Köşeler", tw: "邊角", ko: "모서리", uk: "Кути", pl: "Narożniki"), value::<8>, 8),
            t!("Скругление углов панели задач, меню и окон WinRust", "Corner rounding for the taskbar, popups, and WinRust windows", fa: "گردی گوشه‌های نوار وظیفه، پنجره‌های بازشو و پنجره‌های WinRust", ar: "تدوير الزوايا لشريط المهام والقوائم المنبثقة ونوافذ WinRust", ja: "タスクバー、ポップアップ、WinRust ウィンドウの角の丸み", pt: "Arredondamento dos cantos da barra de tarefas, popups e janelas WinRust", zh: "任务栏、弹出菜单和 WinRust 窗口的边角圆度", es: "Redondeo de esquinas para la barra de tareas, menús y ventanas de WinRust", de: "Eckenrundung für Taskleiste, Popups und WinRust-Fenster", fr: "Arrondi des coins pour la barre des tâches, les menus et les fenêtres WinRust", tr: "Görev çubuğu, açılır menüler ve WinRust pencereleri için köşe yuvarlama", tw: "工作列、快顯功能表與 WinRust 視窗的邊角圓度", ko: "작업 표시줄, 팝업 및 WinRust 창의 모서리 둥글기", uk: "Заокруглення кутів панелі завдань, спливних меню та вікон WinRust", pl: "Zaokrąglenie narożników paska zadań, wyskakujących menu i okien WinRust")),
        rows::hinted(row(t!("Тема Блокнота и других инструментов", "Theme of Notepad and the other tools", fa: "پوستهٔ دفترچه یادداشت و ابزارهای دیگر", ar: "سمة المفكرة والأدوات الأخرى", ja: "メモ帳などのツールのテーマ", pt: "Tema do Bloco de Notas e das outras ferramentas", zh: "记事本等工具的主题", es: "Tema del Bloc de notas y las demás herramientas", de: "Design des Editors und der anderen Tools", fr: "Thème du Bloc-notes et des autres outils", tr: "Not Defteri ve diğer araçların teması", tw: "記事本等工具的佈景主題", ko: "메모장 및 기타 도구의 테마", uk: "Тема Блокнота та інших інструментів", pl: "Motyw Notatnika i innych narzędzi"), value::<9>, 9),
            t!("Повторять стиль панели WinRust или следовать светлой/тёмной теме Windows", "Match the WinRust bar style or follow Windows light/dark app theme", fa: "هماهنگی با سبک نوار WinRust یا پیروی از پوستهٔ روشن یا تیرهٔ برنامه‌های ویندوز", ar: "يطابق نمط شريط WinRust أو يتبع سمة تطبيقات Windows الفاتحة/الداكنة", ja: "WinRust バーのスタイルに合わせるか、Windows のライト/ダーク設定に従います", pt: "Seguir o estilo da barra WinRust ou o tema claro/escuro do Windows", zh: "匹配 WinRust 任务栏风格，或跟随 Windows 浅色/深色应用主题", es: "Coincidir con el estilo de la barra WinRust o seguir el tema claro/oscuro de Windows", de: "An den WinRust-Leistenstil anpassen oder dem hellen/dunklen Windows-Design folgen", fr: "Suivre le style de la barre WinRust ou le thème clair/sombre de Windows", tr: "WinRust çubuk stiline uyar veya Windows açık/koyu uygulama temasını izler", tw: "套用 WinRust 工作列風格，或跟隨 Windows 淺色/深色應用程式佈景主題", ko: "WinRust 바 스타일에 맞추거나 Windows 밝은/어두운 앱 테마를 따릅니다", uk: "Повторювати стиль панелі WinRust або слідувати світлій/темній темі Windows", pl: "Dopasuj do stylu paska WinRust lub użyj jasnego/ciemnego motywu Windows")),
    ]
}

pub(super) fn topbar_hwnd() -> HWND {
    unsafe { FindWindowW(wide("topbar").as_ptr(), wide("topbar").as_ptr()) }
}

/// Core taskbar rows: shared %ProgramData%\WinRust settings (`Op::Look(0..=6)`) and opaque-on-maximized (`Op::BarFlag(109)`).
pub(super) fn topbar_core_rows() -> Vec<Row> {
    fn row(label: &str, value: fn() -> String, id: u8) -> Row {
        Row::Cycle(label.into(), value, Op::Look(id))
    }
    let hinted = |r: Row, h: &str| Row::Hint(Box::new(r), h.into());
    vec![
        Row::Header(t!("Положение панели задач", "Taskbar position", fa: "موقعیت نوار وظیفه", ar: "موضع شريط المهام", ja: "タスクバーの位置", pt: "Posição da barra", zh: "任务栏位置", es: "Posición de la barra", tw: "工作列位置", uk: "Положення панелі завдань", fr: "Position de la barre des tâches", de: "Position der Taskleiste", tr: "Görev çubuğunun konumu", pl: "Położenie paska zadań").into()),
        Row::BarPosition(0),
        Row::BarPosition(1),
        Row::Header(t!("Внешний вид и поведение", "Appearance & behavior", fa: "ظاهر و رفتار", ar: "المظهر والسلوك", ja: "外観と動作", pt: "Aparência e comportamento", zh: "外观与行为", es: "Apariencia y comportamiento", tw: "外觀與行為", uk: "Вигляд і поведінка", fr: "Apparence et comportement", de: "Aussehen und Verhalten", tr: "Görünüm ve davranış", pl: "Wygląd i zachowanie").into()),
        hinted(row(t!("Прятать панель, пока она не нужна", "Hide the bar until needed", fa: "پنهان کردن نوار تا هنگام نیاز", ar: "إخفاء الشريط حتى الحاجة إليه", ja: "必要なときだけバーを表示", pt: "Esconder a barra até ser necessária", zh: "不用时隐藏任务栏", es: "Ocultar la barra hasta que haga falta", de: "Leiste ausblenden, bis sie gebraucht wird", fr: "Masquer la barre jusqu’à ce qu’elle soit nécessaire", tr: "Gerekene kadar çubuğu gizle", tw: "不使用時自動隱藏工作列", ko: "필요할 때까지 작업 표시줄 숨기기", uk: "Ховати панель, доки вона не потрібна", pl: "Ukrywaj pasek, gdy nie jest potrzebny"), value::<1>, 1),
            t!("«Под окном» скрывает панель, только когда окно её перекрывает", "Under windows hides the bar only when a window overlaps it", fa: "گزینهٔ «زیر پنجره‌ها» نوار را فقط وقتی پنهان می‌کند که پنجره‌ای روی آن قرار بگیرد", ar: "خيار «أسفل النوافذ» يخفي الشريط فقط عندما تتداخل معه نافذة", zh: "“被遮挡时”仅在窗口覆盖任务栏时隐藏", tw: "「被遮擋時」僅在視窗遮住工作列時隱藏", es: "Bajo ventanas oculta la barra solo cuando una ventana la cubre", ja: "「重なる時」はウィンドウが重なったときだけ隠します", pt: "Sob janelas oculta a barra só quando uma janela a cobre", uk: "«Під вікном» ховає панель, лише коли вікно її перекриває", fr: "« Sous les fenêtres » ne masque la barre que si une fenêtre la recouvre", de: "„Unter Fenstern“ blendet die Leiste nur aus, wenn ein Fenster sie überdeckt", tr: "\"Pencerelerin altında\" çubuğu yalnızca bir pencere üstüne gelince gizler", pl: "„Pod oknami” ukrywa pasek tylko wtedy, gdy zachodzi na niego okno")),
        row(t!("Размер панели", "Bar size", fa: "اندازهٔ نوار", ar: "حجم الشريط", ja: "バーのサイズ", pt: "Tamanho da barra", zh: "任务栏大小", es: "Tamaño de la barra", de: "Größe der Leiste", fr: "Taille de la barre", tr: "Çubuk boyutu", tw: "工作列大小", ko: "작업 표시줄 크기", uk: "Розмір панелі", pl: "Rozmiar paska"), value::<2>, 2),
        hinted(row(t!("Размер значков", "Icon size", fa: "اندازهٔ نمادها", ar: "حجم الأيقونة", ja: "アイコンのサイズ", pt: "Tamanho dos ícones", zh: "图标大小", es: "Tamaño de los iconos", de: "Symbolgröße", fr: "Taille des icônes", tr: "Simge boyutu", tw: "圖示大小", ko: "아이콘 크기", uk: "Розмір значків", pl: "Rozmiar ikon"), value::<3>, 3),
            t!("Масштабирует все значки панели в процентах", "Scales all bar icons as a percentage", fa: "تغییر اندازهٔ همهٔ نمادهای نوار بر اساس درصد", ar: "يغيّر حجم جميع أيقونات الشريط بنسبة مئوية", zh: "按百分比缩放任务栏中的所有图标", tw: "依百分比縮放工作列中的所有圖示", es: "Escala todos los iconos de la barra en porcentaje", ja: "バー上のすべてのアイコンを倍率で調整します", pt: "Dimensiona todos os ícones da barra em porcentagem", uk: "Масштабує всі значки панелі у відсотках", fr: "Agrandit ou réduit toutes les icônes de la barre, en pourcentage", de: "Skaliert alle Symbole der Leiste in Prozent", tr: "Çubuktaki tüm simgeleri yüzde olarak ölçekler", pl: "Skaluje procentowo wszystkie ikony paska")),
        row(t!("Непрозрачность панели", "Bar opacity", fa: "کدری نوار", ar: "عتامة الشريط", ja: "バーの不透明度", pt: "Opacidade da barra", zh: "任务栏不透明度", es: "Opacidad de la barra", de: "Deckkraft der Leiste", fr: "Opacité de la barre", tr: "Çubuk opaklığı", tw: "工作列不透明度", ko: "작업 표시줄 불투명도", uk: "Непрозорість панелі", pl: "Krycie paska"), value::<4>, 4),
        hinted(Row::Switch(t!("Непрозрачная панель при развёрнутом окне", "Opaque when a window is maximized", fa: "مات شدن هنگام بیشینه بودن پنجره", ar: "معتمة عند تكبير نافذة", ja: "ウィンドウ最大化時は不透明にする", pt: "Opaca com janela maximizada", zh: "窗口最大化时不透明", cs: "Neprůhledná při maximalizovaném okně", es: "Opaca al maximizar una ventana", de: "Deckend bei maximiertem Fenster", fr: "Opaque lorsqu’une fenêtre est agrandie", tr: "Pencere ekranı kapladığında opak", tw: "視窗最大化時不透明", ko: "창이 최대화되면 불투명하게", uk: "Непрозора панель при розгорнутому вікні", pl: "Nieprzezroczysty przy zmaksymalizowanym oknie").into(), topbar_opts::flag_fn::<109>, Op::BarFlag(109)), t!("Панель становится полностью непрозрачной, пока на её мониторе развёрнуто окно", "Turns the bar fully opaque while a window is maximized on its monitor", fa: "وقتی پنجره‌ای روی نمایشگر نوار بیشینه شود، نوار را کاملاً مات می‌کند", ar: "يجعل الشريط معتمًا بالكامل عند تكبير نافذة على شاشته", ja: "そのモニターでウィンドウが最大化されている間、バーを完全に不透明にします", pt: "Torna a barra totalmente opaca enquanto uma janela estiver maximizada no monitor", zh: "当该显示器上有窗口最大化时，任务栏变为完全不透明", cs: "Při maximalizovaném okně na daném monitoru je panel zcela neprůhledný", es: "Hace la barra totalmente opaca mientras haya una ventana maximizada en ese monitor", de: "Macht die Leiste vollständig deckend, solange auf diesem Monitor ein Fenster maximiert ist", fr: "Rend la barre totalement opaque tant qu’une fenêtre est agrandie sur cet écran", tr: "Bu ekranda bir pencere ekranı kapladığında çubuğu tamamen opak yapar", tw: "當該顯示器上有視窗最大化時，工作列變為完全不透明", ko: "해당 모니터에서 창이 최대화되어 있는 동안 작업 표시줄을 완전히 불투명하게 표시합니다", uk: "Робить панель повністю непрозорою, доки на її моніторі розгорнуте вікно", pl: "Czyni pasek w pełni nieprzezroczystym, gdy na tym monitorze jest zmaksymalizowane okno")),
        hinted(Row::Switch(t!("Скрыть линию перед областью уведомлений", "Hide the line before the tray", fa: "پنهان کردن خط پیش از ناحیهٔ اعلان", ar: "إخفاء الخط قبل علبة النظام", ja: "トレイの前の線を隠す", pt: "Ocultar a linha antes da bandeja", zh: "隐藏托盘前的分隔线", cs: "Skrýt čáru před oznamovací oblastí", es: "Ocultar la línea antes de la bandeja", de: "Linie vor dem Infobereich ausblenden", fr: "Masquer le trait avant la zone de notification", tr: "Tepsiden önceki çizgiyi gizle", tw: "隱藏系統匣前的分隔線", ko: "트레이 앞의 선 숨기기", uk: "Приховати лінію перед областю сповіщень", pl: "Ukryj linię przed zasobnikiem").into(), topbar_opts::flag_fn::<110>, Op::BarFlag(110)), t!("Убирает тонкую линию между кнопками программ и значками в трее", "Removes the thin line between the app buttons and the tray icons", fa: "خط باریک بین دکمه‌های برنامه و نمادهای ناحیهٔ اعلان را پنهان می‌کند", ar: "يزيل الخط الرفيع بين أزرار التطبيقات وأيقونات علبة النظام", ja: "アプリのボタンとトレイ アイコンの間の細い線を消します", pt: "Remove a linha fina entre os botões dos aplicativos e os ícones da bandeja", zh: "移除应用按钮与托盘图标之间的细线", cs: "Odstraní tenkou čáru mezi tlačítky aplikací a ikonami v oznamovací oblasti", es: "Quita la línea fina entre los botones de las apps y los iconos de la bandeja", de: "Entfernt die feine Linie zwischen den App-Schaltflächen und den Symbolen im Infobereich", fr: "Retire le trait fin entre les boutons des applications et les icônes de la zone de notification", tr: "Uygulama düğmeleri ile tepsi simgeleri arasındaki ince çizgiyi kaldırır", tw: "移除應用程式按鈕與系統匣圖示之間的細線", ko: "앱 버튼과 트레이 아이콘 사이의 가는 선을 없앱니다", uk: "Прибирає тонку лінію між кнопками програм і значками в треї", pl: "Usuwa cienką linię między przyciskami aplikacji a ikonami w zasobniku")),
        row(t!("Кнопки программ", "App buttons", fa: "دکمه‌های برنامه‌ها", ar: "أزرار التطبيقات", ja: "アプリのボタン", pt: "Botões dos aplicativos", zh: "应用按钮", es: "Botones de las apps", de: "App-Schaltflächen", fr: "Boutons des applications", tr: "Uygulama düğmeleri", tw: "應用程式按鈕", ko: "앱 버튼", uk: "Кнопки програм", pl: "Przyciski aplikacji"), value::<5>, 5),
        row(t!("Кнопка Пуск", "Start button", fa: "دکمهٔ شروع", ar: "زر ابدأ", ja: "スタート ボタン", pt: "Botão Iniciar", zh: "开始按钮", es: "Botón Inicio", de: "Start-Schaltfläche", fr: "Bouton Démarrer", tr: "Başlat düğmesi", tw: "「開始」按鈕", ko: "시작 버튼", uk: "Кнопка «Пуск»", pl: "Przycisk Start"), value::<6>, 6),
    ]
}

fn value<const N: u8>() -> String {
    let (mut list, cur) = choices(N);
    cur.filter(|&i| i < list.len()).map(|i| list.swap_remove(i)).unwrap_or_default()
}

/// The values of bar setting `id` and the current one.
pub(super) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    let off = || t!("Нет", "Off", fa: "خاموش", ar: "إيقاف", ja: "オフ", pt: "Não", zh: "关闭", es: "No", de: "Aus", fr: "Non", tr: "Kapalı", tw: "關閉", ko: "끔", uk: "Вимк.", pl: "Wył.").to_string();
    let always = || t!("Всегда", "Always", fa: "همیشه", ar: "دائمًا", ja: "常に", pt: "Sempre", zh: "始终", es: "Siempre", de: "Immer", fr: "Toujours", tr: "Her zaman", tw: "一律", ko: "항상", uk: "Завжди", pl: "Zawsze").to_string();
    let pct = |v: &[u8]| v.iter().map(|v| format!("{v} %")).collect::<Vec<_>>();
    match id {
        0 => (vec![
            t!("Снизу", "Bottom", fa: "پایین", ar: "الأسفل", ja: "下", pt: "Embaixo", zh: "底部", es: "Abajo", de: "Unten", fr: "Bas", tr: "Alt", tw: "底部", ko: "아래", uk: "Знизу", pl: "Dół").into(),
            t!("Сверху", "Top", fa: "بالا", ar: "الأعلى", ja: "上", pt: "Em cima", zh: "顶部", es: "Arriba", de: "Oben", fr: "Haut", tr: "Üst", tw: "頂端", ko: "위", uk: "Зверху", pl: "Góra").into(),
            t!("Слева", "Left", fa: "چپ", ar: "اليسار", ja: "左", pt: "Esquerda", zh: "左侧", es: "Izquierda", de: "Links", fr: "Gauche", tr: "Sol", tw: "左側", ko: "왼쪽", uk: "Ліворуч", pl: "Lewo").into(),
            t!("Справа", "Right", fa: "راست", ar: "اليمين", ja: "右", pt: "Direita", zh: "右侧", es: "Derecha", de: "Rechts", fr: "Droite", tr: "Sağ", tw: "右側", ko: "오른쪽", uk: "Праворуч", pl: "Prawo").into(),
        ], SIDES.iter().position(|&s| s == if st::tiling_top() { st::Side::Top } else { st::side() })),
        1 => (vec![off(), t!("Под окном", "Under windows", fa: "زیر پنجره‌ها", ar: "أسفل النوافذ", ja: "重なる時", pt: "Sob janelas", zh: "被遮挡时", es: "Bajo ventanas", de: "Unter Fenstern", fr: "Sous fenêtre", tr: "Pencerede", tw: "被遮擋時", ko: "창에 가릴 때", uk: "Під вікном", pl: "Pod oknami").into(), always()], AUTOHIDES.iter().position(|&h| h == st::autohide_mode())),
        2 => (vec![
            t!("Очень маленькая", "Very small", fa: "خیلی کوچک", ar: "صغير جدًا", ja: "極小", pt: "Muito pequena", zh: "极小", es: "Muy pequeña", de: "Sehr klein", fr: "Très petit", tr: "Çok küçük", tw: "極小", ko: "아주 작게", uk: "Дуже мала", pl: "Bardzo mały").into(),
            t!("Маленькая", "Small", fa: "کوچک", ar: "صغير", ja: "小", pt: "Pequena", zh: "小", es: "Pequeña", de: "Klein", fr: "Petit", tr: "Küçük", tw: "小", ko: "작게", uk: "Мала", pl: "Mały").into(),
            t!("Обычная", "Normal", fa: "عادی", ar: "عادي", ja: "通常", pt: "Normal", zh: "正常", es: "Normal", tw: "標準", ko: "보통", uk: "Звичайна", fr: "Normal", de: "Normal", tr: "Normal", pl: "Normalny").into(),
            t!("Большая", "Large", fa: "بزرگ", ar: "كبير", ja: "大", pt: "Grande", zh: "大", es: "Grande", de: "Groß", fr: "Grand", tr: "Büyük", tw: "大", ko: "크게", uk: "Велика", pl: "Duży").into(),
        ], st::BAR_SIZES.iter().position(|&v| v == st::bar_size())),
        3 => (pct(&ICON_SIZES), ICON_SIZES.iter().position(|&v| v == st::icon_size())),
        4 => (pct(&OPACITIES), OPACITIES.iter().position(|&v| v == st::bar_opacity())),
        5 => (vec![t!("По центру", "Centered", fa: "وسط‌چین", ar: "في الوسط", ja: "中央", pt: "No centro", zh: "居中", es: "Al centro", de: "Zentriert", fr: "Au centre", tr: "Ortada", tw: "置中", ko: "가운데", uk: "По центру", pl: "Wyśrodkowane").into(), t!("Слева", "Left", fa: "چپ", ar: "اليسار", ja: "左", pt: "Esquerda", zh: "左侧", es: "Izquierda", de: "Links", fr: "Gauche", tr: "Sol", tw: "左側", ko: "왼쪽", uk: "Ліворуч", pl: "Lewo").into()], Some(st::align_left() as usize)),
        7 => (vec![
            t!("A: стекло", "A: glass", fa: "A: شیشه‌ای", ar: "A: زجاجي", ja: "A: ガラス", pt: "A: vidro", zh: "A：玻璃", es: "A: cristal", de: "A: Glas", fr: "A : verre", tr: "A: cam", tw: "A：玻璃", ko: "A: 유리", uk: "A: скло", pl: "A: szkło").into(),
            t!("B: плитки", "B: tiles", fa: "B: کاشی‌ها", ar: "B: مربعات", ja: "B: タイル", pt: "B: blocos", zh: "B：磁贴", es: "B: mosaicos", de: "B: Kacheln", fr: "B : tuiles", tr: "B: karolar", tw: "B：磚", ko: "B: 타일", uk: "B: плитки", pl: "B: kafelki").into(),
            t!("C: грани", "C: bevel", fa: "C: لبهٔ برجسته", ar: "C: مشطوف", ja: "C: 面取り", pt: "C: chanfro", zh: "C：斜角", es: "C: bisel", de: "C: Fase", fr: "C : biseau", tr: "C: pah", tw: "C：斜角", ko: "C: 베벨", uk: "C: грані", pl: "C: fazowanie").into(),
        ], Some(winrust_common::icons::variant() as usize)),
        10 => (vec![
            t!("WinRust", "WinRust", fa: "WinRust", ar: "WinRust", ja: "WinRust", pt: "WinRust", zh: "WinRust", es: "WinRust", de: "WinRust", fr: "WinRust", tr: "WinRust", tw: "WinRust", ko: "WinRust", uk: "WinRust", pl: "WinRust").into(),
            t!("Синяя папка", "Blue folder", fa: "پوشهٔ آبی", ar: "مجلد أزرق", ja: "青いフォルダー", pt: "Pasta azul", zh: "蓝色文件夹", es: "Carpeta azul", de: "Blauer Ordner", fr: "Dossier bleu", tr: "Mavi klasör", tw: "藍色資料夾", ko: "파란 폴더", uk: "Синя тека", pl: "Niebieski folder").into(),
            t!("Как в Windows", "Like Windows", fa: "مانند ویندوز", ar: "مثل Windows", ja: "Windows と同じ", pt: "Como no Windows", zh: "与 Windows 相同", es: "Como en Windows", de: "Wie Windows", fr: "Comme Windows", tr: "Windows gibi", tw: "與 Windows 相同", ko: "Windows처럼", uk: "Як у Windows", pl: "Jak w Windows").into(),
        ], Some(winrust_common::icons::explorer_look() as usize)),
        8 => (vec![
            t!("Как в стиле", "As in the style", fa: "مطابق سبک", ar: "كما في النمط", ja: "スタイルに合わせる", pt: "Conforme o estilo", zh: "跟随风格", es: "Según el estilo", de: "Wie im Stil", fr: "Selon le style", tr: "Stile göre", tw: "依風格", ko: "스타일에 따름", uk: "Як у стилі", pl: "Jak w stylu").into(),
            t!("Скруглённые", "Rounded", fa: "گرد", ar: "مستديرة", ja: "丸い", pt: "Arredondados", zh: "圆角", es: "Redondeadas", de: "Abgerundet", fr: "Arrondis", tr: "Yuvarlak", tw: "圓角", ko: "둥글게", uk: "Заокруглені", pl: "Zaokrąglone").into(),
            t!("Прямые", "Square", fa: "گوشه‌دار", ar: "مربعة", ja: "四角い", pt: "Retos", zh: "直角", es: "Rectas", de: "Eckig", fr: "Droits", tr: "Köşeli", tw: "直角", ko: "각지게", uk: "Прямі", pl: "Proste").into(),
        ], CORNERS.iter().position(|&c| c == st::corners())),
        9 => (vec![
            t!("Как у панели", "Same as the bar", fa: "مانند نوار", ar: "مثل الشريط", ja: "バーと同じ", pt: "Igual à barra", zh: "与任务栏相同", es: "Igual que la barra", de: "Wie die Leiste", fr: "Comme la barre", tr: "Çubukla aynı", tw: "與工作列相同", ko: "작업 표시줄과 동일", uk: "Як у панелі", pl: "Taki sam jak pasek").into(),
            t!("Как у приложений Windows (светлая или тёмная)", "Like Windows apps (light or dark)", fa: "مانند برنامه‌های ویندوز (روشن یا تیره)", ar: "مثل تطبيقات Windows (فاتحة أو داكنة)", ja: "Windows のアプリ モードに合わせる (ライト / ダーク)", pt: "Como os aplicativos do Windows (claro ou escuro)", zh: "跟随 Windows 应用模式（浅色或深色）", es: "Como las aplicaciones de Windows (claro u oscuro)", de: "Wie Windows-Apps (hell oder dunkel)", fr: "Comme les applications Windows (clair ou sombre)", tr: "Windows uygulamaları gibi (açık veya koyu)", tw: "跟隨 Windows 應用程式模式（淺色或深色）", ko: "Windows 앱 모드에 맞춤(밝게 또는 어둡게)", uk: "Як у програм Windows (світла або темна)", pl: "Jak aplikacje Windows (jasny lub ciemny)").into(),
        ], TOOLS_STYLES.iter().position(|&s| s == st::tools_style())),
        _ => (vec![t!("Вместе с программами", "With the apps", fa: "کنار برنامه‌ها", ar: "مع التطبيقات", ja: "アプリと一緒", pt: "Com os aplicativos", zh: "与应用在一起", es: "Con las apps", de: "Bei den Apps", fr: "Avec les applications", tr: "Uygulamalarla", tw: "與應用程式一起", ko: "앱과 함께", uk: "Разом із програмами", pl: "Razem z aplikacjami").into(), t!("В самом углу", "In the corner", fa: "در گوشه", ar: "في الزاوية", ja: "隅に配置", pt: "No canto", zh: "放在角落", es: "En la esquina", de: "In der Ecke", fr: "Dans le coin", tr: "Köşede", tw: "放在角落", ko: "모서리", uk: "У самому кутку", pl: "W narożniku").into()], Some(st::start_left() as usize)),
    }
}

pub(super) fn choose(id: u8, i: usize) {
    let res = match id {
        0 => SIDES.get(i).copied().map_or(Ok(()), st::try_set_side),
        1 => AUTOHIDES.get(i).copied().map_or(Ok(()), st::try_set_autohide_mode),
        2 => st::BAR_SIZES.get(i).copied().map_or(Ok(()), st::try_set_bar_size),
        3 => ICON_SIZES.get(i).copied().map_or(Ok(()), st::try_set_icon_size),
        4 => OPACITIES.get(i).copied().map_or(Ok(()), st::try_set_bar_opacity),
        5 => st::try_set_align_left(i == 1),
        6 => st::try_set_start_left(i == 1),
        7 => winrust_common::icons::try_set_variant(i as u8),
        10 => winrust_common::icons::try_set_explorer_look(i as u8),
        8 => CORNERS.get(i).copied().map_or(Ok(()), st::try_set_corners),
        9 => TOOLS_STYLES.get(i).copied().map_or(Ok(()), st::try_set_tools_style),
        _ => return,
    };
    if res.is_err() {
        write_denied_note();
    } else {
        st::broadcast();
    }
}

/// The column of `n` under `x` in a band from `left` to `right`.
pub(super) fn column(x: i32, left: i32, right: i32, n: usize) -> Option<usize> {
    (x >= left && x < right).then(|| ((x - left) as i64 * n as i64 / (right - left) as i64) as usize)
}

// Keep the cards in the same row model as scrolling, search and hit testing.
// The first slot's presence is the only expansion state.
fn set_gallery(rows: &mut Vec<Row>, show: Option<bool>) -> Option<usize> {
    let i = rows.iter().position(|row| matches!(row, Row::Cycle(_, _, Op::Gallery)))?;
    let start = i + 1;
    let slots = rows[start..].iter().take_while(|r| matches!(r, Row::Styles(_))).count();
    let expand = show.unwrap_or(slots == 0);
    if expand && slots == 0 {
        rows.splice(start..start, (0..GALLERY_SLOTS).map(Row::Styles));
    } else if !expand && slots > 0 {
        rows.drain(start..start + slots);
    }
    Some(i)
}

pub(super) fn gallery(show: Option<bool>) {
    APP.with_borrow_mut(|a| {
        let Some(page) = a.pages.get_mut(a.page) else { return };
        let Some(i) = set_gallery(&mut page.rows, show) else { return };
        // A card can be selected after scrolling past the launcher. Keep the theme above it visible.
        a.scroll = a.scroll.min(i.saturating_sub(1) as i32 * ROW_H);
        (a.hover, a.keyed, a.found, a.armed) = (None, None, None, None);
    });
    fx::FX.with_borrow_mut(|f| f.jump());
}

/// A click on the gallery's row `slot`.
pub(super) fn pick_style(x: i32, left: i32, right: i32, slot: u8) {
    let card = column(x, left, right, GALLERY_COLS).map(|c| slot as usize / 2 * GALLERY_COLS + c);
    if let Some(&s) = card.and_then(|i| ALL.get(i)) {
        if st::try_set_style(s).is_err() {
            write_denied_note();
        } else {
            gallery(Some(false));
        }
    }
}

/// A click on a colour circle: Windows' colour dialog, starting at the colour shown.
pub(super) unsafe fn pick_color(hwnd: HWND, x: i32, left: i32, right: i32) {
    let Some(i) = column(x, left, right, SWATCHES) else { return };
    if appearance::colors_locked() { return; }
    if !st::is_writable("colors.txt") {
        write_denied_note();
        return;
    }
    if sys::pick_color(hwnd, shown()[i]).is_some_and(|c| st::try_set_custom_color(i, Some(c)).is_err()) {
        write_denied_note();
    }
}

pub(super) fn reset_colors() {
    if appearance::colors_locked() { return; }
    if st::try_reset_custom().is_err() {
        write_denied_note();
    }
}

fn shown() -> [u32; SWATCHES] {
    let p = st::pal();
    [p.bg, p.line, p.hover, p.active, p.accent, p.text, p.dim, st::icon_ink()]
}

fn color_name(i: usize) -> &'static str {
    match i {
        0 => t!("Фон", "Background", fa: "پس‌زمینه", ar: "الخلفية", ja: "背景", pt: "Fundo", zh: "背景", es: "Fondo", de: "Hintergrund", fr: "Arrière-plan", tr: "Arka plan", tw: "背景", ko: "배경", uk: "Тло", pl: "Tło"),
        1 => t!("Линии", "Lines", fa: "خط‌ها", ar: "خطوط", ja: "線", pt: "Linhas", zh: "线条", es: "Líneas", de: "Linien", fr: "Lignes", tr: "Çizgiler", tw: "線條", ko: "선", uk: "Лінії", pl: "Linie"),
        2 => t!("Наведение", "Hover", fa: "زیر نشانگر", ar: "عند التمرير", ja: "ホバー", pt: "Passar o mouse", zh: "悬停", es: "Al pasar", fr: "Survol", tr: "Üzerinde", tw: "滑鼠停留時", ko: "마우스 오버", uk: "Наведення", de: "Darüberfahren", pl: "Najechanie"),
        3 => t!("Нажатие", "Pressed", fa: "هنگام فشردن", ar: "مضغوط", ja: "押下", pt: "Pressionado", zh: "按下", es: "Presionado", de: "Gedrückt", fr: "Enfoncé", tr: "Basılı", tw: "按下", ko: "눌림", uk: "Натискання", pl: "Naciśnięcie"),
        4 => t!("Акцент", "Accent", fa: "رنگ تأکیدی", ar: "لون التمييز", ja: "アクセント", pt: "Destaque", zh: "强调色", es: "Énfasis", de: "Akzent", fr: "Accent", tr: "Vurgu", tw: "強調色", ko: "강조색", uk: "Акцент", pl: "Akcent"),
        5 => t!("Текст", "Text", fa: "متن", ar: "النص", ja: "テキスト", pt: "Texto", zh: "文本", es: "Texto", fr: "Texte", tr: "Metin", tw: "文字", ko: "텍스트", uk: "Текст", de: "Text", pl: "Tekst"),
        6 => t!("Подписи", "Captions", fa: "عنوان‌ها", ar: "التسميات", ja: "補助テキスト", pt: "Legendas", zh: "次要文本", es: "Secundario", de: "Nebentext", fr: "Secondaire", tr: "İkincil", tw: "次要文字", ko: "보조 텍스트", uk: "Підписи", pl: "Podpisy"),
        _ => t!("Значки", "Icons", fa: "نمادها", ar: "الأيقونات", ja: "アイコン", pt: "Ícones", zh: "图标", cs: "Ikony", es: "Iconos", de: "Symbole", fr: "Icônes", tr: "Simgeler", tw: "圖示", ko: "아이콘", uk: "Значки", pl: "Ikony"),
    }
}

/// One card of the gallery in `r`: a little screen in the style's own colours, its name under it, a ring around the current one.
pub(super) unsafe fn card(dc: HDC, ink: &mut Ink, r: RECT, i: usize, t: &Theme, dpi: i32) {
    let Some(&s) = ALL.get(i) else { return };
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let pal = if s == st::Style::Mac && st::mac_light() { &st::MAC_LIGHT } else { &PALS[i] };
    let corner = |v: i32| if s.square() { 0 } else { p(v) * 2 };
    let inset = |r: RECT, d: i32| RECT { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d };
    let view = RECT { left: r.left + p(8), top: r.top + p(8), right: r.right - p(8), bottom: r.top + p(76) };
    unsafe {
        if s == st::style() {
            draw::shape(dc, inset(view, -p(3)), t.accent, corner(11));
            draw::shape(dc, inset(view, -p(1)), t.card, corner(9));
        }
        draw::shape(dc, view, pal.bg, corner(8));
        let line = |top: i32, w: i32, h: i32, c: u32| draw::shape(dc, RECT { left: view.left + p(10), top: view.top + p(top), right: view.left + p(10) + w, bottom: view.top + p(top + h) }, c, corner(2));
        let w = view.right - view.left - p(20);
        line(10, w * 2 / 3, 6, pal.text);
        line(22, w / 2, 4, pal.dim);
        line(33, w, 8, pal.hover);
        // the bar at the bottom with its buttons
        let bar = RECT { left: view.left + p(5), top: view.bottom - p(17), right: view.right - p(5), bottom: view.bottom - p(5) };
        draw::shape(dc, bar, pal.active, corner(5));
        for (k, c) in [pal.accent, pal.text, pal.dim, pal.line].into_iter().enumerate() {
            let x = (bar.left + bar.right) / 2 - p(22) + p(12) * k as i32;
            draw::shape(dc, RECT { left: x, top: bar.top + p(3), right: x + p(7), bottom: bar.bottom - p(2) }, c, corner(3));
        }
        let name = RECT { left: r.left, top: view.bottom + p(4), right: r.right, bottom: r.bottom };
        ink.body(12.0, s.title(), name, if s == st::style() { t.fg } else { t.dim }, DT_CENTER);
    }
}

/// The colour circles, a ring around the user's own ones.
pub(super) unsafe fn swatches(dc: HDC, ink: &mut Ink, r: RECT, t: &Theme, dpi: i32) {
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let mine = st::custom_colors().filter(|_| st::atmos::current().is_none()).unwrap_or([u32::MAX; SWATCHES]);
    let step = (r.right - r.left) / SWATCHES as i32;
    for (i, c) in shown().into_iter().enumerate() {
        let cx = r.left + step * i as i32 + step / 2;
        let dot = |d: i32| RECT { left: cx - p(d), top: r.top + p(36 - d), right: cx + p(d), bottom: r.top + p(36 + d) };
        unsafe {
            draw::shape(dc, dot(21), if mine[i] != u32::MAX { t.accent } else { t.sep }, p(42));
            draw::shape(dc, dot(19), t.card, p(38));
            draw::shape(dc, dot(16), c, p(32));
            ink.body(12.0, color_name(i), RECT { left: cx - step / 2, top: r.top + p(64), right: cx + step / 2, bottom: r.top + p(90) }, t.dim, DT_CENTER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_starts_folded_opens_once_and_preserves_surrounding_controls() {
        let mut rows = appearance_rows();
        rows.push(Row::Swatches(0));
        rows.extend(personal_rows());
        let folded = rows.len();
        assert!(!rows.iter().any(|r| matches!(r, Row::Styles(_))));
        let at = set_gallery(&mut rows, None).unwrap();
        set_gallery(&mut rows, Some(true));
        assert_eq!(rows.len(), folded + GALLERY_SLOTS as usize);
        for slot in 0..GALLERY_SLOTS {
            assert!(matches!(rows[at + 1 + slot as usize], Row::Styles(i) if i == slot));
        }
        set_gallery(&mut rows, None);
        set_gallery(&mut rows, Some(false));
        assert_eq!(rows.len(), folded);
        assert!(matches!(rows[at - 1], Row::Cycle(_, _, Op::Appearance(Appearance::Theme))));
        assert!(matches!(rows[at + 1], Row::Switch(_, _, Op::Appearance(Appearance::Landscape))));
        assert!(rows.iter().any(|r| matches!(r, Row::Swatches(0))));
        assert!(rows.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::Look(7))))));
    }

    #[test]
    fn columns_and_gallery() {
        assert_eq!(column(0, 0, 400, 4), Some(0));
        assert_eq!(column(399, 0, 400, 4), Some(3));
        assert_eq!(column(400, 0, 400, 4), None);
        assert!(GALLERY_SLOTS as usize / 2 * GALLERY_COLS >= ALL.len());
        const { assert!(PALS.len() == ALL.len()) };
        assert_eq!(choices(9).0.len(), TOOLS_STYLES.len());
    }

    #[test]
    fn personal_rows_includes_aurora_switch() {
        let rows = personal_rows();
        assert!(rows.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::Aurora)))));
        assert!(rows.iter().any(|r| find::label(r) == Some("Фон «Аврора»")));
    }
}
