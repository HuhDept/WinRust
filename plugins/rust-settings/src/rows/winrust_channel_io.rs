//! Read-only Stable baseline lookup and allowlisted external link / folder launchers for Developer updates.
use super::*;
use winrust_common::dev_updates::is_valid_commit_sha;
use winrust_common::dialog::{DialogSpec, DialogTheme, ask_with_theme};

pub(super) const GIT_DOWNLOAD_URL: &str = "https://git-scm.com/download/win";

/// Resolves the live `rust-settings` theme, Aurora backdrop, custom accent, and corners for modal dialogs.
pub(super) fn settings_dialog_theme() -> DialogTheme {
    crate::glass::reload_aurora();
    let t = crate::draw::theme();
    let st = winrust_common::style::style();
    DialogTheme {
        bg: t.bg, card: t.card, sep: t.sep, hover: t.hover, accent: t.accent,
        fg: t.fg, dim: t.dim, light: t.light, square: t.square, glass: t.glass,
        glows: st.glows(), accent_primary_buttons: true,
        use_style_backdrop: matches!(st, winrust_common::style::Style::Road | winrust_common::style::Style::Ruby | winrust_common::style::Style::Terminal | winrust_common::style::Style::Win98),
    }
}

pub(super) fn ask_settings(owner: HWND, spec: &DialogSpec) -> i32 {
    ask_with_theme(owner, spec, Some(settings_dialog_theme()))
}

pub(super) fn pending_note() -> String {
    t!("Обновление плагинов не завершено — повторите без повторной загрузки.", "Plugin refresh incomplete — retry without downloading again.", ar: "تحديث الإضافات غير مكتمل — أعد المحاولة دون تنزيل مرة أخرى.", ja: "プラグイン更新が未完了です。再ダウンロードせずに再試行してください。", pt: "Atualização de plugins incompleta — tente novamente sem baixar de novo.", zh: "插件刷新未完成，请直接重试（无需重新下载）。", cs: "Obnovení zásuvných modulů je neúplné — opakujte bez nového stahování.", es: "Actualización de complementos incompleta; reintenta sin volver a descargar.", de: "Plugin-Aktualisierung unvollständig — ohne erneuten Download wiederholen.", fr: "Actualisation des plugins incomplète — réessayez sans retélécharger.", tr: "Eklenti yenileme eksik — yeniden indirmeden tekrar deneyin.", tw: "外掛程式重新整理尚未完成，請直接重試（無需重新下載）。", ko: "플러그인 새로 고침이 완료되지 않았습니다. 다시 다운로드하지 않고 재시도하세요.", uk: "Оновлення плагінів не завершено — повторіть без повторного завантаження.", pl: "Odświeżanie wtyczek niekompletne — ponów bez ponownego pobierania.").into()
}

pub(super) fn stale_notice_note() -> String {
    t!("Канал обновлён до Stable — уведомление канала разработчика больше не активно.", "Update channel is now Stable — this developer notification is no longer active.", ar: "أصبحت القناة مستقرة الآن — إشعار المطورين هذا لم يعد نشطًا.", ja: "更新チャンネルは安定版です。この開発者通知はもう有効ではありません。", pt: "O canal agora é Estável — esta notificação de desenvolvedor não está mais ativa.", zh: "更新频道现为稳定版，此开发者通知已失效。", cs: "Kanál aktualizací je nyní Stable — toto vývojářské oznámení již není aktivní.", es: "El canal ahora es Estable; esta notificación de desarrollador ya no está activa.", de: "Der Update-Kanal ist jetzt Stable — diese Entwicklerbenachrichtigung ist nicht mehr aktiv.", fr: "Le canal est désormais Stable — cette notification développeur n’est plus active.", tr: "Güncelleme kanalı artık Kararlı — bu geliştirici bildirimi artık etkin değil.", tw: "更新頻道目前已設為穩定版，此開發者通知已不再生效。", ko: "업데이트 채널이 안정판으로 바뀌어 이 개발자 알림은 더 이상 유효하지 않습니다.", uk: "Канал оновлено до Stable — сповіщення каналу розробника більше не активне.", pl: "Kanał aktualizacji to teraz Stable — to powiadomienie deweloperskie nie jest już aktywne.").into()
}

pub(super) fn dev_action_rows(st: &super::winrust_channel::DevUiState, pending: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    if !st.busy {
        if pending {
            rows.push(Row::Item(t!("Повторить обновление плагинов", "Retry plugin refresh", ar: "إعادة محاولة تحديث الإضافات", ja: "プラグイン更新を再試行", pt: "Tentar atualizar plugins novamente", zh: "重试刷新插件", cs: "Opakovat obnovení zásuvných modulů", es: "Reintentar actualización de complementos", de: "Plugin-Aktualisierung wiederholen", fr: "Réessayer l’actualisation des plugins", tr: "Eklenti yenilemeyi tekrar dene", tw: "重試重新整理外掛程式", ko: "플러그인 새로 고침 재시도", uk: "Повторити оновлення плагінів", pl: "Ponów odświeżanie wtyczek").into(), String::new(), Cmd::WinRustDevRetry));
        }
        if let Some(b) = &st.available {
            let short = b.short_sha();
            rows.push(Row::Item(tf!("Скачать сборку (Commit {short})", "Download build (Commit {short})", ar: "تنزيل الإصدار (Commit {short})", ja: "ビルドをダウンロード (Commit {short})", pt: "Baixar build (Commit {short})", zh: "下载构建 (Commit {short})", cs: "Stáhnout sestavení (Commit {short})", es: "Descargar compilación (Commit {short})", de: "Build herunterladen (Commit {short})", fr: "Télécharger le build (Commit {short})", tr: "Derlemeyi indir (Commit {short})", tw: "下載建置 (Commit {short})", ko: "빌드 다운로드 (Commit {short})", uk: "Завантажити збірку (Commit {short})", pl: "Pobierz kompilację (Commit {short})"), String::new(), Cmd::WinRustDevDownload));
            rows.push(Row::Item(tf!("Открыть коммит {short} на GitHub", "Open commit {short} on GitHub", ar: "فتح الإيداع {short} على GitHub", ja: "GitHub でコミット {short} を開く", pt: "Abrir commit {short} no GitHub", zh: "在 GitHub 上打开提交 {short}", cs: "Otevřít commit {short} na GitHubu", es: "Abrir commit {short} en GitHub", de: "Commit {short} auf GitHub öffnen", fr: "Ouvrir le commit {short} sur GitHub", tr: "{short} commitini GitHub’da aç", tw: "在 GitHub 開啟 commit {short}", ko: "GitHub에서 커밋 {short} 열기", uk: "Відкрити коміт {short} на GitHub", pl: "Otwórz commit {short} na GitHubie"), String::new(), Cmd::WinRustDevOpenUrl(b.commit_url())));
        }
        if st.needs_git {
            rows.push(Row::Item(t!("Скачать Git for Windows", "Download Git for Windows", ar: "تنزيل Git for Windows", ja: "Git for Windows をダウンロード", pt: "Baixar Git for Windows", zh: "下载 Git for Windows", cs: "Stáhnout Git for Windows", es: "Descargar Git for Windows", de: "Git for Windows herunterladen", fr: "Télécharger Git for Windows", tr: "Git for Windows indir", tw: "下載 Git for Windows", ko: "Git for Windows 다운로드", uk: "Завантажити Git for Windows", pl: "Pobierz Git for Windows").into(), String::new(), Cmd::WinRustDevOpenUrl(GIT_DOWNLOAD_URL.into())));
        }
        if let Some(dir) = st.downloaded_zip.as_deref().and_then(|p| p.parent()) {
            rows.push(Row::Item(t!("Открыть папку загрузок", "Open download folder", ar: "فتح مجلد التنزيلات", ja: "ダウンロードフォルダーを開く", pt: "Abrir pasta de downloads", zh: "打开下载文件夹", cs: "Otevřít složku stažených souborů", es: "Abrir carpeta de descargas", de: "Download-Ordner öffnen", fr: "Ouvrir le dossier de téléchargement", tr: "İndirme klasörünü aç", tw: "開啟下載資料夾", ko: "다운로드 폴더 열기", uk: "Відкрити папку завантажень", pl: "Otwórz folder pobrań").into(), String::new(), Cmd::WinRustDevOpenFolder(dir.to_string_lossy().into_owned())));
        }
    }
    rows
}

pub(super) fn is_allowed_external_url(url: &str) -> bool {
    url == GIT_DOWNLOAD_URL
        || url.strip_prefix("https://github.com/HuhDept/WinRust/commit/").is_some_and(is_valid_commit_sha)
}

pub(crate) fn open_dev_url(url: &str) {
    if !is_allowed_external_url(url) {
        return;
    }
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(), wide("open").as_ptr(), wide(url).as_ptr(),
            std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL,
        );
    }
}

pub(crate) fn open_dev_folder(dir: &str) {
    if !std::path::Path::new(dir).is_dir() {
        return;
    }
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(), wide("open").as_ptr(), wide(dir).as_ptr(),
            std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL,
        );
    }
}

/// Fetches the latest Stable manifest version without modifying `update-state.txt`.
pub(super) fn resolve_latest_stable_readonly() -> Result<String, String> {
    winrust_common::install::latest_stable_version()
}

pub(super) fn retry_elevation_target<'a>(self_exe: &'a std::path::Path, current_exe: &'a std::path::Path, has_pending_stable: bool) -> (&'a std::path::Path, &'static str) {
    if has_pending_stable { (current_exe, "--retry-plugin-refresh") } else { (self_exe, "autoupdate apply") }
}

/// Elevated helper invoked by Settings when `pending-stable.txt` exists so pre-change Stable
/// launchers that never write `plugins-build.txt` still finalize markers and registry state offline.
pub(crate) fn run_retry_plugin_refresh_cli() -> i32 {
    use std::os::windows::process::CommandExt;
    use winrust_common::install::{clear_wait_baseline_reg, home, persist_stable_channel_reg, retry_installed_apply_in, self_exe};
    if !winrust_common::launch::elevated() {
        return 1;
    }
    let Ok(me) = std::env::current_exe() else {
        return 1;
    };
    let target = self_exe();
    let res = retry_installed_apply_in(
        &me,
        &target,
        &home(),
        |exe, args| {
            let o = std::process::Command::new(exe).args(args).creation_flags(0x0800_0000).output().map_err(|e| format!("autoupdate apply: {e}"))?;
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if o.status.success() { Ok(out) } else if !err.is_empty() { Err(err) } else if !out.is_empty() { Err(out) } else { Err(format!("autoupdate apply: exit {}", o.status)) }
        },
        persist_stable_channel_reg,
        clear_wait_baseline_reg,
    );
    if res.is_ok() { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::is_allowed_external_url;

    #[test]
    fn external_url_allowlist_permits_only_commit_and_git_download() {
        assert!(is_allowed_external_url(super::GIT_DOWNLOAD_URL));
        assert!(is_allowed_external_url("https://github.com/HuhDept/WinRust/commit/d1ccf226a3407f1a6f8c5e27cb175f7d9c777b5a"));
        assert!(!is_allowed_external_url("https://github.com/HuhDept/WinRust/commit/bad"));
        assert!(!is_allowed_external_url("https://evil.example/payload.exe"));
    }

    #[test]
    fn retry_elevation_target_uses_settings_helper_when_pending_stable_exists() {
        let winrust = std::path::Path::new(r"C:\Program Files\WinRust\WinRust.exe");
        let settings = std::path::Path::new(r"C:\Program Files\rust-settings\rust-settings.exe");
        assert_eq!(super::retry_elevation_target(winrust, settings, true), (settings, "--retry-plugin-refresh"));
        assert_eq!(super::retry_elevation_target(winrust, settings, false), (winrust, "autoupdate apply"));
    }
}
