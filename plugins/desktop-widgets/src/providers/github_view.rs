//! Paints the GitHub Activity widget: setup/settings empty states and an Android-style profile with tonal stat panels.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::t;
use super::github;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, PRI, SEC, TEXT};

fn empty_cy(ui: &Ui) -> f32 {
    if ui.size == Size::Tall { 138.0 } else { 66.0 }
}

fn open_settings_label() -> &'static str {
    t!(
        "Открыть параметры",
        "Open Settings",
        ja: "設定を開く", pt: "Abrir Configurações", zh: "打开设置", es: "Abrir Configuración",
        de: "Einstellungen öffnen", fr: "Ouvrir les paramètres", tr: "Ayarları aç", tw: "開啟設定", ko: "설정 열기", uk: "Відкрити параметри"
    )
}

fn disabled_texts() -> (&'static str, &'static str) {
    let title = t!(
        "GitHub выключен",
        "GitHub is off",
        ja: "GitHub はオフです", pt: "O GitHub está desativado", zh: "GitHub 已关闭", es: "GitHub está desactivado",
        de: "GitHub ist aus", fr: "GitHub est désactivé", tr: "GitHub kapalı", tw: "GitHub 已關閉", ko: "GitHub가 꺼져 있습니다", uk: "GitHub вимкнено"
    );
    let sub = t!(
        "Включите в «Параметрах» → «Виджеты»",
        "Turn it on in Settings → Widgets",
        ja: "「設定」→「ウィジェット」でオンにします", pt: "Ative em Configurações → Widgets", zh: "在“设置”→“小组件”中开启", es: "Actívalo en Configuración → Widgets",
        de: "In Einstellungen → Widgets einschalten", fr: "Activez-le dans Paramètres → Widgets", tr: "Ayarlar → Araçlar'dan açın", tw: "在「設定」→「小工具」中開啟", ko: "설정 → 위젯에서 켜세요", uk: "Увімкніть у «Параметри» → «Віджети»"
    );
    (title, sub)
}

fn username_texts() -> (&'static str, &'static str) {
    let title = t!(
        "Не указан пользователь",
        "No username set",
        ja: "ユーザー名が未設定", pt: "Nome de usuário não definido", zh: "未设置用户名", es: "Sin nombre de usuario",
        de: "Kein Benutzername", fr: "Aucun nom d’utilisateur", tr: "Kullanıcı adı yok", tw: "尚未設定使用者名稱", ko: "사용자 이름 없음", uk: "Ім’я користувача не вказано"
    );
    let sub = t!(
        "Укажите имя в «Параметрах» → «Виджеты»",
        "Add your GitHub handle in Settings → Widgets",
        ja: "「設定」→「ウィジェット」でユーザー名を設定", pt: "Adicione seu usuário em Configurações → Widgets", zh: "请在“设置”→“小组件”中添加用户名", es: "Añade tu usuario en Configuración → Widgets",
        de: "GitHub-Namen in Einstellungen → Widgets eintragen", fr: "Ajoutez votre identifiant dans Paramètres → Widgets", tr: "GitHub kullanıcı adınızı Ayarlar → Araçlar'a ekleyin", tw: "請在「設定」→「小工具」新增使用者名稱", ko: "설정 → 위젯에서 GitHub 아이디를 추가하세요", uk: "Додайте ім’я користувача у «Параметри» → «Віджети»"
    );
    (title, sub)
}

fn loading_texts() -> (&'static str, &'static str) {
    let title = t!(
        "Загрузка…",
        "Loading…",
        ja: "読み込み中…", pt: "Carregando…", zh: "正在加载…", es: "Cargando…",
        de: "Wird geladen …", fr: "Chargement…", tr: "Yükleniyor…", tw: "載入中…", ko: "불러오는 중…", uk: "Завантаження…"
    );
    let sub = t!(
        "Загружаем активность GitHub",
        "Fetching GitHub activity",
        ja: "GitHub のアクティビティを取得中", pt: "Buscando atividade do GitHub", zh: "正在获取 GitHub 动态", es: "Cargando actividad de GitHub",
        de: "GitHub-Aktivität wird geladen", fr: "Chargement de l’activité GitHub", tr: "GitHub etkinliği alınıyor", tw: "正在取得 GitHub 動態", ko: "GitHub 활동을 불러오는 중", uk: "Завантажуємо активність GitHub"
    );
    (title, sub)
}

fn error_texts() -> (&'static str, &'static str) {
    let title = t!(
        "Нет данных GitHub",
        "No GitHub data",
        ja: "GitHub データがありません", pt: "Sem dados do GitHub", zh: "无 GitHub 数据", es: "Sin datos de GitHub",
        de: "Keine GitHub-Daten", fr: "Aucune donnée GitHub", tr: "GitHub verisi yok", tw: "沒有 GitHub 資料", ko: "GitHub 데이터 없음", uk: "Немає даних GitHub"
    );
    let sub = t!(
        "Проверьте подключение или имя в «Параметрах»",
        "Check your connection or username in Settings",
        ja: "接続とユーザー名を「設定」で確認してください", pt: "Verifique a conexão ou o usuário em Configurações", zh: "请在设置中检查网络连接或用户名", es: "Comprueba la conexión o el usuario en Configuración",
        de: "Verbindung oder Benutzernamen in Einstellungen prüfen", fr: "Vérifiez la connexion ou l’identifiant dans Paramètres", tr: "Bağlantıyı veya kullanıcı adını Ayarlar'dan kontrol edin", tw: "請在設定中檢查連線或使用者名稱", ko: "설정에서 연결 또는 사용자 이름을 확인하세요", uk: "Перевірте з’єднання або ім’я у «Параметрах»"
    );
    (title, sub)
}

fn stat_labels() -> [&'static str; 3] {
    [
        t!("репозитории", "repos", ja: "リポジトリ", pt: "repos", zh: "仓库", es: "repos", de: "Repos", fr: "dépôts", tr: "depo", tw: "儲存庫", ko: "저장소", uk: "репозиторії"),
        t!("подписчики", "followers", ja: "フォロワー", pt: "seguidores", zh: "粉丝", es: "seguidores", de: "Follower", fr: "abonnés", tr: "takipçi", tw: "追蹤者", ko: "팔로워", uk: "підписники"),
        t!("подписки", "following", ja: "フォロー中", pt: "seguindo", zh: "关注", es: "siguiendo", de: "Gefolgt", fr: "suivis", tr: "takip", tw: "追蹤中", ko: "팔로잉", uk: "підписки"),
    ]
}

/// Whether a click on the empty-state CTA should open Settings → Widgets.
pub fn hit(ui: &Ui, x: f32, y: f32) -> bool {
    let snap = github::snapshot();
    let needs_cta = !snap.enabled || snap.user.is_empty() || (snap.data.is_none() && snap.error);
    if !needs_cta {
        return false;
    }
    let (bx, by, bw, bh) = chrome::empty_cta_rect(ui, empty_cy(ui));
    x >= bx && x < bx + bw && y >= by && y < by + bh
}

fn avatar(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, cx: f32, cy: f32, r: f32, login: &str, dip: f32) {
    let th = &ui.theme;
    unsafe {
        gfx::fill_circle(g, cx, cy, r, to_argb(th.accent, 0.16));
        gfx::stroke_circle(g, cx, cy, r - 0.5, 1.0, to_argb(th.accent, 0.34));
    }
    let initial = login.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    t.add(ui, initial, DISPLAY, 700, dip, (cx - r, cy - r, r * 2.0, r * 2.0), th.text, CENTER, PRI);
}

fn stat_panel(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, label: &str, value: u32, x: f32, y: f32, w: f32, h: f32, value_dip: f32, label_dip: f32) {
    let th = &ui.theme;
    let r = if h > 70.0 { 22.0 } else { 15.0 };
    unsafe { chrome::tonal_panel(g, ui, x, y, w, h, r) };
    let vh = value_dip + 8.0;
    let vy = y + (h * 0.16).max(6.0);
    let lh = label_dip + 4.0;
    let ly = y + h - lh - if h > 70.0 { 10.0 } else { 6.0 };
    t.add(ui, value.to_string(), DISPLAY, 600, value_dip, (x, vy, w, vh), th.text, CENTER | TAB, PRI);
    t.add(ui, label, TEXT, 500, label_dip, (x + 2.0, ly, w - 4.0, lh), th.text, CENTER, SEC);
}

fn draw_profile(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, d: &github::Stats) {
    let th = &ui.theme;
    let title = if d.name.is_empty() { d.login.as_str() } else { d.name.as_str() };
    let handle = format!("@{}", d.login);
    let labels = stat_labels();
    let values = [d.repos, d.followers, d.following];
    match ui.size {
        Size::One => {
            avatar(g, ui, t, 66.0, 34.0, 19.0, &d.login, 20.0);
            t.add(ui, handle.as_str(), TEXT, 600, 11.0, (6.0, 57.0, ui.cw - 12.0, 17.0), th.text, CENTER | TAB, PRI);
            for (i, (label, value)) in labels.iter().zip(values.iter()).take(2).enumerate() {
                let y = 78.0 + i as f32 * 24.0;
                unsafe { chrome::tonal_pill(g, ui, 12.0, y, ui.cw - 24.0, 21.0, None) };
                let text = format!("{value}  {label}");
                t.add(ui, text, TEXT, 500, 11.0, (14.0, y, ui.cw - 28.0, 21.0), th.text, CENTER | TAB, PRI);
            }
        }
        Size::Wide => {
            avatar(g, ui, t, 32.0, 36.0, 17.0, &d.login, 18.0);
            t.add(ui, title, TEXT, 600, 14.0, (58.0, 18.0, ui.cw - 72.0, 22.0), th.text, LEFT, PRI);
            t.add(ui, handle.as_str(), TEXT, 500, 11.0, (58.0, 39.5, ui.cw - 72.0, 17.0), th.text, LEFT | TAB, SEC);
            let w = (ui.cw - 24.0 - 12.0) / 3.0;
            for i in 0..3 {
                let x = 12.0 + i as f32 * (w + 6.0);
                stat_panel(g, ui, t, labels[i], values[i], x, 68.0, w, 50.0, 19.0, 11.0);
            }
        }
        Size::Tall => {
            avatar(g, ui, t, 138.0, 62.0, 29.0, &d.login, 31.0);
            t.add(ui, title, TEXT, 600, 16.5, (18.0, 98.0, ui.cw - 36.0, 24.0), th.text, CENTER, PRI);
            t.add(ui, handle.as_str(), TEXT, 500, 11.5, (18.0, 124.0, ui.cw - 36.0, 18.0), th.text, CENTER | TAB, SEC);
            let w = (ui.cw - 36.0 - 12.0) / 3.0;
            for i in 0..3 {
                let x = 18.0 + i as f32 * (w + 6.0);
                stat_panel(g, ui, t, labels[i], values[i], x, 164.0, w, 88.0, 24.0, 11.0);
            }
        }
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = github::snapshot();
    let cy = empty_cy(ui);
    if !snap.enabled {
        let (title, sub) = disabled_texts();
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, title, sub, Some(open_settings_label())) };
        return;
    }
    if snap.user.is_empty() {
        let (title, sub) = username_texts();
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, title, sub, Some(open_settings_label())) };
        return;
    }
    let Some(d) = snap.data.as_ref() else {
        if snap.error {
            let (title, sub) = error_texts();
            unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, title, sub, Some(open_settings_label())) };
        } else {
            let (title, sub) = loading_texts();
            unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, title, sub, None) };
        }
        return;
    };
    draw_profile(g, ui, t, d);
}
