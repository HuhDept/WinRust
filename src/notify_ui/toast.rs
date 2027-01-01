use crate::*;

const AUMID: &str = "WinRust.Updater";
const AUMID_KEY: &str = r"HKCU\Software\Classes\AppUserModelId\WinRust.Updater";
const PROTO_KEY: &str = r"HKCU\Software\Classes\winrust-update";

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Strictly parses `winrust-update://apply/v0.8.8` and returns `Some("v0.8.8")` only for valid version strings.
pub(crate) fn parse_apply_uri(uri: &str) -> Option<String> {
    i18n::install::parse_apply_uri(uri)
}

/// Strictly parses `winrust-update://dev/check` or `winrust-update://dev/refresh`.
pub(crate) fn parse_dev_uri(uri: &str) -> Option<i18n::install::DevNoticeAction> {
    i18n::install::parse_dev_uri(uri)
}

/// Routes a validated `UpdateNotice` to `rust-settings` (protocol URI) or standalone `WinRust Updater.exe`.
/// Developer notices never pass through Stable `--apply` or `winrust-update://apply/`.
pub(crate) fn launch_notice(notice: &i18n::install::UpdateNotice) {
    if i18n::install::settings_installed() {
        let uri = i18n::install::format_notice_uri(notice);
        let _ = winrust_common::launch::executable_args(&i18n::install::settings_exe(), &[&uri]);
    } else {
        let exe = {
            let u = i18n::install::updater_exe();
            if u.is_file() { u } else { i18n::install::self_exe() }
        };
        let args = i18n::install::format_updater_args(notice);
        let _ = Command::new(exe).args(&args).creation_flags(0x0800_0000).spawn();
    }
}

pub(crate) fn launch_dev_uri(action: i18n::install::DevNoticeAction) {
    let notice = match action {
        i18n::install::DevNoticeAction::Check => i18n::install::UpdateNotice::DevAvailable("0000000".into()),
        i18n::install::DevNoticeAction::Refresh => i18n::install::UpdateNotice::DevRefreshPending(None),
    };
    launch_notice(&notice);
}

fn toast_exe_path() -> PathBuf {
    let u = i18n::install::updater_exe();
    if u.is_file() {
        return u;
    }
    let s = i18n::install::self_exe();
    if s.is_file() {
        return s;
    }
    env::current_exe().unwrap_or(s)
}

fn toast_command() -> String {
    if i18n::install::settings_installed() {
        // Point directly at unelevated rust-settings.exe so clicking the toast does not pop UAC twice.
        format!("\"{}\" \"%1\"", i18n::install::settings_exe().display())
    } else {
        format!("\"{}\" --apply-uri \"%1\"", toast_exe_path().display())
    }
}

fn register_toast() {
    let cmd = toast_command();
    let _ = run("reg", &["add", AUMID_KEY, "/v", "DisplayName", "/t", "REG_SZ", "/d", "WinRust Updater", "/f"]);
    let _ = run("reg", &["add", AUMID_KEY, "/v", "ShowInSettings", "/t", "REG_DWORD", "/d", "1", "/f"]);
    let _ = run("reg", &["add", PROTO_KEY, "/ve", "/t", "REG_SZ", "/d", "URL:WinRust Update", "/f"]);
    let _ = run("reg", &["add", PROTO_KEY, "/v", "URL Protocol", "/t", "REG_SZ", "/d", "", "/f"]);
    let _ = run("reg", &["add", &format!(r"{PROTO_KEY}\shell\open\command"), "/ve", "/t", "REG_SZ", "/d", &cmd, "/f"]);
}

/// Keeps an existing `winrust-update://` protocol registration pointing at `rust-settings.exe` when Settings is
/// installed, or at `WinRust Updater.exe` when Settings is removed.
pub(crate) fn refresh_toast_if_registered() {
    if out("reg", &["query", PROTO_KEY]).is_ok() {
        register_toast();
    }
}

pub(crate) fn unregister_toast() {
    let _ = run("reg", &["delete", AUMID_KEY, "/f"]);
    let _ = run("reg", &["delete", PROTO_KEY, "/f"]);
    if let Ok(session) = init() {
        let _ = run("reg", &["delete", &i18n::reg::for_user(AUMID_KEY, &session.sid), "/f"]);
        let _ = run("reg", &["delete", &i18n::reg::for_user(PROTO_KEY, &session.sid), "/f"]);
    }
}

/// The popup has two reasons: a version to get, or one that is installed while programs still run their old copy.
fn installed(ver: &str) -> bool {
    use i18n::install::parse_ver;
    parse_ver(&update::tracked_version()).zip(parse_ver(ver)).is_some_and(|(cur, v)| cur >= v)
}

pub(super) fn notify_title(notice: &i18n::install::UpdateNotice) -> String {
    match notice {
        i18n::install::UpdateNotice::DevAvailable(sha) => trf!("installer.developer_build_commit_is_available", sha = sha),
        i18n::install::UpdateNotice::DevRefreshPending(Some(sha)) => trf!("installer.plugin_refresh_incomplete_for_commit", sha = sha),
        i18n::install::UpdateNotice::DevRefreshPending(None) => tr!("installer.winrust_plugin_refresh_is_incomplete").into(),
        i18n::install::UpdateNotice::Stable(ver) if installed(ver) => trf!("installer.winrust_was_updated_to", ver = ver),
        i18n::install::UpdateNotice::Stable(ver) => trf!("installer.winrust_is_available", ver = ver),
    }
}

pub(super) fn notify_body(notice: &i18n::install::UpdateNotice) -> &'static str {
    match notice {
        i18n::install::UpdateNotice::DevAvailable(_) => tr!("installer.open_winrust_updates_to_review_and_downl"),
        i18n::install::UpdateNotice::DevRefreshPending(_) => tr!("installer.open_winrust_updates_to_retry_refreshing"),
        i18n::install::UpdateNotice::Stable(ver) if installed(ver) => tr!("installer.restart_the_running_programs_to_use_the"),
        i18n::install::UpdateNotice::Stable(_) => tr!("installer.update_your_installed_winrust_components"),
    }
}

pub(super) fn label_not_now() -> &'static str {
    tr!("installer.not_now")
}

pub(super) fn label_update_now(notice: &i18n::install::UpdateNotice) -> &'static str {
    match notice {
        i18n::install::UpdateNotice::DevAvailable(_) | i18n::install::UpdateNotice::DevRefreshPending(_) => tr!("installer.open_updates"),
        i18n::install::UpdateNotice::Stable(ver) if installed(ver) => tr!("installer.restart"),
        i18n::install::UpdateNotice::Stable(_) => tr!("installer.update_now"),
    }
}

/// Sends a real native Windows 10/11 Toast notification (Action Center) using WinRT COM.
pub(super) fn show_windows_toast(notice: &i18n::install::UpdateNotice, defer: impl FnOnce() -> bool) -> Result<bool, String> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        core::HSTRING,
    };
    register_toast();
    let title = xml_esc(&notify_title(notice));
    let body = xml_esc(notify_body(notice));
    let not_now = xml_esc(label_not_now());
    let update_now = xml_esc(label_update_now(notice));
    let uri = xml_esc(&i18n::install::format_notice_uri(notice));
    let xml_str = format!(
        r#"<toast activationType="protocol" launch="{uri}"><visual><binding template="ToastGeneric"><text>{title}</text><text>{body}</text></binding></visual><actions><action content="{not_now}" activationType="system" arguments="dismiss"/><action content="{update_now}" activationType="protocol" arguments="{uri}"/></actions></toast>"#
    );
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let doc = XmlDocument::new().map_err(|e| e.to_string())?;
    doc.LoadXml(&HSTRING::from(xml_str)).map_err(|e| e.to_string())?;
    let toast = ToastNotification::CreateToastNotification(&doc).map_err(|e| e.to_string())?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID)).map_err(|e| e.to_string())?;
    if defer() {
        return Ok(false);
    }
    notifier.Show(&toast).map_err(|e| e.to_string())?;
    Ok(true)
}
