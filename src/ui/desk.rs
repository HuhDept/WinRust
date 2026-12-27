//! The page: a small Windows desktop. Every component is a window on it (topbar is the taskbar): a click swaps the grey
use super::*;

pub(crate) const LIT: u32 = rgb(255, 150, 125); // the accent as text on a dark ground
pub(crate) const SOFT: u32 = rgb(222, 232, 242); // small text on the desktop and the footer
pub(crate) const GREY: u32 = rgb(154, 163, 173);

/// How a component looks now.
pub(crate) struct Look {
    pub(crate) on: bool,                                // the WinRust part, not the grey Windows one
    pub(crate) word: Option<(&'static str, bool)>,      // its state, true = something goes away or failed
    pub(crate) faded: bool,                             // cannot be clicked in this mode
    pub(crate) now: bool,                               // the running step
}

/// Everything `look` needs, read once per paint.
pub(crate) struct State {
    pub(crate) page: u8,
    pub(crate) upd: bool,
    pub(crate) rm: Vec<usize>,
    pub(crate) add: Vec<usize>,
    pub(crate) steps: Vec<(usize, bool)>,
    pub(crate) results: Vec<(usize, bool, Option<String>)>,
    pub(crate) job: usize,
}
impl State {
    pub(crate) fn read() -> State {
        let (rm, add) = diff();
        State { page: PAGE.get(), upd: UPD_ONLY.get(), rm, add, steps: STEPS.lock().unwrap().clone(), results: RESULTS.lock().unwrap().clone(), job: JOB.load(Relaxed) }
    }

    pub(crate) fn look(&self, i: usize) -> Look {
        let installed = INSTALLED[i].load(Relaxed);
        let here = || if PLUGINS[i].group != CLEANUP { t!("Установлен", "Installed", ar: "المثبتة", ja: "インストール済み", pt: "Instalado", zh: "已安装", es: "Instalado", de: "Installiert", fr: "Installé", tr: "Yüklü", tw: "已安裝", uk: "Установлено", pl: "Zainstalowano") } else { t!("Применён", "Applied", ar: "تم التطبيق", ja: "適用済み", pt: "Aplicado", zh: "已应用", es: "Aplicado", de: "Angewendet", fr: "Appliqué", tr: "Uygulandı", tw: "已套用", uk: "Застосовано", pl: "Zastosowano") };
        let mut l = Look { on: installed, word: None, faded: false, now: false };
        if self.page != 0 {
            if let Some((_, install, err)) = self.results.iter().find(|r| r.0 == i) {
                l.word = Some(match err {
                    Some(_) => (t!("Ошибка", "Failed", ar: "فشل", ja: "失敗", pt: "Falhou", zh: "失败", es: "Falló", de: "Fehlgeschlagen", fr: "Échec", tr: "Başarısız", tw: "失敗", uk: "Помилка", pl: "Niepowodzenie"), true),
                    None if *install => (here(), false),
                    None => (t!("Удалён", "Removed", ar: "أُزيل", ja: "削除済み", pt: "Removido", zh: "已移除", es: "Quitado", de: "Entfernt", fr: "Supprimé", tr: "Kaldırıldı", tw: "已移除", uk: "Видалено", pl: "Usunięto"), false),
                });
            } else if let Some(&(_, install)) = self.steps.iter().find(|s| s.0 == i) {
                l.now = self.job == i;
                l.word = Some((if !l.now { t!("В очереди", "Queued", ar: "في الانتظار", ja: "待機中", pt: "Na fila", zh: "已排队", es: "En cola", de: "In der Warteschlange", fr: "En attente", tr: "Sırada", tw: "已排入佇列", uk: "У черзі", pl: "W kolejce") } else if install { t!("Установка…", "Installing…", ar: "جارٍ التثبيت…", ja: "インストール中…", pt: "Instalando…", zh: "正在安装…", es: "Instalando…", de: "Installation läuft …", fr: "Installation…", tr: "Yükleniyor…", tw: "正在安裝…", uk: "Установлення…", pl: "Instalowanie…") } else { t!("Удаление…", "Removing…", ar: "جارٍ الإزالة…", ja: "削除中…", pt: "Removendo…", zh: "正在移除…", es: "Quitando…", de: "Wird entfernt …", fr: "Suppression…", tr: "Kaldırılıyor…", tw: "正在移除…", uk: "Видалення…", pl: "Usuwanie…") }, false));
            }
        } else if self.upd {
            let stale = STALE[i].load(Relaxed);
            l.faded = !stale;
            l.on = if stale { PICK[i].load(Relaxed) } else { installed };
            if installed && PLUGINS[i].group != CLEANUP {
                l.word = Some((if !stale { t!("Актуально", "Up to date", ar: "محدّث", ja: "最新です", pt: "Atualizado", zh: "已是最新", es: "Al día", de: "Aktuell", fr: "À jour", tr: "Güncel", tw: "已是最新版本", ko: "최신 상태입니다", uk: "Актуально", pl: "Aktualne") } else if l.on { t!("Будет обновлён", "Will be updated", ar: "سيُحدّث", ja: "更新されます", pt: "Será atualizado", zh: "将被更新", es: "Se actualizarán", tw: "將會更新", uk: "Буде оновлено", de: "Wird aktualisiert", pl: "Zostanie zaktualizowane") } else { t!("Не меняется", "Left as it is", ar: "تُرك كما هو", ja: "変更なし", pt: "Fica como está", zh: "保持不变", es: "Se deja como está", tw: "保持不變", uk: "Не змінюється", de: "Bleibt unverändert", pl: "Bez zmian") }, false));
            }
        } else {
            l.on = SELECTED[i].load(Relaxed);
            l.word = if self.rm.contains(&i) {
                Some((t!("Будет удалён", "Will be removed", ar: "سيُزال", ja: "削除されます", pt: "Será removido", zh: "将被移除", es: "Se quitará", de: "Wird entfernt", fr: "Sera supprimé", tr: "Kaldırılacak", tw: "將會移除", uk: "Буде видалено", pl: "Zostanie usunięte"), true))
            } else if self.add.contains(&i) {
                let msg = if PLUGINS[i].name == "wintools" && wt_action() == WtAction::Reconfigure {
                    t!("Будет обновлён", "Will be updated", ja: "更新されます", pt: "Será atualizado", zh: "将被更新", es: "Se actualizarán", tw: "將會更新", uk: "Буде оновлено", de: "Wird aktualisiert", pl: "Zostanie zaktualizowane")
                } else {
                    t!("Будет установлен", "Will be installed", ar: "سيُثبّت", ja: "インストールされます", pt: "Será instalado", zh: "将被安装", es: "Se instalará", de: "Wird installiert", fr: "Sera installé", tr: "Yüklenecek", tw: "將會安裝", uk: "Буде встановлено", pl: "Zostanie zainstalowane")
                };
                Some((msg, false))
            } else {
                installed.then(|| (here(), false))
            };
        }
        l
    }
}

/// The component under the point: a preview window, the preview taskbar, or a sidebar card.
pub(super) fn part_at(inside: impl Fn(Box4) -> bool) -> Option<usize> {
    let preview = rows().find(|&i| {
        let n = PLUGINS[i].name;
        (place(n).is_some() || n == "topbar") && inside(part_box(n))
    });
    preview.or_else(|| sidebar::card_at(inside))
}

pub(crate) fn part_box(name: &str) -> Box4 {
    place(name).unwrap_or(if name == "topbar" { PREVIEW_BAR } else { [0.0; 4] })
}

/// The settings gear in the preview: at the right end of the preview taskbar, or in a preview window's caption before the tick.
pub(super) fn gear_box(name: &str) -> Box4 {
    match place(name) {
        Some(b) => [b[2] - 49.0, b[1], b[2] - 27.0, b[1] + 25.0],
        None => [PREVIEW_BAR[2] - 36.0, PREVIEW_BAR[1] + 6.0, PREVIEW_BAR[2] - 10.0, PREVIEW_BAR[3] - 6.0],
    }
}

/// The plugin whose gear is under the point (preview or sidebar).
pub(super) fn gear_at(inside: impl Fn(Box4) -> bool) -> Option<usize> {
    let preview = rows().find(|&i| {
        let n = PLUGINS[i].name;
        PLUGINS[i].settings && (place(n).is_some() || n == "topbar") && inside(gear_box(n))
    });
    preview.or_else(|| sidebar::gear_at(inside))
}

pub(super) unsafe fn paint(hwnd: HWND, ui: &Ui, hover: Option<usize>) {
    let s = State::read();
    anim::step(hwnd, &s);
    ui.shape([0.0, 0.0, DESK_W, DESK_H], 0.0, argb(SURFACE, 255));
    ui.shape([SPLIT_X, 0.0, SPLIT_X + 1.0, DESK_H], 0.0, argb(CARD_LINE, 255));
    // Left pane outer container card
    ui.round(PREVIEW_CARD, 10.0, PANEL_DARK, rgb(46, 46, 50));
    let prev_title = t!(
        "Предпросмотр рабочего стола", "Interactive Desktop Preview",
        ar: "معاينة سطح المكتب", ja: "デスクトップ プレビュー", pt: "Prévia da área de trabalho", zh: "桌面预览",
        cs: "Náhled plochy", es: "Vista previa del escritorio", de: "Desktop-Vorschau", fr: "Aperçu du bureau",
        tr: "Masaüstü önizlemesi", tw: "桌面預覽", ko: "데스크톱 미리보기", uk: "Попередній перегляд", pl: "Podgląd pulpitu"
    );
    let prev_hint = t!(
        "Нажмите на элемент для переключения", "Click any piece to toggle",
        ar: "انقر على عنصر للتبديل", ja: "クリックして切り替え", pt: "Clique em uma parte para alternar", zh: "点击部件即可切换",
        cs: "Kliknutím přepnete", es: "Haz clic para alternar", de: "Zum Umschalten anklicken", fr: "Cliquez pour activer",
        tr: "Değiştirmek için tıklayın", tw: "點選即可切換", ko: "항목을 클릭해 전환", uk: "Натисніть для перемикання", pl: "Kliknij, aby przełączyć"
    );
    ui.text(prev_title, [PREVIEW_BOX[0], 26.0, 300.0, 48.0], 13.5, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    ui.text(prev_hint, [300.0, 26.0, PREVIEW_BOX[2], 48.0], 11.5, 400, DIM, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

    // Framed live desktop preview: user's real Windows wallpaper (fallback: dark-blue Bloom backdrop)
    ui.round([PREVIEW_BOX[0] - 1.0, PREVIEW_BOX[1] - 1.0, PREVIEW_BOX[2] + 1.0, PREVIEW_BOX[3] + 1.0], 8.0, rgb(10, 20, 40), rgb(52, 58, 70));
    if !anim::paint_wallpaper(ui, PREVIEW_BOX) {
        ui.gradient(PREVIEW_BOX, rgb(8, 18, 38), rgb(15, 36, 72));
        for (b, rad, col, a) in [([120.0, 96.0, 460.0, 420.0], 160.0, rgb(28, 86, 210), 72), ([175.0, 130.0, 415.0, 380.0], 120.0, rgb(48, 122, 245), 95), ([215.0, 175.0, 375.0, 345.0], 80.0, rgb(88, 158, 255), 75), ([230.0, 220.0, 360.0, 350.0], 65.0, rgb(14, 42, 108), 110)] {
            ui.shape(b, rad, argb(col, a));
        }
    }
    desktop_icons(ui);
    for i in rows().filter(|&i| place(PLUGINS[i].name).is_some()) {
        window(ui, i, &s.look(i), hover == Some(ID_CHECK + i));
        if PLUGINS[i].settings && s.page == 0 && !s.upd {
            let fg = if hover == Some(ID_GEAR + i) { TEXT } else { DIM };
            ui.text_in("\u{E713}", gear_box(PLUGINS[i].name), 11.5, 400, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face());
        }
    }
    if let Some(i) = PLUGINS.iter().position(|p| p.name == "topbar") {
        taskbar(ui, i, &s, hover);
    }
    let over = if hover == Some(ID_WT_PILL) { wt_index() } else { hover.filter(|&h| (ID_CHECK..ID_CHECK + PLUGINS.len()).contains(&h)).map(|h| h - ID_CHECK) };
    headline(ui, &s, over);
    sidebar::paint(ui, &s, hover);
    footer(ui, &s, hover);
}

unsafe fn desktop_icons(ui: &Ui) {
    let icons = winrust_common::style::icon_face();
    for (k, (glyph, name)) in [("\u{E7F4}", "This PC"), ("\u{E74D}", "Recycle"), ("\u{E8B7}", "Files")].into_iter().enumerate() {
        let y = 74.0 + (k as f32) * 56.0;
        ui.shape([46.0, y, 78.0, y + 30.0], 6.0, argb(rgb(18, 22, 32), 95));
        ui.text_in(glyph, [46.0, y, 78.0, y + 30.0], 15.0, 400, rgb(228, 236, 248), DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
        ui.text(name, [37.0, y + 32.0, 89.0, y + 47.0], 9.5, 500, rgb(12, 16, 24), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        ui.text(name, [36.0, y + 31.0, 88.0, y + 46.0], 9.5, 500, rgb(232, 238, 246), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
}

/// 0..1 and back, for the outline of the running step.
pub(crate) fn pulse() -> f32 {
    let t = clock(1200);
    if t < 0.5 { t * 2.0 } else { 2.0 - t * 2.0 }
}

/// Position inside a repeating `ms` long cycle, 0..1.
pub(crate) fn clock(ms: u128) -> f32 {
    (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) % ms) as f32 / ms as f32
}

pub(crate) unsafe fn window(ui: &Ui, i: usize, l: &Look, hot: bool) {
    let (p, b, t) = (&PLUGINS[i], part_box(PLUGINS[i].name), anim::progress(i));
    let bad = l.word.is_some_and(|w| w.1);
    ui.shape([b[0], b[1] + 4.0, b[2], b[3] + 6.0], 8.0, argb(0, 95));
    let rim = if l.now {
        argb(rgb(255, 255, 255), 90 + (165.0 * pulse()) as u8)
    } else if bad {
        argb(rgb(235, 118, 108), 255)
    } else if hot {
        argb(lerp(rgb(110, 120, 138), ACCENT, 0.55), 235)
    } else {
        argb(lerp(rgb(64, 72, 86), lerp(ACCENT, rgb(70, 74, 84), 0.58), t), 220)
    };
    ui.shape([b[0] - 1.0, b[1] - 1.0, b[2] + 1.0, b[3] + 1.0], 8.0, rim);
    let body = lerp(rgb(34, 40, 52), rgb(22, 24, 28), t);
    let cap = lerp(rgb(44, 52, 66), rgb(32, 34, 40), t);
    let fg = lerp(rgb(176, 184, 198), TEXT, t);
    let cap_r = b[2] - if p.settings { 48.0 } else { 28.0 };
    let cap_h = 26.0;
    ui.shape([b[0], b[1] + 8.0, b[2], b[3]], 7.0, argb(body, 238));
    ui.shape([b[0], b[1], b[2], b[1] + cap_h], 7.0, argb(cap, 248));
    ui.shape([b[0], b[1] + 8.0, b[2], b[1] + cap_h], 0.0, argb(cap, 248));
    ui.text(p.title.get(), [b[0] + 10.0, b[1], cap_r, b[1] + cap_h], 11.5, 600, fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    check_badge(ui, [b[2] - 22.0, b[1] + 5.0, b[2] - 6.0, b[1] + 21.0], t);
    let foot = if l.word.is_some() { 22.0 } else { 8.0 };
    art(ui, p, [b[0] + 8.0, b[1] + cap_h + 6.0, b[2] - 8.0, b[3] - foot], l.on);
    if let Some((word, bad)) = l.word {
        ui.text(word, [b[0] + 8.0, b[3] - 20.0, b[2] - 8.0, b[3] - 4.0], 10.5, 600, word_color(l.on, bad), DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }
    if l.faded {
        ui.shape(b, 7.0, argb(rgb(14, 20, 34), 175));
    }
}

pub(crate) fn word_color(on: bool, bad: bool) -> u32 {
    if bad { rgb(255, 138, 128) } else if on { LIT } else { DIM }
}

pub(crate) unsafe fn taskbar(ui: &Ui, i: usize, s: &State, hover: Option<usize>) {
    let (l, b, icons, t) = (s.look(i), part_box("topbar"), winrust_common::style::icon_face(), anim::progress(i));
    let hot = hover == Some(ID_CHECK + i);
    let bg = lerp(rgb(28, 36, 52), rgb(20, 22, 27), t);
    let fg = lerp(rgb(180, 192, 210), TEXT, t);
    ui.shape(b, 0.0, argb(if hot { lerp(bg, GREY, 0.14) } else { bg }, 236));
    let top_col = if l.now { argb(rgb(255, 255, 255), 90 + (165.0 * pulse()) as u8) } else { argb(lerp(rgb(64, 78, 102), ACCENT, t), 210) };
    ui.shape([b[0], b[1], b[2], b[1] + 1.5], 0.0, top_col);
    check_badge(ui, [b[0] + 10.0, b[1] + 12.0, b[0] + 26.0, b[1] + 28.0], t);
    let name = format!("{} · {}", PLUGINS[i].title.get(), if l.on { "WinRust" } else { "Windows" });
    ui.text(&name, [b[0] + 32.0, b[1], b[0] + 190.0, b[3]], 11.5, 600, fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    let mid = (b[0] + b[2]) / 2.0;
    for (k, g) in ["\u{E80A}", "\u{E721}", "\u{E8B7}", "\u{E774}", "\u{E715}"].into_iter().enumerate() {
        let x = mid + (k as f32 - 2.0) * 26.0;
        ui.text_in(g, [x - 11.0, b[1], x + 11.0, b[3]], 14.0, 400, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
    }
    let gear = gear_box("topbar");
    if let Some((word, bad)) = l.word {
        ui.text(word, [mid + 72.0, b[1], gear[0] - 6.0, b[3]], 10.5, 600, word_color(l.on, bad), DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    if l.faded {
        ui.shape(b, 0.0, argb(rgb(14, 20, 34), 175));
    }
    if s.page == 0 && !s.upd {
        ui.text_in("\u{E713}", gear, 13.0, 400, if hover == Some(ID_GEAR + i) { TEXT } else { DIM }, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
    }
}

/// The headline under the windows and the lines below it: what the pointed component does, else what will or did happen.
pub(crate) unsafe fn headline(ui: &Ui, s: &State, over: Option<usize>) {
    let (msg, ok) = MSG.lock().unwrap().clone();
    let all = REMOVING_ALL.get();
    let red = rgb(255, 176, 168);
    let (head, sub, fg) = match s.page {
        0 => {
            let head = if s.upd { t!("Обновление", "Update", ja: "更新", pt: "Atualização", zh: "更新", es: "Actualizar", tw: "更新", uk: "Оновлення", ar: "التحديث", de: "Update", pl: "Aktualizacja") } else { t!("Щёлкните по тому, что хотите заменить", "Click what you want to replace", ja: "置き換えたいものをクリックしてください", pt: "Clique no que você quer substituir", zh: "点击想要替换的部分", cs: "Klikněte na to, co chcete nahradit", es: "Haz clic en lo que quieras reemplazar", de: "Klicken Sie auf das, was Sie ersetzen möchten", fr: "Cliquez sur ce que vous voulez remplacer", tr: "Değiştirmek istediğinize tıklayın", tw: "點選想要取代的部分", ko: "바꾸고 싶은 것을 클릭하세요", uk: "Клацніть те, що хочете замінити", ar: "انقر على ما تريد استبداله", pl: "Kliknij to, co chcesz zastąpić") };
            let (sub, fg) = if let Some(i) = over {
                let d = if PLUGINS[i].name == "wintools" { wt_hover_desc(PLUGINS[i].desc.get()) } else { kept_text(PLUGINS[i].name).unwrap_or(PLUGINS[i].desc.get()).to_string() };
                (d, SOFT)
            } else if !msg.is_empty() {
                (msg, if ok { SOFT } else { red })
            } else if !winrust_common::proc::elevated() {
                (t!("Нет прав администратора: запустите от имени администратора", "Not an administrator: run the installer as administrator", ar: "لست مسؤولًا: شغّل المثبّت كمسؤول", ja: "管理者ではありません: 管理者として実行してください", pt: "Sem direitos de administrador: execute como administrador", zh: "没有管理员权限：请以管理员身份运行", es: "Sin permisos de administrador: ejecuta el instalador como administrador", de: "Kein Administrator: Starten Sie das Setup als Administrator", fr: "Vous n’êtes pas administrateur : relancez l’installeur en tant qu’administrateur", tr: "Yönetici izni yok: kurucuyu yönetici olarak aç", tw: "沒有系統管理員權限：請以系統管理員身分執行安裝程式", ko: "관리자 권한이 없습니다. 설치 프로그램을 관리자 권한으로 실행하세요.", uk: "Немає прав адміністратора: запустіть від імені адміністратора", pl: "Brak uprawnień administratora: uruchom instalator jako administrator").into(), red)
            } else if s.upd {
                (t!("Отмеченное обновится из этой версии установщика. Настройки сохраняются.", "The ticked components are updated from this installer. Settings are kept.", ar: "تُحدّث المكونات المحددة من هذا المثبّت. وتبقى الإعدادات كما هي.", ja: "チェックしたものをこのインストーラーから更新します。設定は保持されます。", pt: "Os marcados são atualizados a partir deste instalador. As configurações são mantidas.", zh: "勾选的组件将用此安装程序更新，设置会保留。", es: "Los componentes marcados se actualizan desde este instalador. La configuración se conserva.", tw: "已勾選的元件將由此安裝程式進行更新，設定將會保留。", uk: "Позначені компоненти оновляться з цієї версії інсталятора. Параметри зберігаються.", de: "Die angehakten Komponenten werden aus diesem Installer aktualisiert. Einstellungen bleiben erhalten.", pl: "Zaznaczone składniki zostaną zaktualizowane z tego instalatora. Ustawienia zostaną zachowane.").into(), SOFT)
            } else if s.add.is_empty() {
                (t!("Наведите на компонент, чтобы прочитать, что он меняет.", "Point at a component to read what it changes.", ar: "أشِر إلى مكوّن لقراءة ما يغيّره.", ja: "コンポーネントにポインターを合わせると、何が変わるかが表示されます。", pt: "Aponte para um componente para ler o que ele altera.", zh: "将指针移到组件上，即可查看它会更改什么。", es: "Pasa el puntero por un componente para leer qué cambia.", de: "Zeigen Sie auf eine Komponente, um zu lesen, was sie ändert.", fr: "Survolez un composant pour voir les modifications qu’il apporte.", tr: "Neyi değiştirdiğini görmek için bileşenin üzerine gel.", tw: "將游標移至元件上方，即可檢視其變更內容。", uk: "Наведіть на компонент, щоб прочитати, що він змінює.", pl: "Wskaż składnik, aby przeczytać, co zmienia.").into(), SOFT)
            } else if s.add.iter().any(|&i| PLUGINS[i].name == "purge") {
                (t!("Удалённые приложения Windows не вернуть. Остальное можно отменить.", "The removed Windows apps do not come back. Everything else can be undone.", ar: "لا تعود تطبيقات Windows المزالة. ويمكن التراجع عن كل ما عداها.", ja: "削除した Windows アプリは元に戻せません。それ以外は元に戻せます。", pt: "Os apps do Windows removidos não voltam. O resto pode ser desfeito.", zh: "移除的 Windows 应用无法恢复，其他更改都可以撤销。", cs: "Odebrané aplikace Windows se nevrátí. Vše ostatní lze vrátit zpět.", es: "Las aplicaciones de Windows quitadas no vuelven. Lo demás se puede deshacer.", de: "Entfernte Windows-Apps kommen nicht zurück. Alles andere lässt sich rückgängig machen.", fr: "Les applications Windows supprimées ne reviennent pas. Le reste peut être annulé.", tr: "Kaldırılan Windows uygulamaları geri gelmez. Geri kalan her şey geri alınabilir.", tw: "移除的 Windows 應用程式無法復原，其他變更都可以還原。", ko: "제거한 Windows 앱은 되돌릴 수 없습니다. 나머지는 모두 되돌릴 수 있습니다.", uk: "Видалені програми Windows не повернути. Решту можна скасувати.", pl: "Usunięte aplikacje Windows nie wrócą. Wszystko inne można cofnąć.").into(), red)
            } else if s.rm.is_empty() && s.add.iter().all(|&i| PLUGINS[i].group == APPS) {
                (t!("Windows не меняется, добавятся только программы.", "Windows stays as it is, only programs are added.", ar: "يبقى Windows كما هو، وتُضاف البرامج فقط.", ja: "Windows は変更されず、プログラムが追加されるだけです。", pt: "O Windows não muda, só são adicionados programas.", zh: "Windows 保持不变，只会添加程序。", cs: "Windows se nemění, pouze přibudou programy.", es: "Windows no cambia, solo se agregan programas.", de: "Windows bleibt unverändert, es kommen nur Programme hinzu.", fr: "Windows ne change pas, seuls des programmes sont ajoutés.", tr: "Windows değişmez, yalnızca programlar eklenir.", tw: "Windows 保持不變，只會新增程式。", ko: "Windows는 그대로이고 프로그램만 추가됩니다.", uk: "Windows не змінюється, додадуться лише програми.", pl: "Windows pozostaje bez zmian, dodawane są tylko programy.").into(), SOFT)
            } else {
                (t!("Части Windows изменятся. Всё можно вернуть.", "Parts of Windows will change. All of it can be undone.", ar: "ستتغير أجزاء من Windows. ويمكن التراجع عن كل ذلك.", ja: "Windows の一部が変わります。すべて元に戻せます。", pt: "Partes do Windows vão mudar. Tudo pode ser desfeito.", zh: "Windows 的部分组件会改变，全部可以恢复。", cs: "Části Windows se změní. Vše lze vrátit zpět.", es: "Cambiarán partes de Windows. Todo se puede deshacer.", de: "Teile von Windows ändern sich. Alles lässt sich rückgängig machen.", fr: "Des parties de Windows vont changer. Tout peut être annulé.", tr: "Windows'un bazı parçaları değişecek. Hepsi geri alınabilir.", tw: "Windows 的部分元件會改變，全部可以還原。", ko: "Windows의 일부가 바뀝니다. 모두 되돌릴 수 있습니다.", uk: "Частини Windows зміняться. Усе можна повернути.", pl: "Części Windows zostaną zmienione. Wszystko można cofnąć.").into(), SOFT)
            };
            (head, sub, fg)
        }
        2 => {
            let head = if all { t!("Удаление WinRust", "Removing WinRust", ar: "جارٍ إزالة WinRust", ja: "WinRust を削除しています", pt: "Removendo a WinRust", zh: "正在移除 WinRust", es: "Quitando WinRust", de: "WinRust wird entfernt", fr: "Désinstallation de WinRust", tr: "WinRust kaldırılıyor", tw: "正在移除 WinRust", uk: "Видалення WinRust", pl: "Usuwanie WinRust") } else { t!("Установка WinRust", "Installing WinRust", ar: "جارٍ تثبيت WinRust", ja: "WinRust をインストールしています", pt: "Instalando a WinRust", zh: "正在安装 WinRust", es: "Instalando WinRust", de: "WinRust wird installiert", fr: "Installation de WinRust", tr: "WinRust yükleniyor", tw: "正在安裝 WinRust", uk: "Установлення WinRust", pl: "Instalowanie WinRust") };
            let now = match s.steps.iter().position(|&(i, _)| i == s.job) {
                _ if all => t!("Возвращаются стандартные части Windows…", "Bringing the stock Windows parts back…", ar: "جارٍ إعادة أجزاء Windows الأصلية…", ja: "Windows 標準の部品を戻しています…", pt: "Trazendo de volta as partes originais do Windows…", zh: "正在恢复系统自带的 Windows 部件…", es: "Devolviendo las partes originales de Windows…", de: "Die Standardteile von Windows werden wiederhergestellt …", fr: "Restauration des composants Windows d’origine…", tr: "Windows'un kendi bileşenleri geri getiriliyor…", tw: "正在還原 Windows 原廠元件…", uk: "Повертаються стандартні компоненти Windows…", pl: "Przywracanie oryginalnych elementów Windows…").to_string(),
                Some(q) => format!("{}: {}  ({} / {})", if s.steps[q].1 { t!("Устанавливается", "Installing", ar: "جارٍ التثبيت", ja: "インストール中", pt: "Instalando", zh: "正在安装", es: "Instalando", de: "Wird installiert", fr: "Installation en cours", tr: "Yükleniyor", tw: "正在安裝", uk: "Встановлюється", pl: "Instalowanie") } else { t!("Удаляется", "Removing", ar: "جارٍ الإزالة", ja: "削除中", pt: "Removendo", zh: "正在移除", es: "Quitando", de: "Wird entfernt", fr: "Suppression", tr: "Kaldırılıyor", tw: "正在移除", uk: "Видаляється", pl: "Usuwanie") }, PLUGINS[s.job].title.get(), q + 1, s.steps.len()),
                None => t!("Подготовка и точка восстановления…", "Preparing and making a restore point…", ar: "جارٍ التحضير وإنشاء نقطة استعادة…", ja: "準備と復元ポイントの作成中…", pt: "Preparando e criando um ponto de restauração…", zh: "正在准备并创建还原点…", es: "Preparando y creando un punto de restauración…", de: "Vorbereitung und Erstellen eines Wiederherstellungspunkts …", fr: "Préparation et création d’un point de restauration…", tr: "Hazırlanıyor ve geri yükleme noktası oluşturuluyor…", tw: "正在準備並建立還原點…", uk: "Підготовка й створення точки відновлення…", pl: "Przygotowywanie i tworzenie punktu przywracania…").to_string(),
            };
            (head, format!("{now}\n{}", t!("Не закрывайте окно до конца. Экран может мигнуть, пока меняются части Windows.", "Keep the window open until it finishes. The screen may flicker while Windows parts are swapped.", ar: "أبقِ النافذة مفتوحة حتى ينتهي. قد تومض الشاشة أثناء تبديل أجزاء Windows.", ja: "完了するまでウィンドウを閉じないでください。Windows の部品を入れ替える間、画面がちらつくことがあります。", pt: "Mantenha a janela aberta até terminar. A tela pode piscar enquanto partes do Windows são trocadas.", zh: "完成之前请不要关闭窗口。替换 Windows 部件时屏幕可能会闪烁。", es: "Deja la ventana abierta hasta que termine. La pantalla puede parpadear mientras se cambian partes de Windows.", de: "Lassen Sie das Fenster geöffnet, bis der Vorgang abgeschlossen ist. Der Bildschirm kann flackern, während Windows-Teile ausgetauscht werden.", fr: "Gardez cette fenêtre ouverte jusqu’à la fin. L’écran peut clignoter pendant le remplacement des composants Windows.", tr: "İşlem bitene kadar pencereyi açık tut. Windows bileşenleri değişirken ekran titreyebilir.", tw: "完成前請勿關閉此視窗。取代 Windows 元件時，螢幕可能會閃爍。", uk: "Не закривайте вікно до завершення. Екран може блимнути, поки замінюються компоненти Windows.", pl: "Nie zamykaj okna do zakończenia. Ekran może migotać podczas podmiany elementów Windows.")), SOFT)
        }
        _ => {
            let head = match (ok, all) {
                (true, true) => t!("WinRust удалён", "WinRust has been removed", ar: "أُزيل WinRust", ja: "WinRust を削除しました", pt: "A WinRust foi removida", zh: "WinRust 已移除", es: "WinRust se ha quitado", de: "WinRust wurde entfernt", fr: "WinRust a été désinstallé", tr: "WinRust kaldırıldı", tw: "WinRust 已移除", uk: "WinRust видалено", pl: "Usunięto WinRust"),
                (true, false) => t!("Установка WinRust завершена", "WinRust setup has finished", ar: "انتهى إعداد WinRust", ja: "WinRust のセットアップが完了しました", pt: "A instalação da WinRust terminou", zh: "WinRust 安装已完成", es: "La instalación de WinRust ha terminado", de: "Das WinRust-Setup ist abgeschlossen", fr: "L’installation de WinRust est terminée", tr: "WinRust kurulumu tamamlandı", tw: "WinRust 安裝已完成", uk: "Установлення WinRust завершено", pl: "Zakończono instalację WinRust"),
                (false, _) => t!("Готово, но не всё получилось", "Finished, but not everything worked", ar: "انتهى، لكن لم ينجح كل شيء", ja: "完了しましたが、一部失敗しました", pt: "Concluído, mas nem tudo funcionou", zh: "已完成，但有部分失败", es: "Terminó, pero no todo funcionó", de: "Abgeschlossen, aber nicht alles hat funktioniert", fr: "Terminé, mais certaines opérations ont échoué", tr: "Bitti ama bazı şeyler yolunda gitmedi", tw: "已完成，但部分項目發生問題", uk: "Завершено, але не все вдалося", pl: "Zakończono, ale nie wszystko się udało"),
            };
            let sub = if !ok {
                // the pointed component's own error, else all of them
                over.and_then(|i| s.results.iter().find(|r| r.0 == i)).and_then(|r| r.2.clone()).unwrap_or(msg)
            } else if all {
                t!("Вернулись поиск Windows, стандартный диспетчер задач, панель задач и Проводник.", "Windows Search, the stock Task Manager, the taskbar and Explorer are back.", ar: "عاد Windows Search وإدارة المهام الأصلية وشريط المهام ومستكشف الملفات.", ja: "Windows 検索、標準のタスク マネージャー、タスクバー、エクスプローラーが戻りました。", pt: "A Pesquisa do Windows, o Gerenciador de Tarefas padrão, a barra de tarefas e o Explorer voltaram.", zh: "Windows 搜索、系统任务管理器、任务栏和资源管理器都已恢复。", es: "Volvieron la Búsqueda de Windows, el Administrador de tareas original, la barra de tareas y el Explorador.", de: "Die Windows-Suche, der Standard-Task-Manager, die Taskleiste und der Explorer sind wieder da.", fr: "La recherche Windows, le Gestionnaire des tâches, la barre des tâches et l’Explorateur sont restaurés.", tr: "Windows Arama, eski Görev Yöneticisi, görev çubuğu ve Explorer geri geldi.", tw: "Windows Search、系統工作管理員、工作列與檔案總管皆已還原。", uk: "Повернулися пошук Windows, стандартний диспетчер завдань, панель завдань і Провідник.", pl: "Wyszukiwanie Windows, oryginalny Menedżer zadań, pasek zadań i Eksplorator wróciły.").to_string()
            } else {
                format!("{}\n{msg}", t!("Компоненты уже работают. Перезагрузка не обязательна.", "The components are already running. No restart is needed.", ar: "المكونات تعمل بالفعل. لا حاجة إلى إعادة التشغيل.", ja: "コンポーネントはすでに動作しています。再起動は不要です。", pt: "Os componentes já estão funcionando. Não é preciso reiniciar.", zh: "组件已在运行，无需重启。", es: "Los componentes ya están en marcha. No hace falta reiniciar.", de: "Die Komponenten laufen bereits. Ein Neustart ist nicht nötig.", fr: "Les composants sont déjà actifs. Aucun redémarrage n’est nécessaire.", tr: "Bileşenler çalışıyor. Yeniden başlatmana gerek yok.", tw: "元件已在執行中，無須重新啟動。", uk: "Компоненти вже працюють. Перезавантаження не обов'язкове.", pl: "Składniki już działają. Ponowne uruchomienie nie jest potrzebne."))
            };
            (head, sub, if ok { SOFT } else { red })
        }
    };
    ui.round(STATUS_BOX, 8.0, CARD, CARD_LINE);
    ui.text(head, [STATUS_BOX[0] + 14.0, STATUS_BOX[1] + 7.0, STATUS_BOX[2] - 14.0, STATUS_BOX[1] + 27.0], 12.5, 600, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    ui.text(&sub, [STATUS_BOX[0] + 14.0, STATUS_BOX[1] + 28.0, STATUS_BOX[2] - 14.0, STATUS_BOX[3] - 6.0], 11.5, 400, fg, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
}
