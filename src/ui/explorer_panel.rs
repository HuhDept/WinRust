//! Settings panel for `rust-explorer`: opt-in `HKCU\...\Winlogon\Shell` toggle with mandatory trade-off warning.
use super::*;

pub(crate) fn rx_panel_boxes(w: f32) -> (Box4, Box4, Box4) {
    panel_boxes(w, 356.0)
}

pub(crate) fn rx_switch_box(w: f32) -> Box4 {
    let (d, _, _) = rx_panel_boxes(w);
    let mid = d[1] + 72.0 + 34.0;
    [d[2] - 24.0 - 16.0 - 40.0, mid - 12.0, d[2] - 24.0 - 16.0, mid + 12.0]
}

pub(crate) fn hit_rx_panel(w: f32, inside: impl Fn(Box4) -> bool) -> Option<usize> {
    let (_, _, closeb) = rx_panel_boxes(w);
    if inside(rx_switch_box(w)) {
        Some(ID_SWITCH)
    } else if inside(closeb) {
        Some(ID_CANCEL)
    } else {
        None
    }
}

/// Toggles the opt-in "Skip Windows Explorer on logon" switch off the UI thread.
pub(crate) fn switch_skip_explorer(hwnd: HWND) {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    let h = hwnd as isize;
    thread::spawn(move || {
        *MSG.lock().unwrap() = match set_skip_explorer_shell(!skip_explorer_shell()) {
            Ok(()) => (String::new(), true),
            Err(e) => (tf!("Ошибка: {e}", "Error: {e}", ar: "خطأ: {e}", ja: "エラー: {e}", pt: "Erro: {e}", zh: "错误：{e}", cs: "Chyba: {e}", es: "Error: {e}", de: "Fehler: {e}", fr: "Erreur\u{00a0}: {e}", tr: "Hata: {e}", tw: "錯誤：{e}", ko: "오류: {e}", uk: "Помилка: {e}", pl: "Błąd: {e}"), false),
        };
        BUSY.store(false, Relaxed);
        unsafe { InvalidateRect(h as HWND, null(), 0) };
    });
}

pub(crate) fn rx_skip_explorer_warning() -> &'static str {
    t!(
        "Внимание (расширенный режим): нативные виртуальные рабочие столы (Win+Ctrl+D) не работают; настройка применяется только к текущему пользователю (другие учётные записи не затрагиваются); в Windows 10 LTSC без ShellAppRuntime.exe приложения UWP и Параметры временно запускают Explorer; система автоматически вернёт Explorer в безопасном режиме или после 3 сбоев панели.",
        "Warning (advanced): native virtual desktops (Win+Ctrl+D) do not work; this applies only to the current user (other accounts are unaffected); on Windows 10 LTSC without ShellAppRuntime.exe, UWP apps and Settings temporarily borrow Explorer; Windows automatically falls back to Explorer in Safe Mode or after 3 bar crashes.",
        ja: "警告 (詳細設定): 標準の仮想デスクトップ (Win+Ctrl+D) は動作しません。現在のユーザーにのみ適用されます (他のアカウントには影響しません)。ShellAppRuntime.exe がない Windows 10 LTSC では、UWP アプリと設定が一時的に Explorer を起動します。セーフ モードまたはバーの 3 回連続クラッシュ時には自動的に Explorer に戻ります。",
        pt: "Aviso (avançado): áreas de trabalho virtuais nativas (Win+Ctrl+D) não funcionam; aplica-se apenas ao usuário atual (outras contas não são afetadas); no Windows 10 LTSC sem ShellAppRuntime.exe, apps UWP e Configurações emprestam temporariamente o Explorer; o sistema volta ao Explorer automaticamente no Modo de Segurança ou após 3 falhas da barra.",
        zh: "警告（高级）：原生虚拟桌面（Win+Ctrl+D）将不可用；仅对当前用户生效（不影响其他账户）；在缺少 ShellAppRuntime.exe 的 Windows 10 LTSC 上，UWP 应用与设置会临时借用 Explorer；进入安全模式或任务栏连续崩溃 3 次后会自动回退到 Explorer。",
        cs: "Upozornění (pokročilé): nativní virtuální plochy (Win+Ctrl+D) nefungují; platí jen pro aktuálního uživatele (ostatní účty nejsou dotčeny); ve Windows 10 LTSC bez ShellAppRuntime.exe si aplikace UWP a Nastavení dočasně vypůjčí Explorer; v nouzovém režimu nebo po 3 pádech lišty se systém automaticky vrátí k Exploreru.",
        es: "Advertencia (avanzado): los escritorios virtuales nativos (Win+Ctrl+D) no funcionan; aplica solo al usuario actual (no afecta a otras cuentas); en Windows 10 LTSC sin ShellAppRuntime.exe, las apps UWP y Configuración piden un préstamo temporal de Explorer; el sistema vuelve automáticamente a Explorer en Modo Seguro o tras 3 fallos de la barra.",
        de: "Warnung (erweitert): Native virtuelle Desktops (Win+Ctrl+D) funktionieren nicht; gilt nur für den aktuellen Benutzer (andere Konten bleiben unberührt); unter Windows 10 LTSC ohne ShellAppRuntime.exe leihen sich UWP-Apps und Einstellungen vorübergehend den Explorer aus; im abgesicherten Modus oder nach 3 Leisten-Abstürzen fällt das System automatisch auf den Explorer zurück.",
        fr: "Avertissement (avancé)\u{00a0}: les bureaux virtuels natifs (Win+Ctrl+D) ne fonctionnent pas\u{00a0}; ce réglage s’applique uniquement à l’utilisateur actuel (les autres comptes ne sont pas touchés)\u{00a0}; sous Windows 10 LTSC sans ShellAppRuntime.exe, les apps UWP et Paramètres empruntent temporairement l’Explorateur\u{00a0}; le système revient automatiquement à l’Explorateur en mode sans échec ou après 3 plantages de la barre.",
        tr: "Uyarı (gelişmiş): yerleşik sanal masaüstleri (Win+Ctrl+D) çalışmaz; yalnızca geçerli kullanıcı için geçerlidir (diğer hesaplar etkilenmez); ShellAppRuntime.exe bulunmayan Windows 10 LTSC'de UWP uygulamaları ve Ayarlar geçici olarak Explorer'ı ödünç alır; Güvenli Modda veya 3 çubuk çökmesinden sonra sistem otomatik olarak Explorer'a döner.",
        tw: "警告（進階）：原生虛擬桌面（Win+Ctrl+D）將無法使用；僅套用於目前使用者（不影響其他帳戶）；在沒有 ShellAppRuntime.exe 的 Windows 10 LTSC 上，UWP 應用程式與設定會暫時借用 Explorer；進入安全模式或工作列連續當機 3 次後會自動回復為 Explorer。",
        ko: "경고(고급): 기본 가상 데스크톱(Win+Ctrl+D)이 작동하지 않습니다. 현재 사용자에게만 적용됩니다(다른 계정에는 영향 없음). ShellAppRuntime.exe가 없는 Windows 10 LTSC에서는 UWP 앱과 설정이 일시적으로 Explorer를 빌려 씁니다. 안전 모드이거나 표시줄이 3회 충돌하면 자동으로 Explorer로 복구됩니다.",
        uk: "Попередження (розширений режим): нативні віртуальні робочі столи (Win+Ctrl+D) не працюють; діє лише для поточного користувача (інші облікові записи не зачіпаються); у Windows 10 LTSC без ShellAppRuntime.exe програми UWP і Параметри тимчасово запускають Explorer; у безпечному режимі або після 3 збоїв панелі система автоматично повертає Explorer.",
        ar: "تحذير (متقدم): لا تعمل أسطح المكتب الافتراضية الأصلية (Win+Ctrl+D)؛ ينطبق ذلك على المستخدم الحالي فقط (لا تتأثر الحسابات الأخرى)؛ في Windows 10 LTSC بدون ShellAppRuntime.exe تستعير تطبيقات UWP والإعدادات مستكشف الملفات مؤقتًا؛ ويعود النظام تلقائيًا إلى Explorer في الوضع الآمن أو بعد 3 أعطال للشريط.",
        pl: "Ostrzeżenie (zaawansowane): natywne pulpity wirtualne (Win+Ctrl+D) nie działają; dotyczy tylko bieżącego użytkownika (inne konta pozostają bez zmian); w Windows 10 LTSC bez ShellAppRuntime.exe aplikacje UWP i Ustawienia tymczasowo pożyczają Eksploratora; w trybie awaryjnym lub po 3 awariach paska system automatycznie wraca do Eksploratora."
    )
}

pub(crate) unsafe fn paint_rx_panel(ui: &Ui, w: f32, i: usize, hover: Option<usize>) {
    let hot = |id: usize| hover == Some(id);
    let (d, _, closeb) = rx_panel_boxes(w);
    ui.round(d, 4.0, PANEL, BORDER);
    ui.shape([d[0], d[1], d[2], d[1] + 3.0], 0.0, argb(ACCENT, 255));
    ui.text(
        &tf!("Настройки: {}", "{} settings", ar: "إعدادات {}", ja: "{} の設定", pt: "Configurações de {}", zh: "{} 设置", cs: "Nastavení: {}", es: "Configuración de {}", de: "{}-Einstellungen", fr: "Paramètres de {}", tr: "{} ayarları", tw: "{} 設定", ko: "{} 설정", uk: "Налаштування: {}", pl: "{} – ustawienia", PLUGINS[i].title.get()),
        [d[0] + 24.0, d[1] + 22.0, d[2] - 24.0, d[1] + 50.0],
        16.0, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let group = [d[0] + 24.0, d[1] + 72.0, d[2] - 24.0, d[1] + 72.0 + 68.0];
    let inner = rgb(56, 56, 56);
    ui.round(group, 3.0, inner, inner);
    let (sw, t) = (rx_switch_box(w), group[1]);
    let label = t!(
        "Не запускать Windows Explorer при входе (расширенно)",
        "Skip Windows Explorer on logon (advanced)",
        ja: "ログオン時に Windows Explorer を起動しない (詳細)",
        pt: "Pular o Windows Explorer no logon (avançado)",
        zh: "登录时跳过启动 Windows Explorer（高级）",
        cs: "Přeskočit Windows Explorer při přihlášení (pokročilé)",
        es: "Omitir Windows Explorer al iniciar sesión (avanzado)",
        de: "Windows Explorer bei der Anmeldung überspringen (erweitert)",
        fr: "Ignorer l’Explorateur Windows à l’ouverture de session (avancé)",
        tr: "Oturum açılışında Windows Explorer'ı atla (gelişmiş)",
        tw: "登入時略過啟動 Windows Explorer（進階）",
        ko: "로그온 시 Windows Explorer 실행 건너뛰기(고급)",
        uk: "Не запускати Windows Explorer під час входу (розширено)",
        ar: "تخطي تشغيل Windows Explorer عند تسجيل الدخول (متقدم)",
        pl: "Pomiń Windows Explorer przy logowaniu (zaawansowane)"
    );
    let sub = t!(
        "Запускает rs-shell напрямую через HKCU\\...\\Winlogon\\Shell вместо режима overlay",
        "Starts rs-shell directly via HKCU\\...\\Winlogon\\Shell instead of overlay mode",
        ja: "オーバーレイではなく HKCU\\...\\Winlogon\\Shell から rs-shell を直接起動します",
        pt: "Inicia o rs-shell diretamente por HKCU\\...\\Winlogon\\Shell em vez do modo overlay",
        zh: "通过 HKCU\\...\\Winlogon\\Shell 直接启动 rs-shell，而不使用叠加模式",
        cs: "Spustí rs-shell přímo přes HKCU\\...\\Winlogon\\Shell místo režimu overlay",
        es: "Inicia rs-shell directamente mediante HKCU\\...\\Winlogon\\Shell en lugar del modo overlay",
        de: "Startet rs-shell direkt über HKCU\\...\\Winlogon\\Shell statt im Overlay-Modus",
        fr: "Démarre rs-shell directement via HKCU\\...\\Winlogon\\Shell au lieu du mode overlay",
        tr: "Overlay modu yerine HKCU\\...\\Winlogon\\Shell üzerinden doğrudan rs-shell başlatır",
        tw: "透過 HKCU\\...\\Winlogon\\Shell 直接啟動 rs-shell，而非覆蓋模式",
        ko: "오버레이 모드 대신 HKCU\\...\\Winlogon\\Shell을 통해 rs-shell을 직접 실행합니다",
        uk: "Запускає rs-shell напряму через HKCU\\...\\Winlogon\\Shell замість режиму overlay",
        ar: "يشغّل rs-shell مباشرة عبر HKCU\\...\\Winlogon\\Shell بدلًا من وضع التراكب",
        pl: "Uruchamia rs-shell bezpośrednio przez HKCU\\...\\Winlogon\\Shell zamiast trybu nakładki"
    );
    ui.text(label, [group[0] + 16.0, t + 12.0, sw[0] - 12.0, t + 34.0], 13.5, 500, TEXT, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    ui.text(sub, [group[0] + 16.0, t + 36.0, sw[0] - 12.0, t + 56.0], 11.5, 400, DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    switch(ui, sw, skip_explorer_shell(), BUSY.load(Relaxed));

    // Mandatory trade-off warning box right below the toggle.
    let (msg, ok) = MSG.lock().unwrap().clone();
    let show_err = !ok && !msg.is_empty();
    let warn_bottom = if show_err { closeb[1] - 34.0 } else { closeb[1] - 14.0 };
    let warn_box = [d[0] + 24.0, group[3] + 12.0, d[2] - 24.0, warn_bottom];
    let warn_bg = rgb(54, 46, 30);
    let warn_border = rgb(196, 152, 42);
    ui.round(warn_box, 3.0, warn_bg, warn_border);
    ui.text_in("\u{E7BA}", [warn_box[0] + 12.0, warn_box[1] + 10.0, warn_box[0] + 34.0, warn_box[1] + 34.0], 16.0, 400, rgb(255, 204, 0), DT_CENTER | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face());
    ui.text(
        rx_skip_explorer_warning(),
        [warn_box[0] + 40.0, warn_box[1] + 10.0, warn_box[2] - 14.0, warn_box[3] - 10.0],
        11.5, 400, SOFT, DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
    );
    if show_err {
        ui.text(&msg, [d[0] + 24.0, warn_bottom + 4.0, d[2] - 24.0, closeb[1] - 4.0], 11.5, 500, rgb(255, 176, 168), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }

    button(ui, closeb, t!("Готово", "Done", ar: "تم", ja: "完了", pt: "Concluído", zh: "完成", cs: "Hotovo", es: "Listo", de: "Fertig", fr: "Terminé", tr: "Tamamlandı", tw: "完成", ko: "완료", uk: "Готово", pl: "Gotowe"), 0, hot(ID_CANCEL));
}
