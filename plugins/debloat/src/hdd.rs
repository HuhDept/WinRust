use crate::apply::{Log, done};
use crate::probe::{Val, reg_set, reg_val};
use std::process::Command;
use winrust_common::{reg, t, tf};

pub(crate) const DO_POLICY_KEY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization";
pub(crate) const NTFS_FS_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem";

/// Services explicitly forbidden from modification by the safe HDD profile.
pub(crate) const VETOED_SERVICES: &[&str] = &["DoSvc", "DefragSvc", "SysMain"];

/// Registry values explicitly forbidden from modification by the safe HDD profile (pagefile.sys, write-cache flush).
pub(crate) const VETOED_REG_VALUES: &[&str] = &[
    "PagingFiles",
    "ExistingPageFiles",
    "CacheIsPowerProtected",
    "WriteCacheEnableOverride",
    "DiskWriteCache",
    "EnableWriteCache",
];

/// MMAgent features explicitly forbidden from modification by the safe HDD profile.
pub(crate) const VETOED_MMAGENT_FEATURES: &[&str] = &["MemoryCompression"];

/// Registry tweaks of the safe HDD optimization profile.
/// Trade-offs: `DODownloadMode=0` keeps Windows Update/Store over HTTP without P2P; `DOAbsoluteMaxCacheSize=2`
/// caps the cache at 2 GB; NTFS tweaks take effect after a reboot and 8.3 only affects newly created files.
pub(crate) fn hdd_regs(include_8dot3: bool) -> Vec<(&'static str, &'static str, u32, &'static str)> {
    let mut v = vec![
        (DO_POLICY_KEY, "DODownloadMode", 0, t!("обновления только по HTTP без P2P (Windows Update и Store работают)", "HTTP-only updates without P2P (Windows Update and Store keep working)", ar: "تحديثات عبر HTTP فقط دون P2P (يستمر Windows Update وStore بالعمل)", ja: "P2P なしの HTTP のみで更新 (Windows Update と Store は継続動作)", pt: "atualizações somente via HTTP sem P2P (Windows Update e Store continuam funcionando)", zh: "仅通过 HTTP 更新且禁用 P2P（Windows Update 和 Store 正常工作）", es: "actualizaciones solo por HTTP sin P2P (Windows Update y Store siguen funcionando)", de: "Updates nur per HTTP ohne P2P (Windows Update und Store funktionieren weiter)", fr: "Mises à jour HTTP uniquement sans P2P (Windows Update et le Store continuent de fonctionner)", tr: "P2P olmadan yalnızca HTTP güncellemeleri (Windows Update ve Store çalışır)", tw: "僅透過 HTTP 更新且停用 P2P（Windows Update 與 Store 正常運作）", uk: "оновлення лише через HTTP без P2P (Windows Update і Store працюють)", pl: "aktualizacje tylko przez HTTP bez P2P (Windows Update i Store działają)")),
        (DO_POLICY_KEY, "DOAbsoluteMaxCacheSize", 2, t!("ограничение кэша Delivery Optimization до 2 ГБ", "caps Delivery Optimization cache at 2 GB", ar: "تحديد ذاكرة التخزين المؤقت لـ Delivery Optimization بـ 2 غيغابايت", ja: "配信の最適化キャッシュを 2 GB に制限", pt: "limita o cache da Otimização de Entrega a 2 GB", zh: "将传递优化缓存限制为 2 GB", es: "limita la caché de Optimización de distribución a 2 GB", de: "begrenzt den Übermittlungsoptimierungs-Cache auf 2 GB", fr: "Limite le cache d’Optimisation de la distribution à 2 Go", tr: "Teslim İyileştirme önbelleğini 2 GB ile sınırlar", tw: "將傳遞最佳化快取上限設為 2 GB", uk: "обмеження кешу Delivery Optimization до 2 ГБ", pl: "ogranicza pamięć podręczną Optymalizacji dostarczania do 2 GB")),
        (NTFS_FS_KEY, "NtfsDisableLastAccessUpdate", 1, t!("время последнего доступа NTFS не пишется при чтении (после перезагрузки)", "no NTFS last-access time written on reads (after reboot)", ar: "لا يُكتب وقت آخر وصول NTFS عند القراءة (بعد إعادة التشغيل)", ja: "読み取り時の NTFS 最終アクセス日時更新を停止 (再起動後)", pt: "não grava hora do último acesso NTFS ao ler (após reiniciar)", zh: "读取时不写入 NTFS 最后访问时间（重启后生效）", es: "no escribe hora de último acceso NTFS al leer (tras reiniciar)", de: "schreibt bei Lesevorgängen keine NTFS-Zugriffszeitstempel (nach Neustart)", fr: "N’écrit plus la date de dernier accès NTFS en lecture (après redémarrage)", tr: "okumalarda NTFS son erişim zamanı yazılmaz (yeniden başlatma sonrası)", tw: "讀取時不寫入 NTFS 最後存取時間（重開機後生效）", uk: "час останнього доступу NTFS не записується під час читання (після перезавантаження)", pl: "brak zapisu czasu ostatniego dostępu NTFS przy odczycie (po restarcie)")),
    ];
    if include_8dot3 {
        v.push((NTFS_FS_KEY, "NtfsDisable8dot3NameCreation", 1, t!("короткие имена 8.3 не создаются для новых файлов (после перезагрузки)", "no 8.3 short names for newly created files (after reboot)", ar: "لا تُنشأ أسماء 8.3 القصيرة للملفات الجديدة فقط (بعد إعادة التشغيل)", ja: "新規ファイルのみ 8.3 短縮名を作成しない (再起動後)", pt: "sem nomes curtos 8.3 apenas para novos arquivos (após reiniciar)", zh: "仅为新创建的文件禁用 8.3 短名称（重启后生效）", es: "sin nombres cortos 8.3 solo para archivos nuevos (tras reiniciar)", de: "keine 8.3-Kurznamen nur für neue Dateien (nach Neustart)", fr: "Aucun nom court 8.3 pour les nouveaux fichiers uniquement (après redémarrage)", tr: "yalnızca yeni dosyalar için 8.3 kısa ad oluşturulmaz (yeniden başlatma sonrası)", tw: "僅對新建立的檔案停用 8.3 短檔名（重開機後生效）", uk: "короткі імена 8.3 не створюються лише для нових файлів (після перезавантаження)", pl: "brak krótkich nazw 8.3 tylko dla nowych plików (po restarcie)")));
    }
    v
}

pub(crate) fn all_hdd_regs() -> Vec<(&'static str, &'static str, u32, &'static str)> {
    hdd_regs(true)
}

/// `NtfsDisableLastAccessUpdate` is a u32 bitmask since Win10 1803: legacy `1`, `0x80000000` (System Managed Disabled)
/// and `0x80000002` (User Managed Disabled) all mean last-access updates are already disabled.
pub(crate) fn is_last_access_disabled(val: u32) -> bool {
    matches!(val, 1 | 0x8000_0000 | 0x8000_0002)
}

pub(crate) fn reg_already_satisfied(key: &str, value: &str, target: u32, current: u32) -> bool {
    if key.eq_ignore_ascii_case(NTFS_FS_KEY) && value.eq_ignore_ascii_case("NtfsDisableLastAccessUpdate") {
        is_last_access_disabled(current)
    } else {
        current == target
    }
}

pub(crate) fn created_key_allowed(key: &str) -> bool {
    key.eq_ignore_ascii_case(DO_POLICY_KEY)
}

pub(crate) fn is_vetoed_service(name: &str) -> bool {
    VETOED_SERVICES.iter().any(|s| s.eq_ignore_ascii_case(name))
}

pub(crate) fn is_vetoed_reg(key: &str, value: &str) -> bool {
    let k = key.to_ascii_lowercase();
    let v = value.to_ascii_lowercase();
    VETOED_REG_VALUES.iter().any(|bad| bad.eq_ignore_ascii_case(value))
        || v.contains("pagefile")
        || v.contains("writecache")
        || k.contains("pagefile")
        || (k.contains(r"\memory management") && v.contains("paging"))
}

pub(crate) fn is_vetoed_mmagent(feature: &str) -> bool {
    VETOED_MMAGENT_FEATURES.iter().any(|f| f.eq_ignore_ascii_case(feature))
        || MmAgentFeature::parse(feature).is_none()
}

/// Whitelisted MMAgent features. Only `ApplicationPreLaunch` may ever be toggled; `SysMain` and `MemoryCompression`
/// are strictly preserved. Commands are compile-time string literals: no undo text is ever interpolated into PowerShell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MmAgentFeature {
    ApplicationPreLaunch,
}

impl MmAgentFeature {
    pub(crate) fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("ApplicationPreLaunch") {
            Some(Self::ApplicationPreLaunch)
        } else {
            None
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ApplicationPreLaunch => "ApplicationPreLaunch",
        }
    }

    pub(crate) fn query_cmd(self) -> &'static str {
        match self {
            Self::ApplicationPreLaunch => "$ErrorActionPreference='Stop'; (Get-MMAgent).ApplicationPreLaunch",
        }
    }

    pub(crate) fn disable_cmd(self) -> &'static str {
        match self {
            Self::ApplicationPreLaunch => "$ErrorActionPreference='Stop'; Disable-MMAgent -ApplicationPreLaunch",
        }
    }

    pub(crate) fn enable_cmd(self) -> &'static str {
        match self {
            Self::ApplicationPreLaunch => "$ErrorActionPreference='Stop'; Enable-MMAgent -ApplicationPreLaunch",
        }
    }
}

/// Runs a constant PowerShell command using the absolute System32 WindowsPowerShell path and system PSModulePath.
fn run_ps_const(script: &'static str) -> (bool, String) {
    let ps_exe = winrust_common::launch::system_program("powershell.exe");
    match Command::new(ps_exe)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("PSModulePath", winrust_common::launch::system_modules())
        .output()
    {
        Ok(o) => (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()),
        Err(e) => (false, e.to_string()),
    }
}

pub(crate) fn parse_mmagent_bool((ok, out): (bool, String)) -> Result<bool, String> {
    if !ok {
        return Err(out.trim().to_string());
    }
    match out.trim().to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("unexpected Get-MMAgent output: {other}")),
    }
}

pub(crate) fn can_apply_hdd(undo_exists: bool) -> bool {
    !undo_exists
}

pub(crate) fn guard_hdd_reapply(path: &std::path::Path) -> bool {
    if !can_apply_hdd(path.is_file()) {
        println!("{}", t!("пропуск hdd: уже применено (сначала выполните --undo hdd, чтобы не перезаписать резервную копию)", "skip   hdd: already applied (run --undo hdd first so the original backup is not overwritten)", ar: "تخطي   hdd: مطبّق بالفعل (شغّل --undo hdd أولًا حتى لا تُستبدل النسخة الاحتياطية الأصلية)", ja: "スキップ hdd: 適用済みです (元のバックアップを上書きしないよう先に --undo hdd を実行してください)", pt: "ignorar hdd: já aplicado (execute --undo hdd primeiro para não sobrescrever o backup original)", zh: "跳过   hdd：已应用（请先运行 --undo hdd，以免覆盖原始备份）", es: "omite  hdd: ya aplicado (ejecuta --undo hdd primero para no sobrescribir el respaldo original)", de: "überspr. hdd: bereits angewendet (zuerst --undo hdd ausführen, um das Original-Backup nicht zu überschreiben)", fr: "ignoré   hdd : déjà appliqué (exécutez d’abord --undo hdd pour ne pas écraser la sauvegarde d’origine)", tr: "atla   hdd: zaten uygulandı (özgün yedeğin üzerine yazmamak için önce --undo hdd çalıştırın)", tw: "略過   hdd：已套用（請先執行 --undo hdd，以免覆寫原始備份）", uk: "пропуск hdd: уже застосовано (спочатку виконайте --undo hdd, щоб не перезаписати резервну копію)", pl: "pominięto hdd: już zastosowano (najpierw uruchom --undo hdd, aby nie nadpisać oryginalnej kopii zapasowej)"));
        return false;
    }
    true
}

pub(crate) fn plan_hdd(include_8dot3: bool) {
    println!("{}", t!("Профиль: Оптимизация для HDD (SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys и кэш записи не затрагиваются).", "Profile: Safe HDD optimization (SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys and write-cache are preserved).", ar: "ملف التعريف: تحسين آمن لـ HDD (يُحافظ على SysMain وMemoryCompression وDoSvc وDefragSvc وpagefile.sys وذاكرة التخزين المؤقت للكتابة).", ja: "プロファイル: 安全な HDD 最適化 (SysMain、MemoryCompression、DoSvc、DefragSvc、pagefile.sys、ライト キャッシュは維持されます)。", pt: "Perfil: Otimização segura para HDD (SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys e cache de gravação são preservados).", zh: "配置文件：HDD 安全优化（保留 SysMain、MemoryCompression、DoSvc、DefragSvc、pagefile.sys 和写入缓存）。", es: "Perfil: Optimización segura para HDD (se preservan SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys y caché de escritura).", de: "Profil: Sichere HDD-Optimierung (SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys und Schreibcache bleiben unverändert).", fr: "Profil : Optimisation sûre pour HDD (SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys et le cache d’écriture sont préservés).", tr: "Profil: Güvenli HDD optimizasyonu (SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys ve yazma önbelleği korunur).", tw: "設定檔：HDD 安全最佳化（保留 SysMain、MemoryCompression、DoSvc、DefragSvc、pagefile.sys 與寫入快取）。", uk: "Профіль: Безпечна оптимізація для HDD (SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys і кеш запису не змінюються).", pl: "Profil: Bezpieczna optymalizacja HDD (SysMain, MemoryCompression, DoSvc, DefragSvc, pagefile.sys i bufor zapisu pozostają nienaruszone)."));
    for (key, value, data, why) in hdd_regs(include_8dot3) {
        let state = match reg_val(key, value) {
            Val::Dword(d) if reg_already_satisfied(key, value, data, d) => t!("уже установлено", "already set", ar: "مضبوطة بالفعل", ja: "設定済み", pt: "já definido", zh: "已设置", es: "ya establecido", de: "bereits gesetzt", fr: "déjà configuré", tr: "zaten ayarlı", tw: "已設定", uk: "уже встановлено", pl: "już ustawione").to_string(),
            Val::Dword(d) => format!("{d} -> {data}"),
            Val::Missing => tf!("(нет) -> {data}", "(none) -> {data}", ar: "(لا شيء) -> {data}", ja: "(なし) -> {data}", pt: "(nenhum) -> {data}", zh: "（无） -> {data}", es: "(nada) -> {data}", de: "(keine) -> {data}", fr: "(aucun) -> {data}", tr: "(yok) -> {data}", tw: "（無） -> {data}", uk: "(немає) -> {data}", pl: "(brak) -> {data}"),
            Val::Other => t!("не DWORD, не трогаем", "not a DWORD, left alone", ar: "ليست DWORD، تُركت كما هي", ja: "DWORD ではないため変更しません", pt: "não é DWORD, mantido", zh: "不是 DWORD，保持不变", es: "no es un DWORD, se deja como está", de: "kein DWORD, bleibt unverändert", fr: "n’est pas un DWORD, laissé inchangé", tr: "DWORD değil, dokunulmadı", tw: "非 DWORD 類型，保持不變", uk: "не DWORD, не чіпаємо", pl: "to nie DWORD, pozostawiono bez zmian").into(),
        };
        println!("{}", tf!("  политика  {0:<34} {1}   ({2})", "  policy  {0:<34} {1}   ({2})", ar: "  سياسة  {0:<34} {1}   ({2})", ja: "  ポリシー  {0:<34} {1}   ({2})", pt: "  política  {0:<34} {1}   ({2})", zh: "  策略    {0:<34} {1}   ({2})", es: "  directiva {0:<34} {1}   ({2})", de: "  Richtlinie {0:<34} {1}   ({2})", fr: "  stratégie  {0 :<34} {1}   ({2})", tr: "  ilke    {0:<34} {1}   ({2})", tw: "  原則    {0:<34} {1}   ({2})", uk: "  політика  {0:<34} {1}   ({2})", pl: "  zasada  {0:<34} {1}   ({2})", value, state, why));
    }
    let mm_state = match parse_mmagent_bool(run_ps_const(MmAgentFeature::ApplicationPreLaunch.query_cmd())) {
        Ok(true) => t!("включено -> выключено", "on -> off", ar: "تشغيل -> إيقاف", ja: "オン -> オフ", pt: "ligado -> desligado", zh: "开 -> 关", es: "activado -> desactivado", de: "an -> aus", fr: "activé -> désactivé", tr: "açık -> kapalı", tw: "開啟 -> 關閉", uk: "увімкнено -> вимкнено", pl: "włączone -> wyłączone"),
        Ok(false) => t!("уже выключено", "already off", ar: "متوقف بالفعل", ja: "すでにオフ", pt: "já desligado", zh: "已关闭", es: "ya desactivado", de: "bereits aus", fr: "déjà désactivé", tr: "zaten kapalı", tw: "已關閉", uk: "уже вимкнено", pl: "już wyłączone"),
        Err(_) => t!("недоступно (будет пропущено)", "unavailable (will be skipped)", ar: "غير متاح (سيتم التخطي)", ja: "利用不可 (スキップされます)", pt: "indisponível (será ignorado)", zh: "不可用（将跳过）", es: "no disponible (se omitirá)", de: "nicht verfügbar (wird übersprungen)", fr: "indisponible (sera ignoré)", tr: "kullanılamıyor (atlanacak)", tw: "無法使用（將略過）", uk: "недоступно (буде пропущено)", pl: "niedostępne (zostanie pominięte)"),
    };
    let mm_why = t!("предзапуск приложений выключен (SysMain и MemoryCompression сохраняются)", "app prelaunch off (SysMain and MemoryCompression preserved)", ar: "إيقاف التشغيل المسبق للتطبيقات (مع الحفاظ على SysMain وMemoryCompression)", ja: "アプリのプリランチを無効化 (SysMain と MemoryCompression は維持)", pt: "pré-inicialização de apps desativada (SysMain e MemoryCompression preservados)", zh: "关闭应用预启动（保留 SysMain 和 MemoryCompression）", es: "precarga de aplicaciones desactivada (se preservan SysMain y MemoryCompression)", de: "App-Vorabstart aus (SysMain und MemoryCompression bleiben aktiv)", fr: "Prélancement des applications désactivé (SysMain et MemoryCompression préservés)", tr: "uygulama ön başlatma kapalı (SysMain ve MemoryCompression korunur)", tw: "關閉應用程式預先啟動（保留 SysMain 與 MemoryCompression）", uk: "попередній запуск програм вимкнено (SysMain і MemoryCompression зберігаються)", pl: "wstępne uruchamianie aplikacji wyłączone (SysMain i MemoryCompression zachowane)");
    println!("{}", tf!("  MMAgent   {0:<34} {1}   ({2})", "  MMAgent {0:<34} {1}   ({2})", ar: "  MMAgent {0:<34} {1}   ({2})", ja: "  MMAgent {0:<34} {1}   ({2})", pt: "  MMAgent {0:<34} {1}   ({2})", zh: "  MMAgent {0:<34} {1}   ({2})", es: "  MMAgent   {0:<34} {1}   ({2})", de: "  MMAgent    {0:<34} {1}   ({2})", fr: "  MMAgent    {0 :<34} {1}   ({2})", tr: "  MMAgent {0:<34} {1}   ({2})", tw: "  MMAgent {0:<34} {1}   ({2})", uk: "  MMAgent   {0:<34} {1}   ({2})", pl: "  MMAgent {0:<34} {1}   ({2})", MmAgentFeature::ApplicationPreLaunch.as_str(), mm_state, mm_why));
}

pub(crate) fn apply_hdd(include_8dot3: bool, log: &mut Log) -> Result<u32, String> {
    apply_hdd_with(
        include_8dot3,
        log,
        |k| reg::exists(&reg::user_path(k), None),
        reg_val,
        reg_set,
        run_ps_const,
    )
}

pub(crate) fn apply_hdd_with(
    include_8dot3: bool,
    log: &mut Log,
    mut key_exists: impl FnMut(&str) -> bool,
    mut query_reg: impl FnMut(&str, &str) -> Val,
    mut write_reg: impl FnMut(&str, &str, u32) -> bool,
    mut run_ps: impl FnMut(&'static str) -> (bool, String),
) -> Result<u32, String> {
    let mut failed = 0;
    let do_key_existed = key_exists(DO_POLICY_KEY);
    let mut do_key_logged = false;
    for (key, value, data, _) in hdd_regs(include_8dot3) {
        if is_vetoed_reg(key, value) {
            continue;
        }
        let old = match query_reg(key, value) {
            Val::Dword(d) if reg_already_satisfied(key, value, data, d) => {
                println!("{}", tf!("пропуск {value}: уже {d}", "skip   {value}: already {d}", ar: "تخطي   {value}: بالفعل {d}", ja: "スキップ {value}: すでに {d}", pt: "ignorar {value}: já é {d}", zh: "跳过   {value}：已经是 {d}", es: "omite  {value}: ya es {d}", de: "überspr. {value}: bereits {d}", fr: "ignoré   {value} : déjà {d}", tr: "atla   {value}: zaten {d}", tw: "略過   {value}：已經是 {d}", uk: "пропуск {value}: уже {d}", pl: "pominięto {value}: już ma wartość {d}"));
                continue;
            }
            Val::Other => {
                println!("{}", tf!("пропуск {value}: не DWORD, не трогаем", "skip   {value}: not a DWORD, left alone", ar: "تخطي   {value}: ليست DWORD، تُركت كما هي", ja: "スキップ {value}: DWORD ではないため変更しません", pt: "ignorar {value}: não é DWORD, mantido", zh: "跳过   {value}：不是 DWORD，保持不变", es: "omite  {value}: no es un DWORD, se deja como está", de: "überspr. {value}: kein DWORD, bleibt unverändert", fr: "ignoré   {value} : n’est pas un DWORD, laissé inchangé", tr: "atla   {value}: DWORD değil, dokunulmadı", tw: "略過   {value}：非 DWORD 類型，保持不變", uk: "пропуск {value}: не DWORD, не чіпаємо", pl: "pominięto {value}: to nie DWORD, pozostawiono bez zmian"));
                continue;
            }
            Val::Dword(d) => d.to_string(),
            Val::Missing => "-".into(),
        };
        let before_key = log.len();
        let need_key_entry = !do_key_existed && !do_key_logged && key.eq_ignore_ascii_case(DO_POLICY_KEY);
        if need_key_entry {
            log.line(&format!("regkey|{DO_POLICY_KEY}"))?;
        }
        let ok = log.record(&format!("reg|{key}|{value}|{old}"), || write_reg(key, value, data))?;
        if need_key_entry {
            if ok { do_key_logged = true; } else { log.cut(before_key); }
        }
        failed += !ok as u32;
        println!("{}", tf!("{0}  {value} = {data}", "{0}  {value} = {data}", ar: "{0}  {value} = {data}", ja: "{0}  {value} = {data}", pt: "{0}  {value} = {data}", zh: "{0}  {value} = {data}", es: "{0}  {value} = {data}", tw: "{0}  {value} = {data}", uk: "{0}  {value} = {data}", de: "{0}  {value} = {data}", pl: "{0}  {value} = {data}", done(ok)));
    }
    apply_mmagent_with(MmAgentFeature::ApplicationPreLaunch, log, &mut run_ps)?;
    Ok(failed)
}

fn apply_mmagent_with(
    feature: MmAgentFeature,
    log: &mut Log,
    run_ps: &mut impl FnMut(&'static str) -> (bool, String),
) -> Result<(), String> {
    match parse_mmagent_bool(run_ps(feature.query_cmd())) {
        Err(_) => {
            println!("{}", tf!("предупреждение: MMAgent ({0}) недоступен — пропущено без отмены остальных изменений", "warn   MMAgent ({0}) unavailable — skipped without aborting registry changes", ar: "تحذير  MMAgent ({0}) غير متاح — تم التخطي دون إلغاء تغييرات السجل", ja: "警告   MMAgent ({0}) は利用不可 — レジストリ変更を中止せずスキップしました", pt: "aviso  MMAgent ({0}) indisponível — ignorado sem cancelar alterações do registro", zh: "警告   MMAgent（{0}）不可用 — 已跳过，不影响注册表更改", es: "aviso  MMAgent ({0}) no disponible — omitido sin abortar los cambios del registro", de: "Warn.  MMAgent ({0}) nicht verfügbar — übersprungen ohne Abbruch der Registrierungsänderungen", fr: "avert. MMAgent ({0}) indisponible — ignoré sans annuler les modifications du registre", tr: "uyarı  MMAgent ({0}) kullanılamıyor — kayıt defteri değişiklikleri iptal edilmeden atlandı", tw: "警告   MMAgent（{0}）無法使用 — 已略過，不影響登錄檔變更", uk: "попередження: MMAgent ({0}) недоступний — пропущено без скасування змін реєстру", pl: "uwaga  MMAgent ({0}) niedostępny — pominięto bez przerywania zmian w rejestrze", feature.as_str()));
        }
        Ok(false) => {
            println!("{}", tf!("пропуск MMAgent {0}: уже выключено", "skip   MMAgent {0}: already off", ar: "تخطي   MMAgent {0}: متوقف بالفعل", ja: "スキップ MMAgent {0}: すでにオフ", pt: "ignorar MMAgent {0}: já desligado", zh: "跳过   MMAgent {0}：已关闭", es: "omite  MMAgent {0}: ya desactivado", de: "überspr. MMAgent {0}: bereits aus", fr: "ignoré   MMAgent {0} : déjà désactivé", tr: "atla   MMAgent {0}: zaten kapalı", tw: "略過   MMAgent {0}：已關閉", uk: "пропуск MMAgent {0}: уже вимкнено", pl: "pominięto MMAgent {0}: już wyłączone", feature.as_str()));
        }
        Ok(true) => {
            let entry = format!("mmagent|{}|true", feature.as_str());
            let ok = log.record(&entry, || run_ps(feature.disable_cmd()).0)?;
            if ok {
                println!("{}", tf!("{0}  MMAgent {1}: выключено", "{0}  MMAgent {1}: off", ar: "{0}  MMAgent {1}: إيقاف", ja: "{0}  MMAgent {1}: オフ", pt: "{0}  MMAgent {1}: desligado", zh: "{0}  MMAgent {1}：已关闭", es: "{0}  MMAgent {1}: desactivado", de: "{0}  MMAgent {1}: aus", fr: "{0}  MMAgent {1} : désactivé", tr: "{0}  MMAgent {1}: kapalı", tw: "{0}  MMAgent {1}：已關閉", uk: "{0}  MMAgent {1}: вимкнено", pl: "{0}  MMAgent {1}: wyłączone", done(true), feature.as_str()));
            } else {
                println!("{}", tf!("предупреждение: не удалось отключить MMAgent ({0}) — пропущено", "warn   could not disable MMAgent ({0}) — skipped", ar: "تحذير  تعذر تعطيل MMAgent ({0}) — تم التخطي", ja: "警告   MMAgent ({0}) を無効化できませんでした — スキップしました", pt: "aviso  não foi possível desativar MMAgent ({0}) — ignorado", zh: "警告   无法禁用 MMAgent（{0}）— 已跳过", es: "aviso  no se pudo desactivar MMAgent ({0}) — omitido", de: "Warn.  MMAgent ({0}) konnte nicht deaktiviert werden — übersprungen", fr: "avert. impossible de désactiver MMAgent ({0}) — ignoré", tr: "uyarı  MMAgent ({0}) devre dışı bırakılamadı — atlandı", tw: "警告   無法停用 MMAgent（{0}）— 已略過", uk: "попередження: не вдалося вимкнути MMAgent ({0}) — пропущено", pl: "uwaga  nie udało się wyłączyć MMAgent ({0}) — pominięto", feature.as_str()));
            }
        }
    }
    Ok(())
}

pub(crate) fn restore_mmagent(feature: MmAgentFeature, enabled: bool) -> bool {
    restore_mmagent_with(feature, enabled, run_ps_const)
}

pub(crate) fn restore_mmagent_with(
    feature: MmAgentFeature,
    enabled: bool,
    mut run_ps: impl FnMut(&'static str) -> (bool, String),
) -> bool {
    let cmd = if enabled { feature.enable_cmd() } else { feature.disable_cmd() };
    run_ps(cmd).0
}

pub(crate) fn restore_created_key(key: &str) -> bool {
    restore_created_key_with(
        key,
        |k| reg::exists(&reg::user_path(k), None),
        |k| reg::values(&reg::user_path(k)).is_empty() && reg::subkeys(&reg::user_path(k)).is_empty(),
        |k| reg::delete_tree(&reg::user_path(k)).is_ok(),
    )
}

pub(crate) fn restore_created_key_with(
    key: &str,
    exists: impl FnOnce(&str) -> bool,
    is_empty: impl FnOnce(&str) -> bool,
    delete_tree: impl FnOnce(&str) -> bool,
) -> bool {
    if !created_key_allowed(key) {
        return false;
    }
    if !exists(key) || !is_empty(key) {
        return true;
    }
    delete_tree(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::undo::{UndoEntry, known, parse_undo_line, undo_journal};
    use std::{
        cell::{Cell, RefCell},
        collections::HashMap,
        env,
        fs::{self, OpenOptions},
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    fn temp_log() -> (Log, PathBuf) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("winrust-debloat-hdd-{}-{id}.txt", std::process::id()));
        let f = OpenOptions::new().create(true).truncate(true).write(true).open(&path).unwrap();
        drop(f);
        let f = OpenOptions::new().create(true).append(true).open(&path).unwrap();
        (Log::new(f, path.clone()), path)
    }

    #[test]
    fn veto_invariants_block_forbidden_services_regs_and_mmagent() {
        for svc in ["DoSvc", "dosvc", "DefragSvc", "SysMain", "sysmain"] {
            assert!(is_vetoed_service(svc), "{svc} must be vetoed");
            let line = format!("svc|{svc}|auto");
            let entry = parse_undo_line(&line).unwrap();
            assert!(!known(&entry), "undo::known must reject vetoed service {svc}");
        }
        for (k, v) in [
            (r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "PagingFiles"),
            (r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "ExistingPageFiles"),
            (r"HKLM\SYSTEM\CurrentControlSet\Enum\SCSI\Disk\Device Parameters\Disk", "CacheIsPowerProtected"),
            (r"HKLM\SYSTEM\CurrentControlSet\Enum\SCSI\Disk\Device Parameters\Disk", "WriteCacheEnableOverride"),
        ] {
            assert!(is_vetoed_reg(k, v), "{k}\\{v} must be vetoed");
            let line = format!("reg|{k}|{v}|0");
            let entry = parse_undo_line(&line).unwrap();
            assert!(!known(&entry), "undo::known must reject vetoed reg {k}\\{v}");
        }
        assert!(is_vetoed_mmagent("MemoryCompression"));
        assert!(MmAgentFeature::parse("MemoryCompression").is_none());
        assert!(parse_undo_line("mmagent|MemoryCompression|true").is_none());
        assert!(parse_undo_line("mmagent|ApplicationPreLaunch; calc|true").is_none());
        for (k, v, _, _) in all_hdd_regs() {
            assert!(!is_vetoed_reg(k, v), "hdd profile must never include vetoed reg {k}\\{v}");
        }
    }

    #[test]
    fn last_access_bitmask_u32_high_bit_is_preserved_and_recognized() {
        for disabled in [1u32, 0x8000_0000, 0x8000_0002] {
            assert!(is_last_access_disabled(disabled), "{disabled:#x}");
            assert!(reg_already_satisfied(NTFS_FS_KEY, "NtfsDisableLastAccessUpdate", 1, disabled));
        }
        for enabled in [0u32, 0x8000_0001, 0x8000_0003] {
            assert!(!is_last_access_disabled(enabled), "{enabled:#x}");
            assert!(!reg_already_satisfied(NTFS_FS_KEY, "NtfsDisableLastAccessUpdate", 1, enabled));
        }
        // 0x80000003 (2147483651) overflows i32 and must round-trip cleanly as u32 in undo-hdd.txt
        let line = format!("reg|{NTFS_FS_KEY}|NtfsDisableLastAccessUpdate|{}", 0x8000_0003u32);
        let parsed = parse_undo_line(&line).expect("u32 with high bit must parse");
        assert!(known(&parsed));
        let UndoEntry::Registry { previous, .. } = parsed else { panic!("expected Registry") };
        assert_eq!(previous.parse::<u32>().unwrap(), 0x8000_0003u32);
    }

    #[test]
    fn hdd_regs_8dot3_is_opt_in() {
        let base = hdd_regs(false);
        assert_eq!(base.len(), 3);
        assert!(base.iter().all(|(_, v, _, _)| *v != "NtfsDisable8dot3NameCreation"));
        let with = hdd_regs(true);
        assert_eq!(with.len(), 4);
        assert!(with.iter().any(|(_, v, d, _)| *v == "NtfsDisable8dot3NameCreation" && *d == 1));
    }

    #[test]
    fn mmagent_parsing_handles_true_false_and_errors() {
        assert_eq!(parse_mmagent_bool((true, "True\r\n".into())), Ok(true));
        assert_eq!(parse_mmagent_bool((true, "  false \n".into())), Ok(false));
        assert!(parse_mmagent_bool((false, "Access denied".into())).is_err());
        assert!(parse_mmagent_bool((true, String::new())).is_err());
        assert!(parse_mmagent_bool((true, "maybe".into())).is_err());
    }

    #[test]
    fn mmagent_failure_warns_truncates_and_does_not_abort_registry_tweaks() {
        let (mut log, path) = temp_log();
        let mut written = Vec::new();
        let failed = apply_hdd_with(
            false,
            &mut log,
            |_| false,
            |_, v| match v {
                "NtfsDisableLastAccessUpdate" => Val::Dword(0x8000_0003),
                _ => Val::Missing,
            },
            |k, v, d| {
                written.push((k.to_string(), v.to_string(), d));
                true
            },
            |cmd| {
                if cmd.contains("Get-MMAgent") {
                    (true, "True\r\n".into())
                } else {
                    (false, "Disable-MMAgent failed".into())
                }
            },
        ).unwrap();
        assert_eq!(failed, 0, "MMAgent failure must warn without failing registry tweaks");
        assert_eq!(written.len(), 3);
        drop(log);
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("mmagent|"), "failed MMAgent entry must be truncated from undo log");
        assert!(text.contains(&format!("regkey|{DO_POLICY_KEY}\n")));
        assert!(text.contains(&format!("reg|{NTFS_FS_KEY}|NtfsDisableLastAccessUpdate|2147483651\n")));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn apply_and_undo_round_trip_lifo_and_delete_newly_created_policy_key() {
        let (mut log, path) = temp_log();
        let store: RefCell<HashMap<(String, String), u32>> = RefCell::new(HashMap::new());
        store.borrow_mut().insert((NTFS_FS_KEY.into(), "NtfsDisableLastAccessUpdate".into()), 0x8000_0003);
        let do_key_exists = Cell::new(false);
        let mut prelaunch = true;

        let failed = apply_hdd_with(
            true,
            &mut log,
            |k| if k.eq_ignore_ascii_case(DO_POLICY_KEY) { do_key_exists.get() } else { true },
            |k, v| store.borrow().get(&(k.into(), v.into())).copied().map_or(Val::Missing, Val::Dword),
            |k, v, d| {
                if k.eq_ignore_ascii_case(DO_POLICY_KEY) {
                    do_key_exists.set(true);
                }
                store.borrow_mut().insert((k.into(), v.into()), d);
                true
            },
            |cmd| {
                if cmd.contains("Get-MMAgent") {
                    (true, if prelaunch { "True\r\n" } else { "False\r\n" }.into())
                } else if cmd.contains("Disable-MMAgent -ApplicationPreLaunch") {
                    prelaunch = false;
                    (true, String::new())
                } else {
                    panic!("unexpected PS cmd: {cmd}");
                }
            },
        ).unwrap();
        assert_eq!(failed, 0);
        drop(log);
        assert!(do_key_exists.get());
        assert!(!prelaunch);
        assert_eq!(store.borrow().get(&(DO_POLICY_KEY.into(), "DODownloadMode".into())), Some(&0));
        assert_eq!(store.borrow().get(&(DO_POLICY_KEY.into(), "DOAbsoluteMaxCacheSize".into())), Some(&2));
        assert_eq!(store.borrow().get(&(NTFS_FS_KEY.into(), "NtfsDisableLastAccessUpdate".into())), Some(&1));
        assert_eq!(store.borrow().get(&(NTFS_FS_KEY.into(), "NtfsDisable8dot3NameCreation".into())), Some(&1));

        // Double-apply protection: while undo file exists, guard_hdd_reapply refuses to overwrite backup
        let backup_snapshot = fs::read_to_string(&path).unwrap();
        assert!(!guard_hdd_reapply(&path));
        assert_eq!(fs::read_to_string(&path).unwrap(), backup_snapshot);

        // Now replay undo LIFO
        let mut steps = Vec::new();
        undo_journal(&path, fs::read_to_string(&path), |entry| {
            assert!(known(&entry));
            match entry {
                UndoEntry::MmAgent { feature, enabled } => {
                    steps.push(format!("mmagent:{}:{enabled}", feature.as_str()));
                    restore_mmagent_with(feature, enabled, |cmd| {
                        assert_eq!(cmd, "$ErrorActionPreference='Stop'; Enable-MMAgent -ApplicationPreLaunch");
                        prelaunch = true;
                        (true, String::new())
                    })
                }
                UndoEntry::Registry { key, value, previous: "-" } => {
                    steps.push(format!("del:{value}"));
                    store.borrow_mut().remove(&(key.into(), value.into()));
                    true
                }
                UndoEntry::Registry { key, value, previous } => {
                    let v: u32 = previous.parse().unwrap();
                    steps.push(format!("set:{value}={v}"));
                    store.borrow_mut().insert((key.into(), value.into()), v);
                    true
                }
                UndoEntry::CreatedRegKey(key) => {
                    steps.push(format!("delkey:{key}"));
                    restore_created_key_with(
                        key,
                        |_| do_key_exists.get(),
                        |k| store.borrow().keys().all(|(sk, _)| !sk.eq_ignore_ascii_case(k)),
                        |_| {
                            do_key_exists.set(false);
                            true
                        },
                    )
                }
                _ => panic!("unexpected undo entry"),
            }
        }).unwrap();

        assert!(!backup_snapshot.is_empty());
        assert!(!path.exists(), "undo file removed after full restore");
        assert!(guard_hdd_reapply(&path));
        assert!(!do_key_exists.get(), "newly created DeliveryOptimization key deleted once empty");
        assert!(prelaunch, "ApplicationPreLaunch re-enabled");
        assert_eq!(store.borrow().get(&(NTFS_FS_KEY.into(), "NtfsDisableLastAccessUpdate".into())), Some(&0x8000_0003));
        assert!(!store.borrow().contains_key(&(NTFS_FS_KEY.into(), "NtfsDisable8dot3NameCreation".into())));
        assert!(!store.borrow().contains_key(&(DO_POLICY_KEY.into(), "DODownloadMode".into())));
        assert!(!store.borrow().contains_key(&(DO_POLICY_KEY.into(), "DOAbsoluteMaxCacheSize".into())));
        // Verify LIFO order: values deleted before the newly created key is removed
        assert_eq!(steps.last().unwrap(), &format!("delkey:{DO_POLICY_KEY}"));
    }

    #[test]
    fn restore_created_key_keeps_non_empty_and_rejects_unknown_keys() {
        assert!(!restore_created_key_with(r"HKLM\SOFTWARE\Other", |_| true, |_| true, |_| panic!("must not delete")));
        assert!(restore_created_key_with(DO_POLICY_KEY, |_| true, |_| false, |_| panic!("must not delete non-empty")));
        assert!(restore_created_key_with(DO_POLICY_KEY, |_| false, |_| true, |_| panic!("already absent")));
        let mut deleted = false;
        assert!(restore_created_key_with(DO_POLICY_KEY, |_| true, |_| true, |_| {
            deleted = true;
            true
        }));
        assert!(deleted);
    }
}
