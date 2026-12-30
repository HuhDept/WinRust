//! Localized chrome labels: views, quick presets, risk badges, list section headers, dynamic summary, and LTSC notice.
use super::*;

pub(crate) fn view_label(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::Desktop => t!("Рабочий стол", "Desktop", id: "Desktop", ja: "デスクトップ", pt: "Área de trabalho", zh: "桌面视图", cs: "Plocha", es: "Escritorio", de: "Desktop", fr: "Bureau", tr: "Masaüstü", tw: "桌面檢視", ko: "데스크톱", uk: "Робочий стіл", ar: "سطح المكتب", pl: "Pulpit"),
        ViewMode::List => t!("Список", "List", id: "Daftar", ja: "リスト", pt: "Lista", zh: "列表视图", cs: "Seznam", es: "Lista", de: "Liste", fr: "Liste", tr: "Liste", tw: "清單檢視", ko: "목록", uk: "Список", ar: "القائمة", pl: "Lista"),
    }
}

pub(crate) fn preset_label(preset: Preset) -> &'static str {
    match preset {
        Preset::AppsOnly => t!("Только программы", "Apps only", id: "Hanya aplikasi", ja: "アプリのみ", pt: "Só apps", zh: "仅应用", cs: "Jen aplikace", es: "Solo apps", de: "Nur Apps", fr: "Apps seules", tr: "Yalnızca uygulamalar", tw: "僅應用程式", ko: "앱만", uk: "Лише програми", ar: "التطبيقات فقط", pl: "Tylko aplikacje"),
        Preset::Balanced => t!("Сбалансированный", "Balanced", id: "Seimbang", ja: "バランス", pt: "Equilibrado", zh: "均衡", cs: "Vyvážený", es: "Equilibrado", de: "Ausgewogen", fr: "Équilibré", tr: "Dengeli", tw: "均衡", ko: "균형", uk: "Збалансований", ar: "متوازن", pl: "Zrównoważony"),
        Preset::Ltsc => t!("Старый ПК / LTSC (эксп.)", "Old PC / LTSC (exp.)", id: "PC lama / LTSC (eks.)", ja: "旧PC / LTSC (実験)", pt: "PC Antigo / LTSC (exp.)", zh: "老电脑 / LTSC（实验）", cs: "Staré PC / LTSC (exp.)", es: "PC Antigua / LTSC (exp.)", de: "Alter PC / LTSC (Exp.)", fr: "Ancien PC / LTSC (exp.)", tr: "Eski PC / LTSC (deneysel)", tw: "舊電腦 / LTSC（實驗）", ko: "구형 PC / LTSC (실험)", uk: "Старий ПК / LTSC (експ.)", ar: "جهاز قديم / LTSC (تجريبي)", pl: "Stary PC / LTSC (eksp.)"),
    }
}

pub(crate) fn ltsc_notice() -> &'static str {
    t!(
        "Профиль «Старый ПК / LTSC» экспериментальный и на 100% обратимый: никогда не включает удаление приложений.",
        "Old PC / LTSC preset is experimental and 100% reversible: it never enables permanent app removal.", id: "Preset PC lama / LTSC bersifat eksperimental dan 100% dapat dibatalkan: preset ini tidak pernah mengaktifkan penghapusan aplikasi permanen.",
        ja: "「旧PC / LTSC」プリセットは実験的かつ 100% 復元可能です。アプリの完全削除は有効になりません。",
        pt: "O perfil PC Antigo / LTSC é experimental e 100% reversível: nunca ativa a remoção permanente de apps.",
        zh: "「老电脑 / LTSC」预设为实验性且 100% 可逆：绝不会自动启用永久移除应用。",
        cs: "Profil Staré PC / LTSC je experimentální a 100% vratný: nikdy neaktivuje trvalé mazání aplikací.",
        es: "Perfil PC Antigua / LTSC (experimental): selección 100% reversible; nunca activa «Quitar aplicaciones».",
        de: "Das Profil „Alter PC / LTSC“ ist experimentell und 100 % umkehrbar: dauerhaftes Löschen bleibt aus.",
        fr: "Le profil Ancien PC / LTSC est expérimental et 100 % réversible : il n’active jamais la suppression définitive.",
        tr: "Eski PC / LTSC ön ayarı deneysel ve %100 geri alınabilirdir; kalıcı uygulama silmeyi asla açmaz.",
        tw: "「舊電腦 / LTSC」預設為實驗性且 100% 可還原：絕不會自動啟用永久移除應用程式。",
        ko: "구형 PC / LTSC 프리셋은 실험적이며 100% 되돌릴 수 있습니다. 영구 앱 제거는 선택되지 않습니다.",
        uk: "Профіль «Старий ПК / LTSC» експериментальний і на 100% зворотний: ніколи не вмикає видалення програм.",
        ar: "ملف «جهاز قديم / LTSC» تجريبي وقابل للعكس بالكامل، ولا يفعّل أبدًا الحذف الدائم للتطبيقات.",
        pl: "Profil Stary PC / LTSC jest eksperymentalny i w 100% odwracalny: nigdy nie włącza trwałego usuwania aplikacji."
    )
}

pub(crate) fn section_header(risk: Risk) -> (&'static str, &'static str) {
    match risk {
        Risk::App => (
            t!("Новые программы", "New apps", id: "Aplikasi baru", ja: "新しいアプリ", pt: "Apps novos", zh: "新增应用", cs: "Nové aplikace", es: "Apps nuevas", de: "Neue Apps", fr: "Nouvelles apps", tr: "Yeni uygulamalar", tw: "新增應用程式", ko: "새 앱", uk: "Нові програми", ar: "تطبيقات جديدة", pl: "Nowe aplikacje"),
            t!("Не меняют Windows", "Do not modify Windows", id: "Jangan ubah Windows", ja: "Windows を変更しません", pt: "Não modificam o Windows", zh: "不修改 Windows", cs: "Nemění Windows", es: "No modifican Windows", de: "Ändern Windows nicht", fr: "Ne modifient pas Windows", tr: "Windows'u değiştirmez", tw: "不修改 Windows", ko: "Windows를 변경하지 않음", uk: "Не змінюють Windows", ar: "لا تغيّر Windows", pl: "Nie zmieniają Windows"),
        ),
        Risk::Replace => (
            t!("Заменяют части Windows", "Replace parts of Windows", id: "Ganti bagian Windows", ja: "Windows の一部を置き換え", pt: "Substituem partes do Windows", zh: "替换 Windows 组件", cs: "Nahrazují části Windows", es: "Reemplazan partes de Windows", de: "Ersetzen Teile von Windows", fr: "Remplacent des parties de Windows", tr: "Windows parçalarını değiştirir", tw: "取代 Windows 元件", ko: "Windows 일부 대체", uk: "Замінюють частини Windows", ar: "تستبدل أجزاء من Windows", pl: "Zastępują części Windows"),
            t!("100% обратимо при удалении", "100% reversible on uninstall", id: "100% dapat dibatalkan saat penghapusan", ja: "アンインストールで 100% 復元可能", pt: "100% reversíveis ao desinstalar", zh: "卸载时可 100% 恢复", cs: "Při odinstalaci 100% vratné", es: "100% reversibles al desinstalar", de: "Bei Deinstallation 100 % umkehrbar", fr: "100 % réversibles à la désinstallation", tr: "Kaldırıldığında %100 geri alınır", tw: "解除安裝時可 100% 還原", ko: "제거 시 100% 복원 가능", uk: "100% зворотно при видаленні", ar: "قابلة للعكس بالكامل عند الإزالة", pl: "100% odwracalne po odinstalowaniu"),
        ),
        Risk::Permanent => (
            t!("Необратимые изменения", "Permanent changes", id: "Perubahan permanen", ja: "元に戻せない変更", pt: "Alterações permanentes", zh: "永久性更改", cs: "Trvalé změny", es: "Cambios permanentes", de: "Dauerhafte Änderungen", fr: "Modifications permanentes", tr: "Kalıcı değişiklikler", tw: "永久性變更", ko: "영구 변경", uk: "Незворотні зміни", ar: "تغييرات دائمة", pl: "Zmiany trwałe"),
            t!("Без автоматического отката", "No automatic undo", id: "Tidak ada pembatalan otomatis", ja: "自動復元なし", pt: "Sem desfazer automático", zh: "无自动撤销", cs: "Bez automatického návratu", es: "Sin vuelta atrás automática", de: "Kein automatisches Rückgängig", fr: "Sans annulation automatique", tr: "Otomatik geri alma yok", tw: "無自動還原", ko: "자동 복구 불가", uk: "Без автоматичного відкату", ar: "دون تراجع تلقائي", pl: "Bez automatycznego cofania"),
        ),
    }
}

pub(crate) fn detail_labels() -> (&'static str, &'static str, &'static str) {
    (
        t!("Что делает:", "What it does:", id: "Apa fungsinya:", ja: "機能:", pt: "O que faz:", zh: "作用：", cs: "Co dělá:", es: "Qué hace:", de: "Was es tut:", fr: "Ce que ça fait :", tr: "Ne yapar:", tw: "功能：", ko: "기능:", uk: "Що робить:", ar: "ماذا يفعل:", pl: "Co robi:"),
        t!("Что меняет:", "What it touches:", id: "Apa yang disentuhnya:", ja: "変更箇所:", pt: "O que toca:", zh: "修改内容：", cs: "Čeho se dotýká:", es: "Qué toca:", de: "Was es ändert:", fr: "Ce que ça modifie :", tr: "Neye dokunur:", tw: "影響範圍：", ko: "변경 대상:", uk: "Що змінює:", ar: "ما يغيّره:", pl: "Co zmienia:"),
        t!("Как вернуть:", "How to undo:", id: "Cara membatalkan:", ja: "戻し方:", pt: "Como desfazer:", zh: "如何撤销：", cs: "Jak vrátit:", es: "Cómo se deshace:", de: "Rückgängig:", fr: "Comment annuler :", tr: "Nasıl geri alınır:", tw: "如何還原：", ko: "되돌리기:", uk: "Як скасувати:", ar: "كيفية التراجع:", pl: "Jak cofnąć:"),
    )
}

pub(crate) fn summary_line(s: Summary) -> String {
    let (a, r, p) = (s.apps, s.replace, s.permanent);
    if s.total() == 0 {
        return t!("Компоненты не выбраны", "No components selected", id: "Tidak ada komponen terpilih", ja: "コンポーネント未選択", pt: "Nenhum componente selecionado", zh: "未选择任何组件", cs: "Žádná vybraná součást", es: "Ningún componente seleccionado", de: "Keine Komponenten ausgewählt", fr: "Aucun composant sélectionné", tr: "Hiçbir bileşen seçilmedi", tw: "未選取任何元件", ko: "선택된 구성 요소 없음", uk: "Компоненти не вибрано", ar: "لم يُحدّد أي مكوّن", pl: "Nie wybrano składników").into();
    }
    if r == 0 && p == 0 {
        return tf!(
            "{a} прилож. · Windows не меняется",
            "{a} apps · Windows stays untouched", id: "{a} aplikasi · Windows tetap tidak disentuh",
            ja: "{a} 個のアプリ · Windows 変更なし",
            pt: "{a} apps · Windows não muda",
            zh: "{a} 个应用 · Windows 保持不变",
            cs: "{a} aplikací · Windows beze změny",
            es: "{a} apps · Windows no cambia",
            de: "{a} Apps · Windows unverändert",
            fr: "{a} apps · Windows reste intact",
            tr: "{a} uygulama · Windows değişmez",
            tw: "{a} 個應用 · Windows 保持不變",
            ko: "앱 {a}개 · Windows 변경 없음",
            uk: "{a} прогр. · Windows не змінюється",
            ar: "{a} تطبيقات · Windows بلا تغيير",
            pl: "{a} aplikacji · Windows bez zmian"
        );
    }
    tf!(
        "{a} прилож. · {r} заменяют Windows · {p} необратимо",
        "{a} apps · {r} replace Windows · {p} irreversible", id: "{a} aplikasi · {r} mengganti Windows · {p} tidak dapat dibalik",
        ja: "アプリ {a} · Windows 置換 {r} · 復元不可 {p}",
        pt: "{a} apps · {r} substituem Windows · {p} irreversíveis",
        zh: "{a} 个应用 · {r} 项替换 Windows · {p} 项不可逆",
        cs: "{a} aplikací · {r} nahrazuje Windows · {p} nevratných",
        es: "{a} apps · {r} reemplazan Windows · {p} irreversibles",
        de: "{a} Apps · {r} ersetzen Windows · {p} dauerhaft",
        fr: "{a} apps · {r} remplacent Windows · {p} irréversibles",
        tr: "{a} uygulama · {r} Windows değişimi · {p} kalıcı",
        tw: "{a} 個應用 · {r} 項取代 Windows · {p} 項不可逆",
        ko: "앱 {a}개 · Windows 대체 {r}개 · 영구 {p}개",
        uk: "{a} прогр. · {r} замінюють Windows · {p} незворотно",
        ar: "{a} تطبيقات · {r} تستبدل Windows · {p} دائمة",
        pl: "{a} aplikacji · {r} zastępuje Windows · {p} nieodwracalnych"
    )
}

pub(crate) fn options_link_label() -> &'static str {
    t!("Настроить ⚙", "Options ⚙", id: "Opsi ⚙", ja: "設定 ⚙", pt: "Opções ⚙", zh: "选项 ⚙", cs: "Možnosti ⚙", es: "Opciones ⚙", de: "Optionen ⚙", fr: "Options ⚙", tr: "Seçenekler ⚙", tw: "選項 ⚙", ko: "옵션 ⚙", uk: "Параметри ⚙", ar: "خيارات ⚙", pl: "Opcje ⚙")
}

pub(crate) fn close_label() -> &'static str {
    t!("Закрыть", "Close", id: "Tutup", ja: "閉じる", pt: "Fechar", zh: "关闭", cs: "Zavřít", es: "Cerrar", de: "Schließen", fr: "Fermer", tr: "Kapat", tw: "關閉", ko: "닫기", uk: "Закрити", ar: "إغلاق", pl: "Zamknij")
}
