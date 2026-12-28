//! Theme Builder rows, live value labels, and dropdown picker choices.

use super::{Action, Field, with_draft, with_draft_mut};
use crate::*;
use winrust_common::style::{self as st, ALL, BAR_SIZES, CORNERS, ICON_SIZES, OPACITIES, OwnStyle, SIDES};

const TOOLS_STYLES: [OwnStyle; 2] = [OwnStyle::Bar, OwnStyle::Windows];

/// Entry row placed on the Personalization page right under *Your colors*.
pub(crate) fn entry_row() -> Row {
    Row::Item(
        t!("Конструктор тем…", "Theme builder…", ar: "منشئ السمات…", ja: "テーマ ビルダー…", pt: "Construtor de temas…", zh: "主题构建器…", cs: "Tvůrce motivů…", es: "Constructor de temas…", de: "Design-Builder …", fr: "Créateur de thèmes…", tr: "Tema oluşturucu…", tw: "佈景主題建立工具…", ko: "테마 빌더…", uk: "Конструктор тем…", pl: "Kreator motywów…").into(),
        t!("Свои цвета, углы, шрифт, импорт и экспорт", "Custom colors, corners, font, import & export", ar: "ألوان مخصصة وزوايا وخط واستيراد وتصدير", ja: "カスタム色・角・フォント・インポートとエクスポート", pt: "Cores, cantos, fonte, importar e exportar", zh: "自定义颜色、边角、字体、导入与导出", cs: "Vlastní barvy, rohy, písmo, import a export", es: "Colores, esquinas, fuente, importar y exportar", de: "Farben, Ecken, Schrift, Import & Export", fr: "Couleurs, coins, police, import et export", tr: "Özel renkler, köşeler, yazı tipi, içe/dışa aktar", tw: "自訂色彩、邊角、字型、匯入與匯出", ko: "사용자 색상, 모서리, 글꼴, 가져오기 및 내보내기", uk: "Власні кольори, кути, шрифт, імпорт і експорт", pl: "Własne kolory, narożniki, czcionka, import i eksport").into(),
        Cmd::ThemeBuilder(Action::Open),
    )
}

fn default_label() -> &'static str {
    t!("По умолчанию", "Default", ar: "افتراضي", ja: "既定", pt: "Padrão", zh: "默认", cs: "Výchozí", es: "Predeterminado", de: "Standard", fr: "Par défaut", tr: "Varsayılan", tw: "預設", ko: "기본값", uk: "За замовчуванням", pl: "Domyślne")
}

fn saved_value() -> String {
    with_draft(|d| if d.draft.name.is_empty() { default_label().into() } else { d.draft.name.clone() }).unwrap_or_default()
}

fn style_value() -> String {
    with_draft(|d| d.draft.style.title().into()).unwrap_or_default()
}

fn opacity_value() -> String {
    with_draft(|d| format!("{} %", d.draft.opacity)).unwrap_or_default()
}

fn choice_value(f: Field) -> String {
    let (mut list, cur) = choices(f).unwrap_or_default();
    cur.filter(|&i| i < list.len()).map(|i| list.swap_remove(i)).unwrap_or_default()
}

fn corners_value() -> String { choice_value(Field::Corners) }
fn icon_value() -> String { choice_value(Field::IconVar) }
fn explorer_value() -> String { choice_value(Field::ExplorerLook) }
fn tools_value() -> String { choice_value(Field::Tools) }
fn side_value() -> String { choice_value(Field::Side) }
fn bar_size_value() -> String { choice_value(Field::BarSize) }
fn icon_size_value() -> String { choice_value(Field::IconSize) }

fn aurora_switch() -> Option<bool> {
    if st::atmos::current().is_some() { return None; }
    with_draft(|d| d.draft.extra.aurora.unwrap_or(true))
}

fn align_left_switch() -> Option<bool> { with_draft(|d| d.draft.extra.align_left.unwrap_or(false)) }
fn start_left_switch() -> Option<bool> { with_draft(|d| d.draft.extra.start_left.unwrap_or(false)) }
fn floating_switch() -> Option<bool> { with_draft(|d| d.draft.extra.floating.unwrap_or(false)) }
fn flat_bar_switch() -> Option<bool> { with_draft(|d| d.draft.extra.flat_bar.unwrap_or(false)) }

/// Full row list for the Theme Builder sub-view on Personalization.
pub(crate) fn rows() -> Vec<Row> {
    let locked = st::atmos::current().is_some();
    let font_val = with_draft(|d| match d.draft.extra.font.as_deref() {
        Some("") => default_label().to_string(),
        Some(f) => f.to_string(),
        None => st::ui_face().to_string(),
    }).unwrap_or_default();
    let mut out = vec![
        Row::Header(t!("Предпросмотр темы", "Theme preview", ar: "معاينة السمة", ja: "テーマのプレビュー", pt: "Pré-visualização do tema", zh: "主题预览", cs: "Náhled motivu", es: "Vista previa del tema", de: "Designvorschau", fr: "Aperçu du thème", tr: "Tema önizlemesi", tw: "佈景主題預覽", ko: "테마 미리 보기", uk: "Попередній перегляд теми", pl: "Podgląd motywu").into()),
        Row::ThemePreview(0),
        Row::ThemePreview(1),
        Row::Header(t!("Основа", "Base", ar: "الأساس", ja: "ベース", pt: "Base", zh: "基础", cs: "Základ", es: "Base", de: "Basis", fr: "Base", tr: "Temel", tw: "基礎", ko: "기본", uk: "Основа", pl: "Podstawa").into()),
        Row::Cycle(t!("Загрузить сохранённую тему", "Load saved theme", ar: "تحميل سمة محفوظة", ja: "保存済みテーマを読み込む", pt: "Carregar tema salvo", zh: "加载已保存的主题", cs: "Načíst uložený motiv", es: "Cargar tema guardado", de: "Gespeichertes Design laden", fr: "Charger un thème enregistré", tr: "Kayıtlı temayı yükle", tw: "載入已儲存的佈景主題", ko: "저장된 테마 불러오기", uk: "Завантажити збережену тему", pl: "Wczytaj zapisany motyw").into(), saved_value, Op::Builder(Field::Saved)),
        Row::Cycle(t!("Базовый стиль", "Base style", ar: "النمط الأساسي", ja: "基本スタイル", pt: "Estilo base", zh: "基础风格", cs: "Základní styl", es: "Estilo base", de: "Basisstil", fr: "Style de base", tr: "Temel stil", tw: "基礎風格", ko: "기본 스타일", uk: "Базовий стиль", pl: "Styl bazowy").into(), style_value, Op::Builder(Field::Style)),
        Row::Cycle(t!("Непрозрачность панели", "Bar opacity", ar: "عتامة الشريط", ja: "バーの不透明度", pt: "Opacidade da barra", zh: "任务栏不透明度", cs: "Neprůhlednost panelu", es: "Opacidad de la barra", de: "Deckkraft der Leiste", fr: "Opacité de la barre", tr: "Çubuk opaklığı", tw: "工作列不透明度", ko: "작업 표시줄 불투명도", uk: "Непрозорість панелі", pl: "Krycie paska").into(), opacity_value, Op::Builder(Field::Opacity)),
        Row::Header(t!("Цвета черновика", "Draft colors", ar: "ألوان المسودة", ja: "下書きの色", pt: "Cores do rascunho", zh: "草稿颜色", cs: "Barvy návrhu", es: "Colores del borrador", de: "Entwurfsfarben", fr: "Couleurs du brouillon", tr: "Taslak renkleri", tw: "草稿色彩", ko: "초안 색상", uk: "Кольори чернетки", pl: "Kolory szkicu").into()),
    ];
    if locked {
        out.push(Row::Info(
            t!("Цвета заблокированы", "Colors locked", ar: "الألوان مقفلة", ja: "色はロックされています", pt: "Cores bloqueadas", zh: "颜色已锁定", cs: "Barvy jsou uzamčeny", es: "Colores bloqueados", de: "Farben gesperrt", fr: "Couleurs verrouillées", tr: "Renkler kilitli", tw: "色彩已鎖定", ko: "색상 잠김", uk: "Кольори заблоковано", pl: "Kolory zablokowane").into(),
            look::colors::original_hint().into(),
        ));
    } else {
        out.push(Row::Swatches(0));
        out.push(Row::Swatches(1));
        out.push(Row::Item(
            t!("Сбросить цвета черновика", "Reset draft colors", ar: "إعادة تعيين ألوان المسودة", ja: "下書きの色をリセット", pt: "Redefinir cores do rascunho", zh: "重置草稿颜色", cs: "Obnovit barvy návrhu", es: "Restablecer colores del borrador", de: "Entwurfsfarben zurücksetzen", fr: "Réinitialiser les couleurs du brouillon", tr: "Taslak renklerini sıfırla", tw: "重設草稿色彩", ko: "초안 색상 재설정", uk: "Скинути кольори чернетки", pl: "Przywróć kolory szkicu").into(),
            String::new(),
            Cmd::ThemeBuilder(Action::ResetColors),
        ));
    }
    out.extend([
        Row::Header(t!("Детали", "Details", ar: "التفاصيل", ja: "詳細", pt: "Detalhes", zh: "细节", cs: "Podrobnosti", es: "Detalles", de: "Details", fr: "Détails", tr: "Ayrıntılar", tw: "詳細資料", ko: "세부 정보", uk: "Деталі", pl: "Szczegóły").into()),
        Row::Cycle(t!("Углы", "Corners", ar: "الزوايا", ja: "角の形", pt: "Cantos", zh: "边角", cs: "Rohy", es: "Esquinas", de: "Ecken", fr: "Coins", tr: "Köşeler", tw: "邊角", ko: "모서리", uk: "Кути", pl: "Narożniki").into(), corners_value, Op::Builder(Field::Corners)),
        Row::Item(t!("Шрифт интерфейса…", "UI font…", ar: "خط واجهة المستخدم…", ja: "UI フォント…", pt: "Fonte da interface…", zh: "界面字体…", cs: "Písmo rozhraní…", es: "Fuente de la interfaz…", de: "UI-Schriftart …", fr: "Police de l’interface…", tr: "Arayüz yazı tipi…", tw: "介面字型…", ko: "UI 글꼴…", uk: "Шрифт інтерфейсу…", pl: "Czcionka interfejsu…").into(), font_val, Cmd::ThemeBuilder(Action::PickFont)),
        Row::Item(t!("Сбросить шрифт в черновике", "Reset draft font", ar: "إعادة تعيين خط المسودة", ja: "下書きのフォントをリセット", pt: "Redefinir fonte do rascunho", zh: "重置草稿字体", cs: "Obnovit písmo návrhu", es: "Restablecer fuente del borrador", de: "Entwurfsschrift zurücksetzen", fr: "Réinitialiser la police du brouillon", tr: "Taslak yazı tipini sıfırla", tw: "重設草稿字型", ko: "초안 글꼴 재설정", uk: "Скинути шрифт у чернетці", pl: "Przywróć czcionkę szkicu").into(), default_label().into(), Cmd::ThemeBuilder(Action::ResetFont)),
        Row::Switch(t!("Фон «Аврора»", "Aurora background", ar: "خلفية أورورا", ja: "オーロラ背景", pt: "Fundo Aurora", zh: "极光背景", cs: "Pozadí Aurora", es: "Fondo Aurora", de: "Aurora-Hintergrund", fr: "Arrière-plan Aurora", tr: "Aurora arka planı", tw: "極光背景", ko: "오로라 배경", uk: "Тло «Аврора»", pl: "Tło „Zorza”").into(), aurora_switch, Op::Builder(Field::Aurora)),
        Row::Cycle(t!("Значки программ", "App icons", ar: "أيقونات التطبيقات", ja: "アプリのアイコン", pt: "Ícones dos aplicativos", zh: "应用图标", cs: "Ikony aplikací", es: "Iconos de las apps", de: "App-Symbole", fr: "Icônes des applications", tr: "Uygulama simgeleri", tw: "應用程式圖示", ko: "앱 아이콘", uk: "Значки програм", pl: "Ikony aplikacji").into(), icon_value, Op::Builder(Field::IconVar)),
        Row::Cycle(t!("Значок Rust Explorer", "Rust Explorer icon", ar: "أيقونة Rust Explorer", ja: "Rust Explorer のアイコン", pt: "Ícone do Rust Explorer", zh: "Rust Explorer 图标", cs: "Ikona Rust Exploreru", es: "Icono de Rust Explorer", de: "Rust-Explorer-Symbol", fr: "Icône de Rust Explorer", tr: "Rust Explorer simgesi", tw: "Rust Explorer 圖示", ko: "Rust Explorer 아이콘", uk: "Значок Rust Explorer", pl: "Ikona Rust Explorera").into(), explorer_value, Op::Builder(Field::ExplorerLook)),
        Row::Cycle(t!("Тема инструментов", "Tools theme", ar: "سمة الأدوات", ja: "ツールのテーマ", pt: "Tema das ferramentas", zh: "工具主题", cs: "Motiv nástrojů", es: "Tema de herramientas", de: "Tool-Design", fr: "Thème des outils", tr: "Araç teması", tw: "工具佈景主題", ko: "도구 테마", uk: "Тема інструментів", pl: "Motyw narzędzi").into(), tools_value, Op::Builder(Field::Tools)),
        Row::Header(t!("Панель задач", "Taskbar", ar: "شريط المهام", ja: "タスクバー", pt: "Barra de tarefas", zh: "任务栏", cs: "Hlavní panel", es: "Barra de tareas", de: "Taskleiste", fr: "Barre des tâches", tr: "Görev çubuğu", tw: "工作列", ko: "작업 표시줄", uk: "Панель завдань", pl: "Pasek zadań").into()),
        Row::Cycle(t!("Положение панели", "Bar position", ar: "موضع الشريط", ja: "バーの位置", pt: "Posição da barra", zh: "任务栏位置", cs: "Poloha panelu", es: "Posición de la barra", de: "Position der Leiste", fr: "Position de la barre", tr: "Çubuk konumu", tw: "工作列位置", ko: "작업 표시줄 위치", uk: "Положення панелі", pl: "Położenie paska").into(), side_value, Op::Builder(Field::Side)),
        Row::Cycle(t!("Размер панели", "Bar size", ar: "حجم الشريط", ja: "バーのサイズ", pt: "Tamanho da barra", zh: "任务栏大小", cs: "Velikost panelu", es: "Tamaño de la barra", de: "Größe der Leiste", fr: "Taille de la barre", tr: "Çubuk boyutu", tw: "工作列大小", ko: "작업 표시줄 크기", uk: "Розмір панелі", pl: "Rozmiar paska").into(), bar_size_value, Op::Builder(Field::BarSize)),
        Row::Cycle(t!("Размер значков", "Icon size", ar: "حجم الأيقونة", ja: "アイコンのサイズ", pt: "Tamanho dos ícones", zh: "图标大小", cs: "Velikost ikon", es: "Tamaño de los iconos", de: "Symbolgröße", fr: "Taille des icônes", tr: "Simge boyutu", tw: "圖示大小", ko: "아이콘 크기", uk: "Розмір значків", pl: "Rozmiar ikon").into(), icon_size_value, Op::Builder(Field::IconSize)),
        Row::Switch(t!("Кнопки программ слева", "Align app buttons left", ar: "محاذاة أزرار التطبيقات لليسار", ja: "アプリ ボタンを左寄せ", pt: "Alinhar botões à esquerda", zh: "应用按钮靠左对齐", cs: "Zarovnat tlačítka aplikací doleva", es: "Alinear botones de apps a la izquierda", de: "App-Schaltflächen links ausrichten", fr: "Aligner les boutons d’applications à gauche", tr: "Uygulama düğmelerini sola hizala", tw: "應用程式按鈕靠左對齊", ko: "앱 버튼 왼쪽 정렬", uk: "Кнопки програм ліворуч", pl: "Wyrównaj przyciski aplikacji do lewej").into(), align_left_switch, Op::Builder(Field::AlignLeft)),
        Row::Switch(t!("Кнопка Пуск в углу", "Start button in the corner", ar: "زر ابدأ في الزاوية", ja: "スタート ボタンを隅に配置", pt: "Botão Iniciar no canto", zh: "开始按钮放在角落", cs: "Tlačítko Start v rohu", es: "Botón Inicio en la esquina", de: "Start-Schaltfläche in der Ecke", fr: "Bouton Démarrer dans le coin", tr: "Başlat düğmesi köşede", tw: "「開始」按鈕放在角落", ko: "시작 버튼을 모서리에 배치", uk: "Кнопка «Пуск» у кутку", pl: "Przycisk Start w narożniku").into(), start_left_switch, Op::Builder(Field::StartLeft)),
        Row::Switch(t!("Плавающая панель", "Floating bar", ar: "شريط عائم", ja: "フローティング バー", pt: "Barra flutuante", zh: "悬浮任务栏", cs: "Plovoucí panel", es: "Barra flotante", de: "Schwebende Leiste", fr: "Barre flottante", tr: "Yüzen çubuk", tw: "浮動工作列", ko: "플로팅 작업 표시줄", uk: "Плавуча панель", pl: "Pływający pasek").into(), floating_switch, Op::Builder(Field::Floating)),
        Row::Switch(t!("Плоская панель", "Flat bar", ar: "شريط مسطح", ja: "フラットなタスクバー", pt: "Barra plana", zh: "扁平任务栏", cs: "Plochý panel", es: "Barra plana", de: "Flache Leiste", fr: "Barre plate", tr: "Düz çubuk", tw: "平面工作列", ko: "평면 작업 표시줄", uk: "Пласка панель", pl: "Płaski pasek").into(), flat_bar_switch, Op::Builder(Field::FlatBar)),
        Row::Header(t!("Действия", "Actions", ar: "الإجراءات", ja: "操作", pt: "Ações", zh: "操作", cs: "Akce", es: "Acciones", de: "Aktionen", fr: "Actions", tr: "İşlemler", tw: "動作", ko: "작업", uk: "Дії", pl: "Działania").into()),
        Row::Item(t!("Применить тему", "Apply theme", ar: "تطبيق السمة", ja: "テーマを適用", pt: "Aplicar tema", zh: "应用主题", cs: "Použít motiv", es: "Aplicar tema", de: "Design anwenden", fr: "Appliquer le thème", tr: "Temayı uygula", tw: "套用佈景主題", ko: "테마 적용", uk: "Застосувати тему", pl: "Zastosuj motyw").into(), String::new(), Cmd::ThemeBuilder(Action::Apply)),
        Row::Item(t!("Сохранить в themes.txt…", "Save to themes.txt…", ar: "حفظ في themes.txt…", ja: "themes.txt に保存…", pt: "Salvar em themes.txt…", zh: "保存到 themes.txt…", cs: "Uložit do themes.txt…", es: "Guardar en themes.txt…", de: "In themes.txt speichern …", fr: "Enregistrer dans themes.txt…", tr: "themes.txt dosyasına kaydet…", tw: "儲存至 themes.txt…", ko: "themes.txt에 저장…", uk: "Зберегти в themes.txt…", pl: "Zapisz w themes.txt…").into(), String::new(), Cmd::ThemeBuilder(Action::Save)),
        Row::Item(t!("Скопировать код (WINRUST-LOOK-1)", "Copy share code (WINRUST-LOOK-1)", ar: "نسخ رمز المشاركة (WINRUST-LOOK-1)", ja: "共有コードをコピー (WINRUST-LOOK-1)", pt: "Copiar código (WINRUST-LOOK-1)", zh: "复制分享代码 (WINRUST-LOOK-1)", cs: "Kopírovat kód (WINRUST-LOOK-1)", es: "Copiar código (WINRUST-LOOK-1)", de: "Freigabecode kopieren (WINRUST-LOOK-1)", fr: "Copier le code (WINRUST-LOOK-1)", tr: "Paylaşım kodunu kopyala (WINRUST-LOOK-1)", tw: "複製分享代碼 (WINRUST-LOOK-1)", ko: "공유 코드 복사 (WINRUST-LOOK-1)", uk: "Скопіювати код (WINRUST-LOOK-1)", pl: "Kopiuj kod (WINRUST-LOOK-1)").into(), String::new(), Cmd::ThemeBuilder(Action::Share)),
        Row::Item(t!("Импортировать код…", "Import share code…", ar: "استيراد رمز المشاركة…", ja: "共有コードをインポート…", pt: "Importar código…", zh: "导入分享代码…", cs: "Importovat kód…", es: "Importar código…", de: "Freigabecode importieren …", fr: "Importer un code…", tr: "Paylaşım kodu içe aktar…", tw: "匯入分享代碼…", ko: "공유 코드 가져오기…", uk: "Імпортувати код…", pl: "Importuj kod…").into(), String::new(), Cmd::ThemeBuilder(Action::Import)),
        Row::Item(t!("Восстановить исходную", "Restore original", ar: "استعادة الأصلية", ja: "元の設定に戻す", pt: "Restaurar original", zh: "恢复原始设置", cs: "Obnovit původní", es: "Restaurar original", de: "Original wiederherstellen", fr: "Restaurer l’original", tr: "Özgünü geri yükle", tw: "還原原始設定", ko: "원래 설정 복원", uk: "Відновити початкову", pl: "Przywróć oryginał").into(), String::new(), Cmd::ThemeBuilder(Action::Restore)),
        Row::Item(t!("Отмена", "Cancel", ar: "إلغاء", ja: "キャンセル", pt: "Cancelar", zh: "取消", cs: "Zrušit", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", ko: "취소", uk: "Скасувати", pl: "Anuluj").into(), String::new(), Cmd::ThemeBuilder(Action::Cancel)),
    ]);
    out
}

pub(crate) fn choices(f: Field) -> Option<(Vec<String>, Option<usize>)> {
    let list = match f {
        Field::Saved => {
            let saved = st::themes();
            let cur = with_draft(|d| saved.iter().position(|t| t.name.eq_ignore_ascii_case(&d.draft.name))).flatten();
            (saved.into_iter().map(|t| t.name).collect(), cur)
        }
        Field::Style => {
            let cur = with_draft(|d| ALL.iter().position(|&s| s == d.draft.style)).flatten();
            (ALL.iter().map(|s| s.title().into()).collect(), cur)
        }
        Field::Opacity => {
            let cur = with_draft(|d| OPACITIES.iter().position(|&o| o == d.draft.opacity)).flatten();
            (OPACITIES.iter().map(|o| format!("{o} %")).collect(), cur)
        }
        Field::Corners => {
            let (labels, _) = look::choices(8);
            let cur = with_draft(|d| d.draft.extra.corners.and_then(|c| CORNERS.iter().position(|&v| v == c))).flatten().or(Some(0));
            (labels, cur)
        }
        Field::IconVar => {
            let (labels, _) = look::choices(7);
            let cur = with_draft(|d| d.draft.extra.icon_var.map(|v| v.min(2) as usize)).flatten();
            (labels, cur)
        }
        Field::ExplorerLook => {
            let (labels, _) = look::choices(10);
            let cur = with_draft(|d| d.draft.extra.explorer_look.map(|v| v.min(2) as usize)).flatten().or(Some(0));
            (labels, cur)
        }
        Field::Tools => {
            let (labels, _) = look::choices(9);
            let cur = with_draft(|d| d.draft.extra.tools.and_then(|t| TOOLS_STYLES.iter().position(|&v| v == t))).flatten().or(Some(0));
            (labels, cur)
        }
        Field::Side => {
            let (labels, _) = look::choices(0);
            let cur = with_draft(|d| d.draft.extra.side.and_then(|s| SIDES.iter().position(|&v| v == s))).flatten().or(Some(0));
            (labels, cur)
        }
        Field::BarSize => {
            let (labels, _) = look::choices(2);
            let cur = with_draft(|d| d.draft.extra.bar_size.and_then(|v| BAR_SIZES.iter().position(|&b| b == v))).flatten().or(Some(2));
            (labels, cur)
        }
        Field::IconSize => {
            let (labels, _) = look::choices(3);
            let cur = with_draft(|d| d.draft.extra.icon_size.and_then(|v| ICON_SIZES.iter().position(|&s| s == v))).flatten().or(Some(1));
            (labels, cur)
        }
        Field::Aurora | Field::AlignLeft | Field::StartLeft | Field::Floating | Field::FlatBar => return None,
    };
    (!list.0.is_empty()).then_some(list)
}

pub(crate) fn choose(f: Field, i: usize) {
    match f {
        Field::Saved => {
            if let Some(t) = st::themes().into_iter().nth(i) {
                with_draft_mut(|d| { d.load_imported(t, st::font_family_installed); });
            }
        }
        Field::Style => {
            if let Some(&s) = ALL.get(i) {
                with_draft_mut(|d| d.draft.style = s);
            }
        }
        Field::Opacity => {
            if let Some(&o) = OPACITIES.get(i) {
                with_draft_mut(|d| d.draft.opacity = o);
            }
        }
        Field::Corners => {
            if let Some(&c) = CORNERS.get(i) {
                with_draft_mut(|d| d.draft.extra.corners = Some(c));
            }
        }
        Field::IconVar => if i <= 2 { with_draft_mut(|d| d.draft.extra.icon_var = Some(i as u8)); },
        Field::ExplorerLook => if i <= 2 { with_draft_mut(|d| d.draft.extra.explorer_look = Some(i as u8)); },
        Field::Tools => if let Some(&t) = TOOLS_STYLES.get(i) { with_draft_mut(|d| d.draft.extra.tools = Some(t)); },
        Field::Side => if let Some(&s) = SIDES.get(i) { with_draft_mut(|d| d.draft.extra.side = Some(s)); },
        Field::BarSize => if let Some(&v) = BAR_SIZES.get(i) { with_draft_mut(|d| d.draft.extra.bar_size = Some(v)); },
        Field::IconSize => if let Some(&v) = ICON_SIZES.get(i) { with_draft_mut(|d| d.draft.extra.icon_size = Some(v)); },
        Field::Aurora | Field::AlignLeft | Field::StartLeft | Field::Floating | Field::FlatBar => {}
    }
    stale();
}
