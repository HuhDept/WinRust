use crate::t;

pub fn heading() -> &'static str {
    t!("Совместимость", "Compatibility", ja: "互換性", pt: "Compatibilidade", zh: "兼容性", cs: "Kompatibilita", es: "Compatibilidad", de: "Kompatibilität", fr: "Compatibilité", tr: "Uyumluluk", tw: "相容性", ko: "호환성", uk: "Сумісність", ar: "التوافق", pl: "Zgodność")
}

// A translated warning can inflect the heading (Kompatibilita → kompatibilitu, Uyumluluk → uyumluluğu).
pub fn search_text() -> String {
    format!("{}\n{}\n{}", heading(), warning(), timing())
}

pub fn label() -> &'static str {
    t!("Запускать панель от имени администратора", "Run taskbar as administrator", ja: "管理者としてタスクバーを実行", pt: "Executar a barra como administrador", zh: "以管理员身份运行任务栏", cs: "Spustit hlavní panel jako správce", es: "Ejecutar la barra como administrador", de: "Taskleiste als Administrator starten", fr: "Lancer la barre en administrateur", tr: "Görev çubuğunu yönetici olarak çalıştır", tw: "以系統管理員身分執行工作列", ko: "관리자 권한으로 작업 표시줄 실행", uk: "Запускати панель від імені адміністратора", ar: "تشغيل شريط المهام كمسؤول", pl: "Uruchamiaj pasek zadań jako administrator")
}

pub fn warning() -> &'static str {
    t!("Отключение может улучшить совместимость с другими приложениями, но ограничить работу с программами, запущенными от имени администратора, и их значками в трее.",
        "Turning this off may improve compatibility with other apps but limit interaction with elevated apps and their tray icons.",
        ja: "オフにすると他のアプリとの互換性が向上する場合がありますが、管理者権限で実行中のアプリやトレイアイコンの操作が制限されることがあります。",
        pt: "Desativar pode melhorar a compatibilidade com outros apps, mas limitar a interação com apps executados como administrador e seus ícones na bandeja.",
        zh: "关闭此选项可能会改善与其他应用的兼容性，但也可能限制与以管理员身份运行的应用及其托盘图标的交互。",
        cs: "Vypnutí může zlepšit kompatibilitu s jinými aplikacemi, ale omezit ovládání aplikací spuštěných jako správce a jejich ikon v oznamovací oblasti.",
        es: "Desactivar esta opción puede mejorar la compatibilidad con otras aplicaciones, pero limitar la interacción con las que se ejecutan como administrador y sus iconos de bandeja.",
        de: "Ausschalten kann die Kompatibilität mit anderen Apps verbessern, aber die Bedienung von Apps mit Adminrechten und ihrer Symbole im Infobereich einschränken.",
        fr: "La désactivation peut améliorer la compatibilité avec d’autres applis, mais limiter les interactions avec les applis lancées en administrateur et leurs icônes de notification.",
        tr: "Kapatmak diğer uygulamalarla uyumluluğu artırabilir ancak yönetici olarak çalışan uygulamalarla ve tepsi simgeleriyle etkileşimi sınırlayabilir.",
        tw: "關閉此選項可能改善與其他應用程式的相容性，但也可能限制與以系統管理員身分執行的應用程式及其系統匣圖示的互動。",
        ko: "끄면 다른 앱과의 호환성이 개선될 수 있지만 관리자 권한으로 실행 중인 앱 및 트레이 아이콘 조작이 제한될 수 있습니다.",
        uk: "Вимкнення може покращити сумісність з іншими програмами, але обмежити взаємодію з програмами, запущеними від імені адміністратора, та їхніми значками в треї.",
        ar: "قد يؤدي إيقاف هذا الخيار إلى تحسين التوافق مع التطبيقات الأخرى، لكنه قد يحد من التفاعل مع التطبيقات التي تعمل بصلاحيات المسؤول وأيقوناتها في علبة النظام.", pl: "Wyłączenie tej opcji może poprawić zgodność z innymi aplikacjami, ale ograniczyć obsługę aplikacji uruchomionych jako administrator i ich ikon w zasobniku systemowym.")
}

pub fn timing() -> &'static str {
    t!("При включённом UAC изменение вступит в силу при следующем входе или перезапуске задачи topbar.",
        "With UAC enabled, this applies at next sign-in or when the topbar task restarts.",
        ja: "UAC が有効な場合、次回のサインイン時または topbar タスクの再起動時に適用されます。",
        pt: "Com o UAC ativo, vale no próximo login ou ao reiniciar a tarefa topbar.",
        zh: "启用 UAC 后，更改将在下次登录或重启 topbar 计划任务时生效。",
        cs: "Při zapnutém UAC se změna projeví po dalším přihlášení nebo restartu úlohy topbar.",
        es: "Con UAC activo, se aplica al volver a iniciar sesión o reiniciar la tarea topbar.",
        de: "Bei aktiver Benutzerkontensteuerung (UAC) gilt die Änderung ab der nächsten Anmeldung oder dem Neustart der Aufgabe topbar.",
        fr: "Si l’UAC est activé, le changement prend effet à la prochaine connexion ou au redémarrage de la tâche topbar.",
        tr: "UAC açıksa değişiklik, sonraki oturum açılışında veya topbar görevi yeniden başlatıldığında uygulanır.",
        tw: "啟用 UAC 時，變更會在下次登入或重新啟動 topbar 排程工作時生效。",
        ko: "UAC가 켜져 있으면 다음 로그인 시 또는 topbar 예약 작업을 다시 시작할 때 적용됩니다.",
        uk: "Якщо UAC увімкнено, зміна діятиме після наступного входу або перезапуску завдання topbar.",
        ar: "عند تفعيل التحكم في حساب المستخدم (UAC)، يسري التغيير عند تسجيل الدخول التالي أو إعادة تشغيل مهمة topbar.", pl: "Gdy kontrola konta użytkownika (UAC) jest włączona, zmiana zacznie obowiązywać po ponownym zalogowaniu lub ponownym uruchomieniu zadania topbar.")
}

pub(super) fn unavailable() -> &'static str {
    t!("Изменение недоступно", "Setting unavailable", ja: "設定できません", pt: "Opção indisponível", zh: "设置不可用", cs: "Nastavení není dostupné", es: "Opción no disponible", de: "Einstellung nicht verfügbar", fr: "Option indisponible", tr: "Ayar kullanılamıyor", tw: "設定無法使用", ko: "설정할 수 없음", uk: "Налаштування недоступне", ar: "الإعداد غير متاح", pl: "Ustawienie niedostępne")
}

pub(super) fn update() -> &'static str {
    t!("Обновите WinRust", "Update WinRust to change this setting", ja: "WinRust を更新してください", pt: "Atualize o WinRust", zh: "请更新 WinRust", cs: "Aktualizujte WinRust", es: "Actualiza WinRust", de: "WinRust aktualisieren", fr: "Mettez à jour WinRust", tr: "WinRust'ı güncelleyin", tw: "請更新 WinRust", ko: "WinRust를 업데이트하세요", uk: "Оновіть WinRust", ar: "حدّث WinRust", pl: "Zaktualizuj WinRust, aby zmienić to ustawienie")
}

pub(super) fn canceled() -> &'static str {
    t!("Изменение отменено", "Change canceled", ja: "変更をキャンセルしました", pt: "Alteração cancelada", zh: "已取消更改", cs: "Změna zrušena", es: "Cambio cancelado", de: "Änderung abgebrochen", fr: "Modification annulée", tr: "Değişiklik iptal edildi", tw: "已取消變更", ko: "변경 취소됨", uk: "Зміну скасовано", ar: "أُلغي التغيير", pl: "Anulowano zmianę")
}

pub(super) fn failed() -> &'static str {
    t!("Не удалось изменить задачу topbar", "Could not change the topbar task", ja: "topbar タスクを変更できません", pt: "Falha ao alterar a tarefa topbar", zh: "无法更改 topbar 任务", cs: "Úlohu topbar nelze změnit", es: "No se pudo cambiar la tarea topbar", de: "Aufgabe topbar nicht geändert", fr: "Échec de la modification de topbar", tr: "topbar görevi değiştirilemedi", tw: "無法變更 topbar 工作", ko: "topbar 작업 변경 실패", uk: "Не вдалося змінити завдання topbar", ar: "تعذّر تغيير مهمة topbar", pl: "Nie udało się zmienić zadania topbar")
}
