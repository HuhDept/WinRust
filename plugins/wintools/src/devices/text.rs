//! The words of the window: commands, states, and what to do about a problem.
use super::Dev;
use winrust_common::{t, tf};

/// The label of a command, the same in the menu, in the right-click menu and on a button.
pub(super) fn label(cmd: usize) -> &'static str {
    match cmd {
        1 => t!("Включить", "Enable", ar: "تمكين", zh: "启用", tw: "啟用", uk: "Увімкнути", es: "Habilitar", fr: "Activer", de: "Aktivieren", tr: "Etkinleştir", pl: "Włącz"),
        2 => t!("Отключить…", "Disable…", ar: "تعطيل…", zh: "禁用…", tw: "停用…", uk: "Вимкнути…", es: "Deshabilitar…", fr: "Désactiver…", de: "Deaktivieren…", tr: "Devre dışı bırak…", pl: "Wyłącz…"),
        6 => t!("Обновить драйвер…", "Update driver…", ar: "تحديث برنامج التشغيل…", zh: "更新驱动程序…", tw: "更新驅動程式…", uk: "Оновити драйвер…", es: "Actualizar controlador…", fr: "Mettre à jour le pilote…", de: "Treiber aktualisieren…", tr: "Sürücüyü güncelleştir…", pl: "Aktualizuj sterownik…"),
        7 => t!("Откатить драйвер…", "Roll back driver…", ar: "استرجاع برنامج التشغيل…", zh: "回退驱动程序…", tw: "回復驅動程式…", uk: "Відкотити драйвер…", es: "Volver al controlador anterior…", fr: "Restaurer le pilote précédent…", de: "Vorherigen Treiber wiederherstellen…", tr: "Sürücüyü geri al…", pl: "Przywróć sterownik…"),
        8 => t!("Удалить устройство…", "Uninstall device…", ar: "إلغاء تثبيت الجهاز…", zh: "卸载设备…", tw: "解除安裝裝置…", uk: "Видалити пристрій…", es: "Desinstalar dispositivo…", fr: "Désinstaller le périphérique…", de: "Gerät deinstallieren…", tr: "Aygıtı kaldır…", pl: "Odinstaluj urządzenie…"),
        10 => t!("Свойства", "Properties", ar: "خصائص", zh: "属性", tw: "內容", ja: "プロパティ", ko: "속성", pt: "Propriedades", uk: "Властивості", es: "Propiedades", fr: "Propriétés", de: "Eigenschaften", tr: "Özellikler", pl: "Właściwości"),
        3 => t!("Искать новое оборудование", "Scan for hardware changes", ar: "البحث عن تغييرات الأجهزة", zh: "扫描检测硬件改动", tw: "掃描硬體變更", uk: "Шукати нове обладнання", es: "Buscar cambios de hardware", fr: "Rechercher les modifications du matériel", de: "Nach geänderter Hardware suchen", tr: "Donanım değişikliklerini tara", pl: "Skanuj w poszukiwaniu zmian sprzętu"),
        4 => t!("Обновить\tF5", "Refresh\tF5", ar: "تحديث\tF5", zh: "刷新\tF5", tw: "重新整理\tF5", uk: "Оновити\tF5", es: "Actualizar\tF5", fr: "Actualiser\tF5", de: "Aktualisieren\tF5", tr: "Yenile\tF5", pl: "Odśwież\tF5"),
        5 => t!("Перезапустить от администратора", "Restart as administrator", ar: "إعادة التشغيل كمسؤول", zh: "以管理员身份重新启动", tw: "以系統管理員身分重新啟動", uk: "Перезапустити від адміністратора", es: "Reiniciar como administrador", fr: "Redémarrer en tant qu’administrateur", de: "Als Administrator neu starten", tr: "Yönetici olarak yeniden başlat", pl: "Uruchom ponownie jako administrator"),
        9 => t!("Показать или скрыть отсутствующие", "Show or hide absent devices", ar: "إظهار الأجهزة الغائبة أو إخفاؤها", zh: "显示或隐藏未连接的设备", tw: "顯示或隱藏未連線的裝置", uk: "Показати або приховати відсутні", es: "Mostrar u ocultar dispositivos ausentes", fr: "Afficher ou masquer les périphériques absents", de: "Nicht angeschlossene Geräte ein- oder ausblenden", tr: "Bağlı olmayan aygıtları göster veya gizle", pl: "Pokaż lub ukryj nieobecne urządzenia"),
        11 => t!("Копировать сведения", "Copy details", ar: "نسخ التفاصيل", ja: "詳細をコピー", pt: "Copiar detalhes", zh: "复制详细信息", es: "Copiar detalles", de: "Details kopieren", fr: "Copier les détails", tr: "Ayrıntıları kopyala", tw: "複製詳細資料", ko: "세부 정보 복사", uk: "Копіювати відомості", pl: "Kopiuj szczegóły"),
        _ => "",
    }
}

fn problem_text(code: u32) -> String {
    match code {
        0 => t!("Работает нормально", "Working properly", ar: "يعمل بشكل صحيح", zh: "运转正常", tw: "運作正常", uk: "Працює нормально", es: "Funciona correctamente", fr: "Fonctionne correctement", de: "Funktioniert einwandfrei", tr: "Düzgün çalışıyor", pl: "Działa poprawnie").into(),
        22 => t!("Отключено (код 22)", "Disabled (code 22)", ar: "معطّل (الرمز 22)", zh: "已禁用 (代码 22)", tw: "已停用 (代碼 22)", uk: "Вимкнено (код 22)", es: "Deshabilitado (código 22)", fr: "Désactivé (code 22)", de: "Deaktiviert (Code 22)", tr: "Devre dışı (kod 22)", pl: "Wyłączone (kod 22)").into(),
        28 => t!("Нет драйвера (код 28)", "No driver (code 28)", ar: "لا يوجد برنامج تشغيل (الرمز 28)", zh: "没有驱动程序 (代码 28)", tw: "沒有驅動程式 (代碼 28)", uk: "Немає драйвера (код 28)", es: "Sin controlador (código 28)", fr: "Aucun pilote (code 28)", de: "Kein Treiber (Code 28)", tr: "Sürücü yok (kod 28)", pl: "Brak sterownika (kod 28)").into(),
        c => tf!("Ошибка, код {c}", "Problem, code {c}", ar: "مشكلة، الرمز {c}", zh: "出现问题，代码 {c}", tw: "發生問題，代碼 {c}", uk: "Помилка, код {c}", es: "Problema, código {c}", fr: "Problème, code {c}", de: "Problem, Code {c}", tr: "Sorun, kod {c}", pl: "Problem, kod {c}"),
    }
}

/// One line on how the device is.
pub(super) fn state(d: &Dev) -> String {
    if d.absent { t!("Не подключено", "Not connected", ar: "غير متصل", zh: "未连接", tw: "未連線", uk: "Не підключено", es: "No conectado", fr: "Non connecté", de: "Nicht angeschlossen", tr: "Bağlı değil", pl: "Nie podłączono").into() } else { problem_text(d.problem) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Advice {
    Absent,
    Enable,
    Driver,
    Restart,
    Reconnect,
    Untrusted,
    Look,
}

/// The first thing to try, by Windows' problem code; none for a device that works.
pub(super) fn advice(absent: bool, problem: u32) -> Option<Advice> {
    Some(match (absent, problem) {
        (true, _) => Advice::Absent,
        (_, 0) => return None,
        (_, 22) => Advice::Enable,
        (_, 1 | 18 | 28 | 31 | 37 | 39 | 40) => Advice::Driver,
        (_, 14 | 21 | 38 | 54) => Advice::Restart,
        (_, 10 | 24 | 43 | 45 | 47) => Advice::Reconnect,
        (_, 48 | 52) => Advice::Untrusted,
        _ => Advice::Look,
    })
}

pub(super) fn advice_text(a: Advice) -> &'static str {
    match a {
        Advice::Absent => t!("Осталась запись от прошлого подключения. Подключите устройство снова или удалите его из списка.", "This is left from an earlier connection. Connect the device again or uninstall it.", ar: "هذا متبقٍّ من اتصال سابق. وصّل الجهاز مرة أخرى أو ألغِ تثبيته.", ja: "以前の接続の記録です。もう一度接続するか、アンインストールしてください。", pt: "Isto restou de uma conexão anterior. Conecte o dispositivo de novo ou desinstale-o.", zh: "这是以前连接留下的记录。请重新连接设备或将其卸载。", es: "Queda de una conexión anterior. Vuelva a conectar el dispositivo o desinstálelo.", de: "Das ist von einer früheren Verbindung übrig. Schließen Sie das Gerät wieder an oder deinstallieren Sie es.", fr: "Il reste d’une connexion précédente. Rebranchez le périphérique ou désinstallez-le.", tr: "Önceki bir bağlantıdan kaldı. Aygıtı yeniden bağlayın veya kaldırın.", tw: "這是先前連線留下的記錄。請重新連接裝置或將其解除安裝。", ko: "이전 연결의 기록입니다. 장치를 다시 연결하거나 제거하세요.", uk: "Залишився запис від минулого підключення. Підключіть пристрій знову або видаліть його.", pl: "To pozostałość po wcześniejszym podłączeniu. Podłącz urządzenie ponownie lub je odinstaluj."),
        Advice::Enable => t!("Нажмите «Включить», и устройство снова заработает.", "Press Enable to make the device work again.", ar: "اضغط على تمكين ليعمل الجهاز مرة أخرى.", ja: "「有効にする」を押すと、デバイスが再び動作します。", pt: "Pressione Habilitar para o dispositivo voltar a funcionar.", zh: "点击“启用”即可让设备重新工作。", es: "Pulse Habilitar para que el dispositivo vuelva a funcionar.", de: "Klicken Sie auf „Aktivieren“, damit das Gerät wieder funktioniert.", fr: "Cliquez sur Activer pour que le périphérique fonctionne à nouveau.", tr: "Aygıtın yeniden çalışması için Etkinleştir'e basın.", tw: "按一下「啟用」即可讓裝置重新運作。", ko: "사용을 누르면 장치가 다시 작동합니다.", uk: "Натисніть «Увімкнути», і пристрій знову запрацює.", pl: "Naciśnij Włącz, aby urządzenie znów działało."),
        Advice::Driver => t!("Обновите драйвер. Если Windows его не найдёт, возьмите драйвер на сайте изготовителя.", "Update the driver. If Windows finds none, get it from the manufacturer's site.", ar: "حدّث برنامج التشغيل. إن لم يجده Windows، فاحصل عليه من موقع الشركة المصنّعة.", ja: "ドライバーを更新してください。Windows で見つからない場合は、製造元のサイトから入手してください。", pt: "Atualize o driver. Se o Windows não encontrar, baixe-o do site do fabricante.", zh: "请更新驱动程序。如果 Windows 找不到，请从制造商网站获取。", es: "Actualice el controlador. Si Windows no lo encuentra, descárguelo del sitio del fabricante.", de: "Aktualisieren Sie den Treiber. Findet Windows keinen, holen Sie ihn von der Website des Herstellers.", fr: "Mettez à jour le pilote. Si Windows n’en trouve pas, prenez-le sur le site du fabricant.", tr: "Sürücüyü güncelleştirin. Windows bulamazsa üreticinin sitesinden alın.", tw: "請更新驅動程式。如果 Windows 找不到，請從製造商網站取得。", ko: "드라이버를 업데이트하세요. Windows가 찾지 못하면 제조업체 사이트에서 받으세요.", uk: "Оновіть драйвер. Якщо Windows його не знайде, візьміть драйвер на сайті виробника.", pl: "Zaktualizuj sterownik. Jeśli Windows go nie znajdzie, pobierz go ze strony producenta."),
        Advice::Restart => t!("Перезагрузите компьютер, чтобы закончить настройку устройства.", "Restart the computer to finish setting up the device.", ar: "أعد تشغيل الكمبيوتر لإكمال إعداد الجهاز.", ja: "デバイスの設定を完了するには、コンピューターを再起動してください。", pt: "Reinicie o computador para concluir a configuração do dispositivo.", zh: "请重新启动计算机以完成设备设置。", es: "Reinicie el equipo para terminar de configurar el dispositivo.", de: "Starten Sie den Computer neu, um die Einrichtung abzuschließen.", fr: "Redémarrez l’ordinateur pour terminer la configuration du périphérique.", tr: "Aygıtın kurulumunu tamamlamak için bilgisayarı yeniden başlatın.", tw: "請重新啟動電腦以完成裝置設定。", ko: "장치 설정을 마치려면 컴퓨터를 다시 시작하세요.", uk: "Перезавантажте комп’ютер, щоб завершити налаштування пристрою.", pl: "Uruchom ponownie komputer, aby dokończyć konfigurację urządzenia."),
        Advice::Reconnect => t!("Отключите и снова подключите устройство или перезагрузите компьютер. Не помогло: обновите или откатите драйвер.", "Unplug the device and plug it in again, or restart the computer. If that does not help, update or roll back the driver.", ar: "افصل الجهاز ثم أعد توصيله، أو أعد تشغيل الكمبيوتر. إن لم يفد ذلك، فحدّث برنامج التشغيل أو استرجعه.", ja: "デバイスを接続し直すか、コンピューターを再起動してください。直らない場合は、ドライバーを更新するか元に戻してください。", pt: "Desconecte e conecte o dispositivo de novo ou reinicie o computador. Se não resolver, atualize ou reverta o driver.", zh: "请重新插拔设备或重新启动计算机。如果无效，请更新或回退驱动程序。", es: "Desconecte y vuelva a conectar el dispositivo o reinicie el equipo. Si no ayuda, actualice el controlador o vuelva al anterior.", de: "Trennen Sie das Gerät und schließen Sie es wieder an, oder starten Sie den Computer neu. Hilft das nicht, aktualisieren Sie den Treiber oder stellen Sie den vorherigen wieder her.", fr: "Débranchez puis rebranchez le périphérique, ou redémarrez l’ordinateur. Sinon, mettez à jour ou restaurez le pilote.", tr: "Aygıtı çıkarıp yeniden takın veya bilgisayarı yeniden başlatın. İşe yaramazsa sürücüyü güncelleştirin veya geri alın.", tw: "請重新插拔裝置或重新啟動電腦。如果無效，請更新或回復驅動程式。", ko: "장치를 뽑았다가 다시 연결하거나 컴퓨터를 다시 시작하세요. 해결되지 않으면 드라이버를 업데이트하거나 롤백하세요.", uk: "Від’єднайте й знову під’єднайте пристрій або перезавантажте комп’ютер. Не допомогло: оновіть або відкотіть драйвер.", pl: "Odłącz i ponownie podłącz urządzenie albo uruchom ponownie komputer. Jeśli to nie pomoże, zaktualizuj lub przywróć sterownik."),
        Advice::Untrusted => t!("Windows не пропускает этот драйвер. Установите свежую версию с сайта изготовителя.", "Windows does not let this driver in. Install a newer one from the manufacturer's site.", ar: "لا يسمح Windows ببرنامج التشغيل هذا. ثبّت إصدارًا أحدث من موقع الشركة المصنّعة.", ja: "Windows がこのドライバーをブロックしています。製造元のサイトから新しい版をインストールしてください。", pt: "O Windows não aceita este driver. Instale uma versão mais nova do site do fabricante.", zh: "Windows 不允许使用此驱动程序。请从制造商网站安装较新版本。", es: "Windows no admite este controlador. Instale uno más reciente del sitio del fabricante.", de: "Windows lässt diesen Treiber nicht zu. Installieren Sie eine neuere Version von der Website des Herstellers.", fr: "Windows refuse ce pilote. Installez une version plus récente depuis le site du fabricant.", tr: "Windows bu sürücüye izin vermiyor. Üreticinin sitesinden daha yeni bir sürüm yükleyin.", tw: "Windows 不允許使用此驅動程式。請從製造商網站安裝較新版本。", ko: "Windows가 이 드라이버를 차단합니다. 제조업체 사이트에서 최신 버전을 설치하세요.", uk: "Windows не пропускає цей драйвер. Установіть свіжу версію із сайту виробника.", pl: "Windows nie dopuszcza tego sterownika. Zainstaluj nowszą wersję ze strony producenta."),
        Advice::Look => t!("Откройте «Свойства»: там Windows подробно описывает причину.", "Open Properties: Windows explains the cause there.", ar: "افتح الخصائص: يشرح Windows السبب هناك.", ja: "「プロパティ」を開くと、Windows による原因の説明を確認できます。", pt: "Abra Propriedades: o Windows explica a causa lá.", zh: "请打开“属性”：Windows 会在其中说明原因。", es: "Abra Propiedades: allí Windows explica la causa.", de: "Öffnen Sie „Eigenschaften“: Dort erklärt Windows die Ursache.", fr: "Ouvrez Propriétés : Windows y explique la cause.", tr: "Özellikler'i açın: Windows nedeni orada açıklar.", tw: "請開啟「內容」：Windows 會在其中說明原因。", ko: "속성을 여세요. Windows가 원인을 설명합니다.", uk: "Відкрийте «Властивості»: там Windows докладно описує причину.", pl: "Otwórz Właściwości: Windows wyjaśnia tam przyczynę."),
    }
}

pub(super) fn search() -> &'static str {
    t!("Поиск: название, изготовитель, ID", "Search: name, manufacturer, ID", ar: "البحث: الاسم والشركة المصنّعة والمعرّف", ja: "検索: 名前、製造元、ID", pt: "Pesquisar: nome, fabricante, ID", zh: "搜索：名称、制造商、ID", es: "Buscar: nombre, fabricante, ID", de: "Suche: Name, Hersteller, ID", fr: "Rechercher : nom, fabricant, ID", tr: "Ara: ad, üretici, kimlik", tw: "搜尋：名稱、製造商、識別碼", ko: "검색: 이름, 제조업체, ID", uk: "Пошук: назва, виробник, ID", pl: "Szukaj: nazwa, producent, ID")
}

pub(super) fn problems() -> &'static str {
    t!("С проблемами", "With problems", ar: "بها مشكلات", ja: "問題あり", pt: "Com problemas", zh: "有问题", es: "Con problemas", de: "Mit Problemen", fr: "Avec problème", tr: "Sorunlu", tw: "有問題", ko: "문제 있음", uk: "З проблемами", pl: "Z problemami")
}

pub(super) fn absent() -> &'static str {
    t!("Не подключены", "Not connected", ar: "غير متصلة", ja: "未接続", pt: "Não conectados", zh: "未连接", es: "No conectados", de: "Nicht angeschlossen", fr: "Non connectés", tr: "Bağlı değil", tw: "未連線", ko: "연결 안 됨", uk: "Не підключені", pl: "Niepodłączone")
}

pub(super) fn show_absent() -> &'static str {
    t!("Показать неподключённые", "Show disconnected", ar: "إظهار غير المتصلة", ja: "未接続も表示", pt: "Mostrar desconectados", zh: "显示未连接的", es: "Mostrar desconectados", de: "Nicht angeschlossene", fr: "Voir les non connectés", tr: "Bağlı olmayanları göster", tw: "顯示未連線的", ko: "연결 안 된 장치 표시", uk: "Показати непідключені", pl: "Pokaż niepodłączone")
}

pub(super) fn working() -> &'static str {
    t!("Работают", "Working", ar: "تعمل", ja: "動作中", pt: "Funcionando", zh: "正常运转", es: "Funcionan", de: "Funktionieren", fr: "Fonctionnent", tr: "Çalışıyor", tw: "運作中", ko: "작동 중", uk: "Працюють", pl: "Działają")
}

pub(super) fn disabled() -> &'static str {
    t!("Отключены", "Disabled", ar: "معطّلة", ja: "無効", pt: "Desabilitados", zh: "已禁用", es: "Deshabilitados", de: "Deaktiviert", fr: "Désactivés", tr: "Devre dışı", tw: "已停用", ko: "사용 안 함", uk: "Вимкнені", pl: "Wyłączone")
}

pub(super) fn all_well() -> &'static str {
    t!("Всё работает нормально", "Everything works properly", ar: "كل شيء يعمل بشكل صحيح", ja: "すべて正常に動作しています", pt: "Tudo funciona corretamente", zh: "一切运转正常", es: "Todo funciona correctamente", de: "Alles funktioniert einwandfrei", fr: "Tout fonctionne correctement", tr: "Her şey düzgün çalışıyor", tw: "一切運作正常", ko: "모두 정상적으로 작동합니다", uk: "Усе працює нормально", pl: "Wszystko działa poprawnie")
}

pub(super) fn some_bad() -> &'static str {
    t!("Есть устройства с проблемами", "Some devices have problems", ar: "بعض الأجهزة بها مشكلات", ja: "問題のあるデバイスがあります", pt: "Alguns dispositivos têm problemas", zh: "部分设备有问题", es: "Hay dispositivos con problemas", de: "Einige Geräte haben Probleme", fr: "Certains périphériques ont un problème", tr: "Bazı aygıtlarda sorun var", tw: "部分裝置有問題", ko: "일부 장치에 문제가 있습니다", uk: "Є пристрої з проблемами", pl: "Niektóre urządzenia mają problemy")
}

pub(super) fn pick() -> &'static str {
    t!("Выберите устройство слева: здесь появятся его состояние и действия.", "Pick a device on the left to see its status and what you can do with it.", ar: "اختر جهازًا من القائمة لعرض حالته وما يمكنك فعله به.", ja: "左側でデバイスを選ぶと、状態と実行できる操作がここに表示されます。", pt: "Escolha um dispositivo à esquerda para ver o estado e as ações dele.", zh: "在左侧选择设备，即可在此查看其状态和可用操作。", es: "Elija un dispositivo a la izquierda para ver su estado y sus acciones.", de: "Wählen Sie links ein Gerät, um Status und Aktionen zu sehen.", fr: "Choisissez un périphérique à gauche pour voir son état et ses actions.", tr: "Durumunu ve yapılabilecekleri görmek için soldan bir aygıt seçin.", tw: "在左側選擇裝置，即可在此查看其狀態和可用的動作。", ko: "왼쪽에서 장치를 선택하면 상태와 가능한 작업이 여기에 표시됩니다.", uk: "Виберіть пристрій ліворуч: тут з’являться його стан і дії.", pl: "Wybierz urządzenie po lewej, aby zobaczyć jego stan i dostępne działania.")
}

pub(super) fn nothing() -> &'static str {
    t!("Ничего не найдено", "Nothing found", ar: "لم يُعثر على شيء", ja: "見つかりません", pt: "Nada encontrado", zh: "未找到任何内容", es: "No se encontró nada", de: "Nichts gefunden", fr: "Aucun résultat", tr: "Hiçbir şey bulunamadı", tw: "找不到任何項目", ko: "찾은 항목이 없습니다", uk: "Нічого не знайдено", pl: "Nic nie znaleziono")
}

pub(super) fn need_admin() -> &'static str {
    t!("Чтобы изменять устройства, нужны права администратора.", "Changing devices needs administrator rights.", ar: "يتطلب تغيير الأجهزة حقوق المسؤول.", ja: "デバイスを変更するには管理者権限が必要です。", pt: "Alterar dispositivos exige direitos de administrador.", zh: "更改设备需要管理员权限。", es: "Para cambiar dispositivos se necesitan derechos de administrador.", de: "Zum Ändern von Geräten sind Administratorrechte nötig.", fr: "Il faut les droits d’administrateur pour modifier les périphériques.", tr: "Aygıtları değiştirmek için yönetici hakları gerekir.", tw: "變更裝置需要系統管理員權限。", ko: "장치를 변경하려면 관리자 권한이 필요합니다.", uk: "Щоб змінювати пристрої, потрібні права адміністратора.", pl: "Zmienianie urządzeń wymaga uprawnień administratora.")
}

pub(super) fn needed() -> &'static str {
    t!("Это устройство нужно самой системе, поэтому отключить его здесь нельзя.", "Windows needs this device, so it cannot be disabled here.", ar: "يحتاج Windows إلى هذا الجهاز، لذا لا يمكن تعطيله هنا.", ja: "Windows に必要なデバイスのため、ここでは無効にできません。", pt: "O Windows precisa deste dispositivo, por isso ele não pode ser desabilitado aqui.", zh: "Windows 需要此设备，因此无法在此处禁用。", es: "Windows necesita este dispositivo, así que no se puede deshabilitar aquí.", de: "Windows braucht dieses Gerät, daher kann es hier nicht deaktiviert werden.", fr: "Windows a besoin de ce périphérique, il ne peut donc pas être désactivé ici.", tr: "Windows'un bu aygıta ihtiyacı var, bu yüzden burada devre dışı bırakılamaz.", tw: "Windows 需要此裝置，因此無法在此停用。", ko: "Windows에 필요한 장치이므로 여기에서 사용 안 함으로 설정할 수 없습니다.", uk: "Цей пристрій потрібен самій системі, тому вимкнути його тут не можна.", pl: "Windows potrzebuje tego urządzenia, więc nie można go tu wyłączyć.")
}

pub(super) fn maker() -> &'static str {
    t!("Изготовитель", "Manufacturer", ar: "الشركة المصنّعة", zh: "制造商", tw: "製造商", uk: "Виробник", es: "Fabricante", fr: "Fabricant", de: "Hersteller", tr: "Üretici", pl: "Producent")
}

pub(super) fn driver() -> &'static str {
    t!("Драйвер", "Driver", ar: "برنامج التشغيل", ja: "ドライバー", pt: "Driver", zh: "驱动程序", es: "Controlador", de: "Treiber", fr: "Pilote", tr: "Sürücü", tw: "驅動程式", uk: "Драйвер", pl: "Sterownik")
}

pub(super) fn class() -> &'static str {
    t!("Класс", "Class", ar: "الفئة", zh: "类别", tw: "類別", uk: "Клас", es: "Clase", fr: "Classe", de: "Klasse", tr: "Sınıf", pl: "Klasa")
}

pub(super) fn status() -> &'static str {
    t!("Состояние", "Status", ar: "الحالة", zh: "状态", tw: "狀態", uk: "Стан", es: "Estado", fr: "État", de: "Status", tr: "Durum", pl: "Stan")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_comes_with_the_first_thing_to_try() {
        assert_eq!(advice(false, 0), None);
        assert_eq!(advice(true, 0), Some(Advice::Absent));
        assert_eq!(advice(false, 22), Some(Advice::Enable));
        assert_eq!(advice(false, 28), Some(Advice::Driver));
        assert_eq!(advice(false, 43), Some(Advice::Reconnect));
        assert_eq!(advice(false, 9999), Some(Advice::Look));
    }

    #[test]
    fn every_command_of_the_menus_has_a_label() {
        for cmd in 1..=11 {
            assert!(!label(cmd).is_empty(), "{cmd}");
        }
    }
}
