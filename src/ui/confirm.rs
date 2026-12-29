//! Confirmation dialogs before installing, removing, updating, or rolling back (always guards `purge`).
use super::*;

pub(crate) unsafe fn confirm_apply(hwnd: HWND) {
    let (rm, add) = diff();
    let purge = needs_purge_confirmation(add.iter().map(|&i| PLUGINS[i].name));
    if !purge && rm.is_empty() && add.iter().all(|&i| replaces_nothing(PLUGINS[i].name)) {
        let h = hwnd as isize;
        return start(hwnd, STARTING, move || apply(h));
    }
    let mut text = String::new();
    if !add.is_empty() {
        text.push_str(&tf!("Будет установлено: {}.", "To be installed: {}.", cs: "K instalaci: {}.", ar: "ستُثبّت: {}.", ja: "インストールされるもの: {}。", pt: "Serão instalados: {}.", zh: "将安装：{}。", es: "Se instalará: {}.", de: "Wird installiert: {}.", fr: "À installer : {}.", tr: "Yüklenecek: {}.", tw: "將安裝：{}。", uk: "Буде встановлено: {}.", pl: "Do zainstalowania: {}.", names(&add)));
    }
    if !rm.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&tf!("Будет удалено: {} (вернутся стандартные части Windows).", "To be removed: {} (the stock Windows parts come back).", cs: "K odebrání: {} (obnoví se původní součásti Windows).", ar: "ستُزال: {} (وتعود أجزاء Windows الأصلية).", ja: "削除されるもの: {} (Windows 標準の部品が元に戻ります)。", pt: "Serão removidos: {} (as partes originais do Windows voltam).", zh: "将移除：{}（系统自带的 Windows 部件会恢复）。", es: "Se quitará: {} (vuelven las partes originales de Windows).", de: "Wird entfernt: {} (die Standardteile von Windows kommen zurück).", fr: "À supprimer : {} (les composants Windows d’origine seront restaurés).", tr: "Kaldırılacak: {} (Windows'un kendi bileşenleri geri gelir).", tw: "將移除：{}（Windows 原廠元件將會還原）。", uk: "Буде видалено: {} (повернуться стандартні компоненти Windows).", pl: "Do usunięcia: {} (wrócą oryginalne elementy Windows).", names(&rm)));
    }
    let mut big: Vec<usize> = add.iter().copied().filter(|&i| PLUGINS[i].name == RUST_EXPLORER || !PLUGINS[i].bulk).collect();
    big.sort_by_key(|&i| PLUGINS[i].name != "purge");
    for i in big {
        let warn = if PLUGINS[i].name == "wintools" { wt_warning(wt_selected(), PLUGINS[i].warn.get()) } else { PLUGINS[i].warn.get().to_string() };
        text.push_str(&format!("\n\n{}: {warn}", PLUGINS[i].title.get()));
        if let Some(note) = (PLUGINS[i].name == RUST_EXPLORER).then(rx_guests_note).flatten() {
            text.push_str(&format!("\n{note}"));
        }
    }
    if !add.is_empty() {
        text.push_str(t!("\n\nТочка восстановления создаётся, если включена защита системы.", "\n\nA restore point is made if System Protection is on.", cs: "\n\nPokud je zapnutá Ochrana systému, vytvoří se bod obnovení.", ar: "\n\nتُنشأ نقطة استعادة إذا كانت حماية النظام مفعّلة.", ja: "\n\nシステムの保護が有効なら復元ポイントを作成します。", pt: "\n\nUm ponto de restauração é criado se a Proteção do Sistema estiver ativa.", zh: "\n\n如果已开启系统保护，安装前会创建还原点。", es: "\n\nSe crea un punto de restauración si la Protección del sistema está activada.", de: "\n\nEin Wiederherstellungspunkt wird erstellt, wenn der Systemschutz aktiviert ist.", fr: "\n\nUn point de restauration est créé si la protection du système est activée.", tr: "\n\nSistem Koruması açıksa geri yükleme noktası oluşturulur.", tw: "\n\n如果已開啟系統保護，將會建立還原點。", uk: "\n\nТочка відновлення створюється, якщо увімкнено захист системи.", pl: "\n\nPunkt przywracania zostanie utworzony, jeśli Ochrona systemu jest włączona."));
    }
    let (title, ok, danger) = if purge {
        (t!("Удалить приложения навсегда?", "Remove apps for good?", cs: "Nevratně odebrat aplikace?", ar: "هل تريد إزالة التطبيقات نهائيًا؟", ja: "アプリを完全に削除しますか?", pt: "Remover os apps de vez?", zh: "永久删除应用？", es: "¿Quitar las aplicaciones para siempre?", de: "Apps dauerhaft entfernen?", fr: "Supprimer définitivement les applications ?", tr: "Uygulamalar kalıcı olarak silinsin mi?", tw: "要永久移除應用程式嗎？", uk: "Видалити програми назавжди?", pl: "Usunąć aplikacje na zawsze?"), t!("Удалить навсегда", "Remove for good", cs: "Nevratně odebrat", ar: "إزالة نهائية", ja: "完全に削除", pt: "Remover de vez", zh: "永久删除", es: "Quitar para siempre", de: "Dauerhaft entfernen", fr: "Supprimer définitivement", tr: "Kalıcı olarak sil", tw: "永久移除", uk: "Видалити назавжди", pl: "Usuń na zawsze"), true)
    } else if add.is_empty() {
        (t!("Удалить выбранное?", "Remove the selected?", cs: "Odebrat vybrané součásti?", ar: "هل تريد إزالة المحددة؟", ja: "選択したものを削除しますか?", pt: "Remover os selecionados?", zh: "移除所选项目？", es: "¿Quitar lo seleccionado?", de: "Auswahl entfernen?", fr: "Supprimer les éléments sélectionnés ?", tr: "Seçilenler kaldırılsın mı?", tw: "要移除選取的項目嗎？", uk: "Видалити вибране?", pl: "Usunąć wybrane?"), t!("Удалить", "Remove", cs: "Odebrat", ar: "إزالة", ja: "削除", pt: "Remover", zh: "移除", es: "Quitar", de: "Entfernen", fr: "Supprimer", tr: "Kaldır", tw: "移除", uk: "Видалити", pl: "Usuń"), true)
    } else if rm.is_empty() {
        (t!("Установить выбранное?", "Install the selected?", cs: "Nainstalovat vybrané součásti?", ar: "هل تريد تثبيت المحددة؟", ja: "選択したものをインストールしますか?", pt: "Instalar os selecionados?", zh: "安装所选项目？", es: "¿Instalar lo seleccionado?", de: "Auswahl installieren?", fr: "Installer les éléments sélectionnés ?", tr: "Seçilenler yüklensin mi?", tw: "要安裝選取的項目嗎？", uk: "Установити вибране?", pl: "Zainstalować wybrane?"), t!("Установить", "Install", cs: "Nainstalovat", ar: "تثبيت", ja: "インストール", pt: "Instalar", zh: "安装", es: "Instalar", de: "Installieren", fr: "Installer", tr: "Yükle", tw: "安裝", ko: "설치", uk: "Установити", pl: "Zainstaluj"), false)
    } else {
        (t!("Применить изменения?", "Apply the changes?", cs: "Použít změny?", ar: "هل تريد تطبيق التغييرات؟", ja: "変更を適用しますか?", pt: "Aplicar as alterações?", zh: "应用更改？", es: "¿Aplicar los cambios?", de: "Änderungen anwenden?", fr: "Appliquer les modifications ?", tr: "Değişiklikler uygulansın mı?", tw: "要套用變更嗎？", uk: "Застосувати зміни?", pl: "Zastosować zmiany?"), t!("Применить", "Apply", cs: "Použít", ar: "تطبيق", ja: "適用", pt: "Aplicar", zh: "应用", es: "Aplicar", de: "Anwenden", fr: "Appliquer", tr: "Uygula", tw: "套用", uk: "Застосувати", pl: "Zastosuj"), false)
    };
    ask(hwnd, Dialog { title: title.into(), text, ok: ok.into(), danger, act: Act::InstallAll });
}

pub(crate) unsafe fn confirm_rollback(hwnd: HWND) {
    ask(hwnd, Dialog {
        title: t!("Удалить WinRust?", "Remove WinRust?", cs: "Odebrat WinRust?", ar: "هل تريد إزالة WinRust؟", ja: "WinRust を削除しますか?", pt: "Remover a WinRust?", zh: "移除 WinRust？", es: "¿Quitar WinRust?", de: "WinRust entfernen?", fr: "Désinstaller WinRust ?", tr: "WinRust kaldırılsın mı?", tw: "要移除 WinRust 嗎？", uk: "Видалити WinRust?", pl: "Usunąć WinRust?").into(),
        text: t!("Все компоненты будут удалены. Вернутся поиск Windows, стандартный диспетчер задач, панель задач и обычный Проводник.", "All components will be removed. Windows Search, the stock Task Manager, the taskbar and regular Explorer come back.", cs: "Všechny součásti budou odebrány. Obnoví se Windows Search, systémový Správce úloh, hlavní panel a běžný Průzkumník.", ar: "ستُزال كل المكونات. وسيعود Windows Search وإدارة المهام الأصلية وشريط المهام ومستكشف الملفات العادي.", ja: "すべてのコンポーネントが削除されます。Windows 検索、標準のタスク マネージャー、タスクバー、通常のエクスプローラーが元に戻ります。", pt: "Todos os componentes serão removidos. A Pesquisa do Windows, o Gerenciador de Tarefas padrão, a barra de tarefas e o Explorer comum voltam.", zh: "所有组件都将被移除。Windows 搜索、系统自带的任务管理器、任务栏和常规资源管理器都会恢复。", es: "Se quitarán todos los componentes. Vuelven la Búsqueda de Windows, el Administrador de tareas original, la barra de tareas y el Explorador normal.", de: "Alle Komponenten werden entfernt. Die Windows-Suche, der Standard-Task-Manager, die Taskleiste und der normale Explorer kommen zurück.", fr: "Tous les composants seront supprimés. La recherche Windows, le Gestionnaire des tâches, la barre des tâches et l’Explorateur seront restaurés.", tr: "Tüm bileşenler kaldırılacak. Windows Arama, yerleşik Görev Yöneticisi, görev çubuğu ve normal Explorer geri gelecek.", tw: "所有元件都將被移除。Windows Search、系統內建的工作管理員、工作列與標準檔案總管將會還原。", uk: "Усі компоненти буде видалено. Повернуться пошук Windows, стандартний диспетчер завдань, панель завдань і звичайний Провідник.", pl: "Wszystkie składniki zostaną usunięte. Wrócą Wyszukiwanie Windows, oryginalny Menedżer zadań, pasek zadań i zwykły Eksplorator.").into(),
        ok: t!("Удалить всё", "Remove all", cs: "Odebrat vše", ar: "إزالة الكل", ja: "すべて削除", pt: "Remover tudo", zh: "全部移除", es: "Quitar todo", de: "Alles entfernen", fr: "Tout supprimer", tr: "Hepsini kaldır", tw: "全部移除", uk: "Видалити все", pl: "Usuń wszystko").into(),
        danger: true,
        act: Act::Rollback,
    });
}

pub(crate) unsafe fn confirm_update(hwnd: HWND) {
    ask(hwnd, Dialog {
        title: t!("Обновить выбранные?", "Update the selected?", cs: "Aktualizovat vybrané součásti?", ar: "هل تريد تحديث المحددة؟", ja: "選択したものを更新しますか?", pt: "Atualizar os selecionados?", zh: "更新所选项目？", es: "¿Actualizar lo seleccionado?", tw: "要更新所選項目嗎？", uk: "Оновити вибрані?", de: "Ausgewählte aktualisieren?", pl: "Zaktualizować wybrane?").into(),
        text: tf!("Будут обновлены из этой версии установщика: {}. Остальные компоненты не трогаются, настройки сохраняются.", "Updated from this installer: {}. The other components are left alone, settings are kept.", cs: "Z tohoto instalátoru se aktualizují: {}. Ostatní součásti a nastavení zůstanou beze změny.", ar: "حُدّثت من هذا المثبّت: {}. وتُترك المكونات الأخرى كما هي، وتبقى الإعدادات.", ja: "このインストーラーから更新: {}。他のコンポーネントは変更されず、設定は保持されます。", pt: "Atualizados a partir deste instalador: {}. Os outros componentes ficam como estão, as configurações são mantidas.", zh: "将用此安装程序更新：{}。其他组件保持不变，设置会保留。", es: "Actualizado desde este instalador: {}. Los demás componentes se dejan como están, la configuración se conserva.", tw: "將由此安裝程式更新：{}。其他元件保持不變，設定將會保留。", uk: "Буде оновлено з цієї версії інсталятора: {}. Інші компоненти залишаться без змін, налаштування збережуться.", de: "Werden aus diesem Installer aktualisiert: {}. Die anderen Komponenten bleiben unberührt, Einstellungen bleiben erhalten.", pl: "Z tego instalatora zostaną zaktualizowane: {}. Inne składniki pozostaną bez zmian, ustawienia zostaną zachowane.", names(&picked())),
        ok: t!("Обновить", "Update", cs: "Aktualizovat", ar: "التحديث", ja: "更新", pt: "Atualizar", zh: "更新", es: "Actualizar", tw: "更新", uk: "Оновити", de: "Aktualisieren", pl: "Aktualizuj").into(),
        danger: false,
        act: Act::UpdatePicked,
    });
}
