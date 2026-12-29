//! Evolved Desktop view: keeps the WinRust mini-desktop aesthetic while adding subtle 3 px impact stripes,
//! lock indicator for `purge`, concise micro-subtitles, hover `?` details buttons, and live summary headline.
use super::*;

pub(crate) const LIT: u32 = rgb(255, 150, 125); // the accent as text on a dark ground
pub(crate) const SOFT: u32 = rgb(222, 232, 242); // small text on the desktop and the footer
pub(crate) const INK: u32 = rgb(52, 59, 66); // text on a grey, not chosen part
pub(crate) const INK_MUTED: u32 = rgb(95, 111, 129); // micro-subtitle on light cards
pub(crate) const SUB_ON: u32 = rgb(183, 194, 207); // micro-subtitle on selected dark cards
pub(crate) const GREY: u32 = rgb(154, 163, 173);

/// How a component looks now.
pub(crate) struct Look {
    pub(crate) on: bool,
    pub(crate) word: Option<(&'static str, bool)>,
    pub(crate) faded: bool,
    pub(crate) now: bool,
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
        let here = || if PLUGINS[i].group != CLEANUP { t!("Установлен", "Installed", cs: "Nainstalováno", ar: "المثبتة", ja: "インストール済み", pt: "Instalado", zh: "已安装", es: "Instalado", de: "Installiert", fr: "Installé", tr: "Yüklü", tw: "已安裝", uk: "Установлено", pl: "Zainstalowano") } else { t!("Применён", "Applied", cs: "Použito", ar: "تم التطبيق", ja: "適用済み", pt: "Aplicado", zh: "已应用", es: "Aplicado", de: "Angewendet", fr: "Appliqué", tr: "Uygulandı", tw: "已套用", uk: "Застосовано", pl: "Zastosowano") };
        let mut l = Look { on: installed, word: None, faded: false, now: false };
        if self.page != 0 {
            if let Some((_, install, err)) = self.results.iter().find(|r| r.0 == i) {
                l.word = Some(match err {
                    Some(_) => (t!("Ошибка", "Failed", cs: "Selhalo", ar: "فشل", ja: "失敗", pt: "Falhou", zh: "失败", es: "Falló", de: "Fehlgeschlagen", fr: "Échec", tr: "Başarısız", tw: "失敗", uk: "Помилка", pl: "Niepowodzenie"), true),
                    None if *install => (here(), false),
                    None => (t!("Удалён", "Removed", cs: "Odebráno", ar: "أُزيل", ja: "削除済み", pt: "Removido", zh: "已移除", es: "Quitado", de: "Entfernt", fr: "Supprimé", tr: "Kaldırıldı", tw: "已移除", uk: "Видалено", pl: "Usunięto"), false),
                });
            } else if let Some(&(_, install)) = self.steps.iter().find(|s| s.0 == i) {
                l.now = self.job == i;
                l.word = Some((if !l.now { t!("В очереди", "Queued", cs: "Ve frontě", ar: "في الانتظار", ja: "待機中", pt: "Na fila", zh: "已排队", es: "En cola", de: "In der Warteschlange", fr: "En attente", tr: "Sırada", tw: "已排入佇列", uk: "У черзі", pl: "W kolejce") } else if install { t!("Установка…", "Installing…", cs: "Instalace…", ar: "جارٍ التثبيت…", ja: "インストール中…", pt: "Instalando…", zh: "正在安装…", es: "Instalando…", de: "Installation läuft …", fr: "Installation…", tr: "Yükleniyor…", tw: "正在安裝…", uk: "Установлення…", pl: "Instalowanie…") } else { t!("Удаление…", "Removing…", cs: "Odebírání…", ar: "جارٍ الإزالة…", ja: "削除中…", pt: "Removendo…", zh: "正在移除…", es: "Quitando…", de: "Wird entfernt …", fr: "Suppression…", tr: "Kaldırılıyor…", tw: "正在移除…", uk: "Видалення…", pl: "Usuwanie…") }, false));
            }
        } else if self.upd {
            let stale = STALE[i].load(Relaxed);
            l.faded = !stale;
            l.on = if stale { PICK[i].load(Relaxed) } else { installed };
            if installed && PLUGINS[i].group != CLEANUP {
                l.word = Some((if !stale { t!("Актуально", "Up to date", cs: "Aktuální", ar: "محدّث", ja: "最新です", pt: "Atualizado", zh: "已是最新", es: "Al día", de: "Aktuell", fr: "À jour", tr: "Güncel", tw: "已是最新版本", ko: "최신 상태입니다", uk: "Актуально", pl: "Aktualne") } else if l.on { t!("Будет обновлён", "Will be updated", cs: "Proběhne aktualizace", ar: "سيُحدّث", ja: "更新されます", pt: "Será atualizado", zh: "将被更新", es: "Se actualizarán", tw: "將會更新", uk: "Буде оновлено", de: "Wird aktualisiert", pl: "Zostanie zaktualizowane") } else { t!("Не меняется", "Left as it is", cs: "Beze změny", ar: "تُرك كما هو", ja: "変更なし", pt: "Fica como está", zh: "保持不变", es: "Se deja como está", tw: "保持不變", uk: "Не змінюється", de: "Bleibt unverändert", pl: "Bez zmian") }, false));
            }
        } else {
            l.on = SELECTED[i].load(Relaxed);
            l.word = if self.rm.contains(&i) {
                Some((t!("Будет удалён", "Will be removed", cs: "Bude odebráno", ar: "سيُزال", ja: "削除されます", pt: "Será removido", zh: "将被移除", es: "Se quitará", de: "Wird entfernt", fr: "Sera supprimé", tr: "Kaldırılacak", tw: "將會移除", uk: "Буде видалено", pl: "Zostanie usunięte"), true))
            } else if self.add.contains(&i) {
                let msg = if PLUGINS[i].name == "wintools" && wt_action() == WtAction::Reconfigure {
                    t!("Будет обновлён", "Will be updated", cs: "Proběhne aktualizace", ja: "更新されます", pt: "Será atualizado", zh: "将被更新", es: "Se actualizarán", tw: "將會更新", uk: "Буде оновлено", de: "Wird aktualisiert", pl: "Zostanie zaktualizowane")
                } else {
                    t!("Будет установлен", "Will be installed", cs: "Bude nainstalováno", ar: "سيُثبّت", ja: "インストールされます", pt: "Será instalado", zh: "将被安装", es: "Se instalará", de: "Wird installiert", fr: "Sera installé", tr: "Yüklenecek", tw: "將會安裝", uk: "Буде встановлено", pl: "Zostanie zainstalowane")
                };
                Some((msg, false))
            } else {
                installed.then(|| (here(), false))
            };
        }
        l
    }
}

pub(super) fn part_at(inside: impl Fn(Box4) -> bool) -> Option<usize> {
    rows().find(|&i| inside(part_box(PLUGINS[i].name)))
}

pub(crate) fn part_box(name: &str) -> Box4 {
    place(name).unwrap_or(if name == "topbar" { [0.0, BAR_T, DESK_W, DESK_H] } else { [0.0; 4] })
}

pub(super) fn gear_box(name: &str) -> Box4 {
    match place(name) {
        Some(b) => [b[2] - 47.0, b[1], b[2] - 27.0, b[1] + 25.0],
        None => [DESK_W - 42.0, BAR_T + 8.0, DESK_W - 14.0, DESK_H - 8.0],
    }
}

pub(crate) fn help_box(name: &str) -> Box4 {
    let has_gear = PLUGINS.iter().find(|p| p.name == name).is_some_and(|p| p.settings);
    match place(name) {
        Some(b) if has_gear => [b[2] - 68.0, b[1], b[2] - 48.0, b[1] + 25.0],
        Some(b) => [b[2] - 47.0, b[1], b[2] - 27.0, b[1] + 25.0],
        None => [DESK_W - 72.0, BAR_T + 8.0, DESK_W - 46.0, DESK_H - 8.0],
    }
}

pub(super) fn gear_at(inside: impl Fn(Box4) -> bool) -> Option<usize> {
    rows().find(|&i| PLUGINS[i].settings && inside(gear_box(PLUGINS[i].name)))
}

pub(super) fn help_at(inside: impl Fn(Box4) -> bool) -> Option<usize> {
    rows().find(|&i| inside(help_box(PLUGINS[i].name)))
}

pub(super) fn primary() -> (String, u8) {
    if PAGE.get() == 3 {
        return (t!("Закрыть", "Close", cs: "Zavřít", ar: "إغلاق", ja: "閉じる", pt: "Fechar", zh: "关闭", es: "Cerrar", de: "Schließen", fr: "Fermer", tr: "Kapat", tw: "關閉", uk: "Закрити", pl: "Zamknij").into(), 0);
    }
    if UPD_ONLY.get() {
        let n_pick = picked().len();
        return if n_pick == 0 { (t!("Ничего не выбрано", "Nothing selected", cs: "Nic není vybráno", ar: "لم يُحدّد شيء", ja: "未選択", pt: "Nada selecionado", zh: "未选择", es: "No hay nada seleccionado", tw: "未選取任何項目", uk: "Нічого не вибрано", de: "Nichts ausgewählt", pl: "Nic nie wybrano").into(), 3) } else { (tf!("Обновить ({n_pick})", "Update ({n_pick})", cs: "Aktualizovat ({n_pick})", ar: "تحديث ({n_pick})", ja: "更新 ({n_pick})", pt: "Atualizar ({n_pick})", zh: "更新（{n_pick}）", es: "Actualizar ({n_pick})", tw: "更新（{n_pick}）", uk: "Оновити ({n_pick})", de: "Aktualisieren ({n_pick})", pl: "Zaktualizuj ({n_pick})"), 0) };
    }
    let (rm, add) = diff();
    match (rm.len(), add.len()) {
        (0, 0) if !rows().any(|i| INSTALLED[i].load(Relaxed)) => (t!("Ничего не выбрано", "Nothing selected", cs: "Nic není vybráno", de: "Nichts ausgewählt", ar: "لم يُحدّد شيء", ja: "未選択", pt: "Nada selecionado", zh: "未选择", es: "No hay nada seleccionado", tw: "未選取任何項目", uk: "Нічого не вибрано", pl: "Nic nie wybrano").into(), 3),
        (0, 0) if any_stale() => (t!("Обновить…", "Update…", cs: "Aktualizovat…", de: "Aktualisieren…", ar: "تحديث…", ja: "更新…", pt: "Atualizar…", zh: "更新…", es: "Actualizar…", tw: "更新…", uk: "Оновити…", pl: "Zaktualizuj…").into(), 0),
        (0, 0) => (t!("Всё актуально", "Up to date", cs: "Aktuální", ar: "محدّث", ja: "最新です", pt: "Atualizado", zh: "已是最新", es: "Al día", de: "Aktuell", fr: "À jour", tr: "Güncel", tw: "已是最新版本", ko: "최신 상태입니다", uk: "Усе актуально", pl: "Aktualne").into(), 3),
        (0, 1) if wt_action() == WtAction::Reconfigure && wt_index() == Some(add[0]) => (t!("Применить", "Apply", cs: "Použít", ja: "適用", pt: "Aplicar", zh: "应用", es: "Aplicar", de: "Anwenden", fr: "Appliquer", tr: "Uygula", tw: "套用", uk: "Застосувати", pl: "Zastosuj").into(), 0),
        (0, a) => (tf!("Установить ({a})", "Install ({a})", cs: "Nainstalovat ({a})", ar: "تثبيت ({a})", ja: "インストール ({a})", pt: "Instalar ({a})", zh: "安装（{a}）", es: "Instalar ({a})", de: "Installieren ({a})", fr: "Installer ({a})", tr: "Yükle ({a})", tw: "安裝（{a}）", uk: "Установити ({a})", pl: "Zainstaluj ({a})"), 0),
        (r, 0) => (tf!("Удалить ({r})", "Remove ({r})", cs: "Odebrat ({r})", ar: "إزالة ({r})", ja: "削除 ({r})", pt: "Remover ({r})", zh: "移除（{r}）", es: "Quitar ({r})", de: "Entfernen ({r})", fr: "Supprimer ({r})", tr: "Kaldır ({r})", tw: "移除（{r}）", uk: "Видалити ({r})", pl: "Usuń ({r})"), 2),
        (r, a) => (tf!("Применить +{a} −{r}", "Apply +{a} −{r}", cs: "Použít +{a} −{r}", ar: "تطبيق +{a} −{r}", ja: "適用 +{a} −{r}", pt: "Aplicar +{a} −{r}", zh: "应用 +{a} −{r}", es: "Aplicar +{a} −{r}", de: "Anwenden +{a} −{r}", fr: "Appliquer +{a} −{r}", tr: "Uygula +{a} -{r}", tw: "套用 +{a} −{r}", uk: "Застосувати +{a} −{r}", pl: "Zastosuj +{a} −{r}"), 0),
    }
}

pub(super) fn secondary() -> Option<(usize, &'static str)> {
    match PAGE.get() {
        3 => Some((ID_BACK, t!("К параметрам", "Options", cs: "Možnosti", ar: "الخيارات", ja: "オプション", pt: "Opções", zh: "选项", es: "Opciones", de: "Zu den Optionen", tr: "Seçenekler", tw: "選項", uk: "До параметрів", pl: "Opcje"))),
        0 if UPD_ONLY.get() => Some((ID_BACK, t!("Назад", "Back", cs: "Zpět", ar: "رجوع", ja: "戻る", pt: "Voltar", zh: "上一步", es: "Atrás", de: "Zurück", fr: "Retour", tr: "Geri", tw: "上一步", ko: "뒤로", uk: "Назад", pl: "Wstecz"))),
        0 if any_stale() && diff() != (vec![], vec![]) => Some((ID_UPD_PAGE, t!("Обновить…", "Update…", cs: "Aktualizovat…", de: "Aktualisieren…", ar: "تحديث…", ja: "更新…", pt: "Atualizar…", zh: "更新…", es: "Actualizar…", tw: "更新…", uk: "Оновити…", pl: "Zaktualizuj…"))),
        _ => None,
    }
}

pub(super) unsafe fn paint(ui: &Ui, s: &State, hover: Option<usize>) {
    ui.gradient([0.0, TOP_H, DESK_W, DESK_H], rgb(15, 42, 71), rgb(40, 112, 160));
    let keep_ws = keep_windows_search();
    for i in rows().filter(|&i| place(PLUGINS[i].name).is_some()) {
        let l = s.look(i);
        let card_hot = hover == Some(ID_CHECK + i) || hover == Some(ID_GEAR + i) || hover == Some(ID_HELP + i) || (PLUGINS[i].name == "wintools" && hover == Some(ID_WT_PILL));
        window(ui, i, &l, card_hot, hover, keep_ws);
        if PLUGINS[i].name == "wintools" && s.page == 0 && !s.upd {
            paint_wt_pill(ui, l.on, hover == Some(ID_WT_PILL));
        }
        if PLUGINS[i].settings && s.page == 0 && !s.upd {
            let fg = match (l.on, hover == Some(ID_GEAR + i)) {
                (true, false) => ON_ACCENT,
                (false, true) => ACCENT,
                _ => INK,
            };
            ui.text_in("\u{E713}", gear_box(PLUGINS[i].name), 12.0, 400, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face());
        }
        if s.page == 0 && (card_hot || INFO_OPEN.get() == Some(i)) {
            let fg = if hover == Some(ID_HELP + i) || INFO_OPEN.get() == Some(i) {
                if l.on { ON_ACCENT } else { ACCENT }
            } else if l.on {
                rgb(255, 215, 204)
            } else {
                INK
            };
            ui.text("?", help_box(PLUGINS[i].name), 12.0, 700, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    }
    if let Some(i) = PLUGINS.iter().position(|p| p.name == "topbar") {
        taskbar(ui, i, s, hover, keep_ws);
    }
    let over = match hover {
        Some(ID_WT_PILL) => wt_index(),
        Some(h) if (ID_CHECK..ID_CHECK + PLUGINS.len()).contains(&h) => Some(h - ID_CHECK),
        Some(h) if (ID_HELP..ID_HELP + PLUGINS.len()).contains(&h) => Some(h - ID_HELP),
        Some(h) if (ID_GEAR..ID_GEAR + PLUGINS.len()).contains(&h) => Some(h - ID_GEAR),
        _ => None,
    };
    desk_headline::headline(ui, s, over);
}

pub(crate) fn pulse() -> f32 {
    let t = clock(1200);
    if t < 0.5 { t * 2.0 } else { 2.0 - t * 2.0 }
}

pub(crate) fn clock(ms: u128) -> f32 {
    (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) % ms) as f32 / ms as f32
}

pub(crate) unsafe fn window(ui: &Ui, i: usize, l: &Look, hot: bool, hover: Option<usize>, keep_ws: bool) {
    let p = &PLUGINS[i];
    let b = part_box(p.name);
    let risk = risk_of(p.name);
    let grow = |d: f32| [b[0] - d, b[1] - d, b[2] + d, b[3] + d];
    let bad = l.word.is_some_and(|w| w.1);
    ui.shape([b[0] - 1.0, b[1] + 3.0, b[2] + 1.0, b[3] + 5.0], 8.0, argb(0, 70));
    if l.now {
        ui.shape(grow(3.0), 9.0, argb(rgb(255, 255, 255), 90 + (165.0 * pulse()) as u8));
    } else if bad {
        ui.shape(grow(3.0), 9.0, argb(rgb(255, 138, 128), 255));
    } else if hot || INFO_OPEN.get() == Some(i) {
        ui.shape(grow(2.0), 8.0, argb(rgb(255, 255, 255), 200));
    }
    let (body, cap, fg) = if l.on { (rgb(28, 31, 34), ACCENT, ON_ACCENT) } else { (rgb(233, 236, 239), rgb(211, 216, 221), INK) };
    let show_help = PAGE.get() == 0 && (hot || INFO_OPEN.get() == Some(i) || hover == Some(ID_HELP + i));
    let right_pad = if p.settings && show_help { 69.0 } else if p.settings || show_help { 48.0 } else { 25.0 };
    let left_pad = if risk == Risk::Permanent { 22.0 } else { 10.0 };
    let name = p.title.get();
    let cap_r = b[2] - right_pad;
    let cap_h = if ui.width(name, 11.5, 600) > cap_r - b[0] - left_pad { 36.0 } else { 25.0 };
    ui.shape([b[0], b[1] + 10.0, b[2], b[3]], 7.0, argb(body, 255));
    ui.shape([b[0], b[1], b[2], b[1] + cap_h], 7.0, argb(cap, 255));
    ui.shape([b[0], b[1] + 10.0, b[2], b[1] + cap_h], 0.0, argb(cap, 255));
    if let Some(stripe) = risk_stripe(risk) {
        ui.shape([b[0], b[1] + 3.0, b[0] + 3.5, b[3] - 3.0], 1.5, argb(stripe, 255));
    }
    if risk == Risk::Permanent {
        ui.text_in("\u{E72E}", [b[0] + 7.0, b[1], b[0] + 20.0, b[1] + 25.0], 10.0, 400, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face());
    }
    let one_line = if cap_h > 30.0 { DT_WORDBREAK | DT_EDITCONTROL } else { DT_SINGLELINE | DT_VCENTER };
    let top = if cap_h > 30.0 { 3.0 } else { 0.0 };
    ui.text(name, [b[0] + left_pad, b[1] + top, cap_r, b[1] + cap_h], 11.5, 600, fg, DT_LEFT | DT_END_ELLIPSIS | one_line);
    ui.text_in(mark(l), [b[2] - 25.0, b[1], b[2] - 7.0, b[1] + 25.0], 11.0, 400, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face());

    let is_wt_pill = p.name == "wintools" && PAGE.get() == 0 && !UPD_ONLY.get();
    let sub_h = 16.0;
    let bottom_used = if is_wt_pill { 46.0 + sub_h } else if l.word.is_some() { 22.0 + sub_h } else { 6.0 + sub_h };
    art(ui, p, [b[0] + 10.0, b[1] + cap_h + 4.0, b[2] - 8.0, b[3] - bottom_used], l.on);

    let sub_b = if is_wt_pill { [b[0] + 8.0, b[3] - 61.0, b[2] - 6.0, b[3] - 45.0] } else if l.word.is_some() { [b[0] + 8.0, b[3] - 37.0, b[2] - 6.0, b[3] - 21.0] } else { [b[0] + 8.0, b[3] - 21.0, b[2] - 6.0, b[3] - 5.0] };
    let info = plugin_info(p.name, keep_ws);
    ui.text(info.sub, sub_b, 10.5, 400, if l.on { SUB_ON } else { INK_MUTED }, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);

    if let Some((word, bad)) = l.word {
        ui.text(word, [b[0] + 8.0, b[3] - 20.0, b[2] - 6.0, b[3] - 4.0], 10.5, 600, word_color(l.on, bad), DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }
    if l.faded {
        ui.shape(b, 7.0, argb(rgb(22, 62, 98), 170));
    }
}

pub(crate) fn mark(l: &Look) -> &'static str {
    if l.on { "\u{E73E}" } else { "\u{E710}" }
}

pub(crate) fn word_color(on: bool, bad: bool) -> u32 {
    match (on, bad) {
        (true, true) => rgb(255, 138, 128),
        (true, false) => LIT,
        (false, true) => rgb(176, 28, 20),
        (false, false) => INK,
    }
}

pub(crate) unsafe fn taskbar(ui: &Ui, i: usize, s: &State, hover: Option<usize>, keep_ws: bool) {
    let (l, b, icons) = (s.look(i), part_box("topbar"), winrust_common::style::icon_face());
    let hot = hover == Some(ID_CHECK + i) || hover == Some(ID_GEAR + i) || hover == Some(ID_HELP + i);
    let (bg, fg) = if l.on { (rgb(21, 24, 27), LIT) } else { (rgb(227, 232, 238), INK) };
    ui.shape(b, 0.0, argb(if hot { lerp(bg, GREY, 0.2) } else { bg }, 255));
    ui.shape([b[0], b[1], b[0] + 3.5, b[3]], 0.0, argb(AMBER_RISK, 255));
    if l.now {
        ui.shape([b[0], b[1], b[2], b[1] + 3.0], 0.0, argb(rgb(255, 255, 255), 90 + (165.0 * pulse()) as u8));
    }
    ui.text_in(mark(&l), [14.0, b[1], 32.0, b[3]], 12.0, 400, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
    let name = format!("{} · {}", PLUGINS[i].title.get(), if l.on { "WinRust" } else { "Windows" });
    ui.text(&name, [40.0, b[1] + 4.0, 380.0, b[1] + 24.0], 12.5, 600, fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    let info = plugin_info("topbar", keep_ws);
    ui.text(info.sub, [40.0, b[1] + 23.0, 380.0, b[3] - 4.0], 10.5, 400, if l.on { SUB_ON } else { INK_MUTED }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    for (k, g) in ["\u{E80A}", "\u{E721}", "\u{E8B7}", "\u{E774}", "\u{E715}"].into_iter().enumerate() {
        let x = DESK_W / 2.0 + (k as f32 - 2.0) * 36.0;
        ui.text_in(g, [x - 14.0, b[1], x + 14.0, b[3]], 17.0, 400, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
    }
    let help = help_box("topbar");
    let gear = gear_box("topbar");
    if let Some((word, bad)) = l.word {
        ui.text(word, [600.0, b[1], help[0] - 10.0, b[3]], 12.0, 600, word_color(l.on, bad), DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    if l.faded {
        ui.shape(b, 0.0, argb(rgb(22, 62, 98), 170));
    }
    if s.page == 0 {
        let hfg = if hover == Some(ID_HELP + i) || INFO_OPEN.get() == Some(i) { ACCENT } else { fg };
        ui.text("?", help, 13.5, 700, hfg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        if !s.upd {
            ui.text_in("\u{E713}", gear, 15.0, 400, if hover == Some(ID_GEAR + i) { ACCENT } else { fg }, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
        }
    }
}
