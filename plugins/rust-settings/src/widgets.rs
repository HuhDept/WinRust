//! rust-settings: the Widgets page. Reads and saves the shared desktop widget settings
//! (%ProgramData%\WinRust\widgets.txt) and starts the desktop-widgets process when needed.

use super::*;
use std::path::PathBuf;
use winrust_common::widgets::{self, Cfg, Kind, FOCUS_MODES, SIZES, Units, ALL};
pub(crate) use crate::widgets_extra::{units_choices, units_text};

thread_local! {
    static CACHE: RefCell<Cfg> = RefCell::new(Cfg::default());
}

pub(crate) fn cached() -> Cfg {
    CACHE.with_borrow(Clone::clone)
}

fn put(c: Cfg) {
    CACHE.with_borrow_mut(|x| *x = c);
}

fn reload() -> Cfg {
    let c = widgets::load();
    put(c.clone());
    c
}

/// Where the installed desktop-widgets.exe is: beside this exe in a development build, else Program Files.
fn exe() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name("desktop-widgets.exe"));
    if let Some(p) = beside.filter(|p| p.is_file()) {
        return Some(p);
    }
    let installed = PathBuf::from(winrust_common::launch::program_files_dir()).join("desktop-widgets").join("desktop-widgets.exe");
    installed.is_file().then_some(installed)
}

fn running() -> bool {
    unsafe { !FindWindowW(wide("WinRustWidgetsHost").as_ptr(), null()).is_null() }
}

fn ensure_running() {
    if running() {
        return;
    }
    if let Some(p) = exe() {
        let _ = winrust_common::launch::executable_args(&p, &[]);
    }
}

pub(crate) fn save(c: &Cfg) -> Result<(), String> {
    c.save().map_err(|e| e.to_string())?;
    put(c.clone());
    ensure_running();
    Ok(())
}

/// One row builder callback per widget (the row value functions take no arguments).
macro_rules! per_kind {
    ($( $on:ident, $size:ident => $k:ident; )+) => {
        $(
            fn $on() -> Option<bool> { Some(cached().get(Kind::$k).on) }
            fn $size() -> String { size_text(Kind::$k) }
        )+
    };
}

per_kind! {
    on_clock, size_clock => Clock;
    on_weather, size_weather => Weather;
    on_system, size_system => System;
    on_storage, size_storage => Storage;
    on_battery, size_battery => Battery;
    on_media, size_media => Media;
    on_calendar, size_calendar => Calendar;
    on_focus, size_focus => Focus;
    on_notes, size_notes => Notes;
    on_apps, size_apps => Apps;
    on_screentime, size_screentime => ScreenTime;
    on_cleanup, size_cleanup => Cleanup;
    on_github, size_github => GitHub;
    on_prayer, size_prayer => Prayer;
}

fn on_fns() -> [fn() -> Option<bool>; 14] {
    [on_clock, on_weather, on_system, on_storage, on_battery, on_media, on_calendar, on_focus, on_notes, on_apps, on_screentime, on_cleanup, on_github, on_prayer]
}

fn size_fns() -> [fn() -> String; 14] {
    [size_clock, size_weather, size_system, size_storage, size_battery, size_media, size_calendar, size_focus, size_notes, size_apps, size_screentime, size_cleanup, size_github, size_prayer]
}

fn size_index(kind: Kind) -> Option<usize> {
    let cur = cached().get(kind).size;
    SIZES.iter().position(|&s| s == cur)
}

fn size_text(kind: Kind) -> String {
    SIZES.get(size_index(kind).unwrap_or(0)).map_or(String::new(), |s| s.title().to_string())
}

fn location_text() -> String {
    cached().weather_location
}

/// The rows of the Widgets page: each widget has a show switch and a size picker; Weather adds its location and units.
pub(crate) fn rows() -> Vec<Row> {
    let cfg = reload();
    // Opening Settings with any widget enabled must bring the host up if it is not running yet.
    if cfg.widgets.iter().any(|w| w.on) {
        ensure_running();
    }
    let mut rows = vec![Row::Header(t!("Виджеты рабочего стола", "Desktop widgets", ja: "デスクトップ ウィジェット", pt: "Widgets da área de trabalho", zh: "桌面小组件", es: "Widgets de escritorio", de: "Desktop-Widgets", fr: "Widgets du bureau", tr: "Masaüstü araçları", tw: "桌面小工具", ko: "데스크톱 위젯", uk: "Віджети робочого стола").into())];
    if exe().is_none() {
        rows.push(Row::Info(t!("Компонент", "Component", ja: "コンポーネント", pt: "Componente", zh: "组件", es: "Componente", de: "Komponente", fr: "Composant", tr: "Bileşen", tw: "元件", ko: "구성 요소", uk: "Компонент").into(), t!("не установлен", "not installed", ja: "未インストール", pt: "não instalado", zh: "未安装", es: "no instalado", de: "nicht installiert", fr: "non installé", tr: "yüklü değil", tw: "未安裝", ko: "설치되지 않음", uk: "не встановлено").into()));
    }
    let (ons, sizes) = (on_fns(), size_fns());
    for (i, kind) in ALL.into_iter().enumerate() {
        rows.push(Row::Header(kind.title().into()));
        rows.push(Row::Switch(t!("Показывать", "Show", ja: "表示", pt: "Mostrar", zh: "显示", es: "Mostrar", de: "Anzeigen", fr: "Afficher", tr: "Göster", tw: "顯示", ko: "표시", uk: "Показувати").into(), ons[i], Op::WidgetOn(kind)));
        rows.push(Row::Cycle(t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小", es: "Tamaño", de: "Größe", fr: "Taille", tr: "Boyut", tw: "大小", ko: "크기", uk: "Розмір").into(), sizes[i], Op::WidgetSize(kind)));
        match kind {
            Kind::Weather => {
                rows.push(Row::Cycle(t!("Местоположение", "Location", ja: "場所", pt: "Localização", zh: "位置", es: "Ubicación", de: "Ort", fr: "Lieu", tr: "Konum", tw: "地點", ko: "위치", uk: "Розташування").into(), location_text, Op::WidgetLoc));
                rows.push(Row::Cycle(t!("Температура", "Temperature", ja: "温度", pt: "Temperatura", zh: "温度", es: "Temperatura", de: "Temperatur", fr: "Température", tr: "Sıcaklık", tw: "溫度", ko: "온도", uk: "Температура").into(), units_text, Op::WidgetUnits));
            }
            Kind::Clock => rows.push(Row::Switch(t!("24-часовой формат", "24-hour clock", ja: "24 時間制", pt: "Relógio de 24 horas", zh: "24 小时制", es: "Reloj de 24 horas", de: "24-Stunden-Uhr", fr: "Horloge 24 h", tr: "24 saatlik saat", tw: "24 小時制", ko: "24시간제", uk: "24-годинний формат").into(), crate::widgets_extra::clock_24h_on, Op::WidgetClock24)),
            Kind::Focus => rows.push(Row::Cycle(t!("Режим таймера", "Timer mode", ja: "タイマー モード", pt: "Modo do temporizador", zh: "计时器模式", es: "Modo del temporizador", de: "Timer-Modus", fr: "Mode du minuteur", tr: "Zamanlayıcı modu", tw: "計時器模式", ko: "타이머 모드", uk: "Режим таймера").into(), focus_mode_text, Op::WidgetFocusMode)),
            Kind::Calendar => {
                rows.push(Row::Switch(t!("Дата хиджры", "Hijri date", ar: "تاريخ هجري", cs: "Hidžra datum", ja: "ヒジュラ暦の日付", pt: "Data hijri", zh: "伊斯兰历日期", es: "Fecha hijri", de: "Hidschra-Datum", fr: "Date hégirienne", tr: "Hicri tarih", tw: "伊斯蘭曆日期", ko: "히즈리 날짜", uk: "Дата хіджри").into(), crate::widgets_extra::calendar_hijri_on, Op::WidgetHijri));
                rows.push(Row::Switch(t!("Показывать номера недель", "Show week numbers", ar: "إظهار أرقام الأسابيع", cs: "Zobrazit čísla týdnů", ja: "週番号を表示", pt: "Mostrar números da semana", zh: "显示周数", es: "Mostrar números de semana", de: "Kalenderwochen anzeigen", fr: "Afficher les numéros de semaine", tr: "Hafta numaralarını göster", tw: "顯示週數", ko: "주 번호 표시", uk: "Показувати номери тижнів").into(), crate::widgets_extra::calendar_week_numbers_on, Op::WidgetWeekNumbers));
            }
            Kind::ScreenTime => rows.push(Row::Switch(t!("Учёт экранного времени (необязательно, только локально)", "Track screen time (opt-in, local only)", ja: "スクリーン タイムを記録 (任意・ローカルのみ)", pt: "Registrar tempo de tela (opcional, só local)", zh: "记录屏幕使用时间（可选，仅本地）", es: "Registrar tiempo de pantalla (opcional, solo local)", de: "Bildschirmzeit erfassen (optional, nur lokal)", fr: "Suivre le temps d’écran (optionnel, local uniquement)", tr: "Ekran süresini izle (isteğe bağlı, yalnızca yerel)", tw: "記錄螢幕使用時間（選用，僅本機）", ko: "화면 사용 시간 기록(선택, 로컬 전용)", uk: "Облік екранного часу (необов’язково, лише локально)").into(), screen_time_on, Op::WidgetScreenTime)),
            Kind::GitHub => {
                rows.push(Row::Switch(t!("Показывать активность GitHub (необязательно)", "Show GitHub activity (opt-in)", ja: "GitHub のアクティビティを表示 (任意)", pt: "Mostrar atividade do GitHub (opcional)", zh: "显示 GitHub 动态（可选）", es: "Mostrar actividad de GitHub (opcional)", de: "GitHub-Aktivität anzeigen (optional)", fr: "Afficher l’activité GitHub (optionnel)", tr: "GitHub etkinliğini göster (isteğe bağlı)", tw: "顯示 GitHub 活動（選用）", ko: "GitHub 활동 표시(선택)", uk: "Показувати активність GitHub (необов’язково)").into(), github_on, Op::WidgetGithub));
                rows.push(Row::Cycle(t!("Пользователь GitHub", "GitHub username", ja: "GitHub ユーザー名", pt: "Usuário do GitHub", zh: "GitHub 用户名", es: "Usuario de GitHub", de: "GitHub-Benutzername", fr: "Nom d’utilisateur GitHub", tr: "GitHub kullanıcı adı", tw: "GitHub 使用者名稱", ko: "GitHub 사용자 이름", uk: "Користувач GitHub").into(), github_user_text, Op::WidgetGithubUser));
            }
            Kind::Prayer => {
                rows.push(Row::Cycle(t!("Координаты (широта, долгота)", "Coordinates (latitude, longitude)", ja: "座標 (緯度, 経度)", pt: "Coordenadas (latitude, longitude)", zh: "坐标（纬度，经度）", es: "Coordenadas (latitud, longitud)", de: "Koordinaten (Breite, Länge)", fr: "Coordonnées (latitude, longitude)", tr: "Koordinatlar (enlem, boylam)", tw: "座標（緯度，經度）", ko: "좌표(위도, 경도)", uk: "Координати (широта, довгота)").into(), prayer_coords_text, Op::WidgetPrayerCoords));
                rows.push(Row::Cycle(t!("Метод расчёта", "Calculation method", ja: "計算方法", pt: "Método de cálculo", zh: "计算方法", es: "Método de cálculo", de: "Berechnungsmethode", fr: "Méthode de calcul", tr: "Hesaplama yöntemi", tw: "計算方法", ko: "계산 방법", uk: "Метод розрахунку").into(), crate::widgets_extra::prayer_method_text, Op::WidgetPrayerMethod));
            }
            _ => {}
        }
    }
    rows.push(Row::Header(t!("Расположение", "Layout", ja: "配置", pt: "Layout", zh: "布局", es: "Diseño", de: "Anordnung", fr: "Disposition", tr: "Yerleşim", tw: "版面配置", ko: "배치", uk: "Розташування").into()));
    rows.push(Row::Switch(t!("Подписи виджетов", "Widget labels", ja: "ウィジェットのラベル", pt: "Rótulos dos widgets", zh: "小组件标签", es: "Etiquetas de widgets", de: "Widget-Beschriftungen", fr: "Étiquettes des widgets", tr: "Araç etiketleri", tw: "小工具標籤", ko: "위젯 라벨", uk: "Підписи віджетів").into(), crate::widgets_extra::labels_on, Op::WidgetLabels));
    rows.push(Row::Item(t!("Сбросить раскладку виджетов", "Reset widget layout", ja: "ウィジェットの配置をリセット", pt: "Redefinir layout dos widgets", zh: "重置小组件布局", es: "Restablecer diseño de widgets", de: "Widget-Anordnung zurücksetzen", fr: "Réinitialiser la disposition des widgets", tr: "Araç yerleşimini sıfırla", tw: "重設小工具版面配置", ko: "위젯 배치 초기화", uk: "Скинути розташування віджетів").into(), t!("по умолчанию", "default", ja: "既定", pt: "padrão", zh: "默认", es: "predeterminado", de: "Standard", fr: "par défaut", tr: "varsayılan", tw: "預設", ko: "기본값", uk: "за замовчуванням").into(), Cmd::WidgetsReset));
    rows
}

/// Flip one widget's Show switch and save the file (the running widgets follow the broadcast).
pub(crate) fn toggle(kind: Kind) -> Result<(), String> {
    let mut c = widgets::load();
    let on = c.get(kind).on;
    c.get_mut(kind).on = !on;
    save(&c)
}

/// Pick a size of a widget by index into `SIZES`.
pub(crate) fn set_size_index(kind: Kind, i: usize) -> Result<(), String> {
    let Some(&sz) = SIZES.get(i) else { return Ok(()) };
    let mut c = widgets::load();
    if c.get(kind).size != sz {
        c.get_mut(kind).size = sz;
        save(&c)?;
    }
    Ok(())
}

/// Pick Celsius or Fahrenheit by index.
pub(crate) fn set_units_index(i: usize) -> Result<(), String> {
    let u = match i {
        1 => Units::Fahrenheit,
        _ => Units::Celsius,
    };
    let mut c = widgets::load();
    if c.weather_units != u {
        c.weather_units = u;
        save(&c)?;
    }
    Ok(())
}

/// Save the Weather widget's place name; empty or over 80 characters is refused.
pub(crate) fn set_location(text: &str) -> Result<(), String> {
    let v: String = text.chars().filter(|c| !c.is_control()).collect();
    let v = v.trim();
    if v.is_empty() || v.chars().count() > 80 {
        return Err(t!("Местоположение: от 1 до 80 символов", "Location: 1 to 80 characters", ja: "場所: 1 ～ 80 文字", pt: "Localização: de 1 a 80 caracteres", zh: "位置：1 到 80 个字符", es: "Ubicación: de 1 a 80 caracteres", de: "Ort: 1 bis 80 Zeichen", fr: "Lieu : 1 à 80 caractères", tr: "Konum: 1-80 karakter", tw: "地點：1 至 80 個字元", ko: "위치: 1~80자", uk: "Місце: від 1 до 80 символів").into());
    }
    let mut c = widgets::load();
    if c.weather_location != v {
        c.weather_location = v.to_string();
        save(&c)?;
    }
    Ok(())
}

fn focus_mode_text() -> String { cached().focus_mode.title().to_string() }

fn focus_index() -> Option<usize> { let cur = cached().focus_mode; FOCUS_MODES.iter().position(|&m| m == cur) }

/// Focus timer mode choices for the picker of `Op::WidgetFocusMode`.
pub(crate) fn focus_choices() -> (Vec<String>, Option<usize>) {
    (FOCUS_MODES.iter().map(|m| m.title().to_string()).collect(), focus_index())
}

pub(crate) fn set_focus_index(i: usize) -> Result<(), String> {
    let Some(&m) = FOCUS_MODES.get(i) else { return Ok(()) };
    let mut c = widgets::load();
    if c.focus_mode != m {
        c.focus_mode = m;
        save(&c)?;
    }
    Ok(())
}

fn screen_time_on() -> Option<bool> { Some(cached().screen_time) }

fn github_on() -> Option<bool> { Some(cached().github_enabled) }

fn github_user_text() -> String {
    let u = cached().github_user;
    if u.is_empty() { t!("не задан", "not set", ja: "未設定", pt: "não definido", zh: "未设置", es: "no definido", de: "nicht festgelegt", fr: "non défini", tr: "ayarlanmadı", tw: "未設定", ko: "설정 안 됨", uk: "не задано").to_string() } else { u }
}

fn prayer_coords_text() -> String { let c = cached(); format!("{:.4}, {:.4}", c.prayer_lat_e4 as f64 / 10_000.0, c.prayer_lon_e4 as f64 / 10_000.0) }

pub(crate) fn toggle_screen_time() -> Result<(), String> {
    let mut c = widgets::load();
    c.screen_time = !c.screen_time;
    save(&c)
}

pub(crate) fn toggle_github() -> Result<(), String> {
    let mut c = widgets::load();
    c.github_enabled = !c.github_enabled;
    save(&c)
}

/// Saves the GitHub username; empty clears it, only letters, digits and hyphens are accepted.
pub(crate) fn set_github_user(text: &str) -> Result<(), String> {
    let v = text.trim();
    if !v.is_empty() && (v.len() > 39 || !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) {
        return Err(t!("Имя пользователя GitHub: латиница, цифры и дефис (до 39)", "GitHub username: letters, digits and hyphen (up to 39)", ja: "GitHub ユーザー名: 英数字とハイフン (39 文字まで)", pt: "Usuário do GitHub: letras, dígitos e hífen (até 39)", zh: "GitHub 用户名：字母、数字和连字符（最多 39 个）", es: "Usuario de GitHub: letras, dígitos y guion (hasta 39)", de: "GitHub-Benutzername: Buchstaben, Ziffern und Bindestrich (bis 39)", fr: "Nom d’utilisateur GitHub : lettres, chiffres et tiret (39 max.)", tr: "GitHub kullanıcı adı: harf, rakam ve tire (en fazla 39)", tw: "GitHub 使用者名稱：字母、數字與連字號（最多 39 個）", ko: "GitHub 사용자 이름: 영문, 숫자, 하이픈(최대 39자)", uk: "Користувач GitHub: латиниця, цифри та дефіс (до 39)").into());
    }
    let mut c = widgets::load();
    if c.github_user != v {
        c.github_user = v.to_string();
        save(&c)?;
    }
    Ok(())
}

/// Parses "latitude, longitude" and saves the prayer coordinates.
pub(crate) fn set_prayer_coords(text: &str) -> Result<(), String> {
    let parts: Vec<&str> = text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|s| !s.is_empty()).collect();
    let parsed = if parts.len() == 2 { Some((parts[0].parse::<f64>(), parts[1].parse::<f64>())) } else { None };
    let (lat, lon) = match parsed {
        Some((Ok(a), Ok(b))) if (-90.0..=90.0).contains(&a) && (-180.0..=180.0).contains(&b) => (a, b),
        _ => return Err(t!("Координаты: широта −90…90, долгота −180…180 через запятую", "Coordinates: latitude −90…90, longitude −180…180, comma separated", ja: "座標: 緯度 −90…90、経度 −180…180 をカンマ区切りで", pt: "Coordenadas: latitude −90…90, longitude −180…180 separadas por vírgula", zh: "坐标：纬度 −90…90，经度 −180…180，用逗号分隔", es: "Coordenadas: latitud −90…90, longitud −180…180 separadas por coma", de: "Koordinaten: Breite −90…90, Länge −180…180 mit Komma", fr: "Coordonnées : latitude −90…90, longitude −180…180 séparées par une virgule", tr: "Koordinatlar: enlem −90…90, boylam −180…180 virgülle", tw: "座標：緯度 −90…90，經度 −180…180，以逗號分隔", ko: "좌표: 위도 −90…90, 경도 −180…180을 쉼표로 구분", uk: "Координати: широта −90…90, довгота −180…180 через кому").into()),
    };
    let (la, lo) = ((lat * 10_000.0).round() as i32, (lon * 10_000.0).round() as i32);
    let mut c = widgets::load();
    if c.prayer_lat_e4 != la || c.prayer_lon_e4 != lo {
        c.prayer_lat_e4 = la;
        c.prayer_lon_e4 = lo;
        save(&c)?;
    }
    Ok(())
}

/// Default grid cells and sizes, keeping which widgets are shown and the weather preferences.
fn reset_of(c: Cfg) -> Cfg {
    let d = Cfg::default();
    let mut out = c;
    for kind in ALL {
        let st = out.get_mut(kind);
        let def = d.get(kind);
        (st.size, st.col, st.row, st.free, st.fx, st.fy) = (def.size, def.col, def.row, def.free, def.fx, def.fy);
        out.monitor_keys[kind.index()].clear();
    }
    out
}

/// Reset every widget to the default layout and save.
pub(crate) fn reset_layout() -> Result<(), String> {
    let c = reset_of(widgets::load());
    save(&c)
}

/// Size choices for the picker of `Op::WidgetSize`.
pub(crate) fn size_choices(kind: Kind) -> (Vec<String>, Option<usize>) {
    (SIZES.iter().map(|s| s.title().to_string()).collect(), size_index(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resetting_layout_keeps_visibility_and_weather() {
        let mut c = Cfg::default();
        c.get_mut(Kind::Clock).size = winrust_common::widgets::Size::Tall;
        c.get_mut(Kind::Clock).col = 5;
        c.get_mut(Kind::Clock).free = true;
        c.get_mut(Kind::Storage).on = false;
        c.weather_location = "Казань".into();
        c.weather_units = Units::Fahrenheit;
        let r = reset_of(c);
        assert_eq!(r.get(Kind::Clock).size, Cfg::default().get(Kind::Clock).size);
        assert_eq!((r.get(Kind::Clock).col, r.get(Kind::Clock).free), (0, false));
        assert!(!r.get(Kind::Storage).on);
        assert_eq!((r.weather_location.as_str(), r.weather_units), ("Казань", Units::Fahrenheit));
    }
}
