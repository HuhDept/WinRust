//! Shared localized themed dialog specs for Developer Updates (Settings + standalone Updater).
use crate::dialog::{BTN_CANCEL, BTN_PRIMARY, BTN_SECONDARY, ButtonLayout, DialogButton, DialogSpec, Tone};
use crate::{t, tf};

pub fn enable_dev_spec() -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: t!("Включить сборки разработчика?", "Enable developer builds?", tw: "啟用開發者建置？").into(),
        body: t!(
            "Сборки разработчика содержат последние изменения из ветки main до официального выпуска.",
            "Developer builds include the latest changes from the main branch before an official release.",
            tw: "開發者建置包含 main 分支於正式版發行前的最新變更。"
        ).into(),
        bullets: vec![
            t!("Сборки могут быть нестабильными или содержать регрессии.", "Builds may be unstable or contain regressions.", tw: "建置可能不穩定或出現退化問題。").into(),
            t!("Артефакты не имеют подписи издателя Stable (Ed25519).", "Artifacts lack Stable publisher-signature verification (Ed25519).", tw: "產物沒有穩定版的發行者簽章驗證 (Ed25519)。").into(),
            t!("Для загрузки требуются Git for Windows, GCM и вход в GitHub.", "Downloading requires Git for Windows, Git Credential Manager (GCM), and GitHub sign-in.", tw: "下載需要 Git for Windows、Git Credential Manager (GCM) 與 GitHub 登入。").into(),
        ],
        icon: "\u{E7BA}",
        icon_tone: Tone::Warn,
        layout: ButtonLayout::Row,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::new(BTN_PRIMARY, t!("Включить сборки разработчика", "Enable developer builds", tw: "啟用開發者建置"), Some(Tone::Warn)),
            DialogButton::new(BTN_CANCEL, t!("Отмена", "Cancel", tw: "取消"), None),
        ],
    }
}

pub fn stable_restore_spec(stable_ver: &str) -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: t!("Вернуться на канал Stable?", "Switch back to Stable?", tw: "切換回穩定版頻道？").into(),
        body: t!(
            "Сейчас установлена сборка разработчика. Выберите, как вернуться к выпускам Stable:",
            "A developer build is currently installed. Choose how you want to return to Stable releases:",
            tw: "目前已安裝開發者建置。請選擇要如何返回穩定版發行："
        ).into(),
        bullets: Vec::new(),
        icon: "\u{E72C}",
        icon_tone: Tone::Accent,
        layout: ButtonLayout::Stacked,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::with_subtitle(
                BTN_PRIMARY,
                tf!("Установить последний Stable ({stable_ver}) сейчас", "Install latest Stable ({stable_ver}) now", tw: "立即安裝最新穩定版 ({stable_ver})"),
                t!("Проверка подписи издателя WinRust (Ed25519)", "Verified with WinRust publisher signature (Ed25519)", tw: "驗證 WinRust 發行者簽章 (Ed25519)"),
                Some(Tone::Accent),
            ),
            DialogButton::with_subtitle(
                BTN_SECONDARY,
                t!("Оставить текущую сборку до следующего Stable", "Keep current build until the next Stable release", tw: "保留目前建置直到下一個穩定版發行"),
                t!("Останавливает проверки dev-сборок до выхода новой версии Stable", "Pauses developer checks until a newer Stable version ships", tw: "暫停開發者建置檢查，直到有更新的穩定版發行"),
                None,
            ),
            DialogButton::with_subtitle(
                BTN_CANCEL,
                t!("Отмена", "Cancel", tw: "取消"),
                t!("Остаться на канале сборок разработчика", "Stay on the developer builds channel", tw: "維持在開發者建置頻道"),
                None,
            ),
        ],
    }
}

pub fn gcm_signin_spec() -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: t!("Войти в GitHub?", "Sign in to GitHub?", tw: "要登入 GitHub 嗎？").into(),
        body: t!(
            "Git Credential Manager должен открыть браузер, чтобы скачать эту сборку разработчика с GitHub Actions.",
            "Git Credential Manager needs browser sign-in to download this developer build from GitHub Actions.",
            tw: "Git Credential Manager 需要透過瀏覽器登入，才能從 GitHub Actions 下載此開發者建置。"
        ).into(),
        bullets: vec![
            t!("Учётные данные остаются в GCM и не сохраняются в WinRust.", "Your credentials stay in Git Credential Manager and are never saved by WinRust.", tw: "您的憑證只會留在 Git Credential Manager 中，WinRust 不會儲存。").into(),
            t!("Можно отменить в любой момент без изменения текущей сборки.", "Canceling leaves your current installation and channel unchanged.", tw: "隨時都可以取消，不會變更目前的安裝與頻道設定。").into(),
        ],
        icon: "\u{E72E}",
        icon_tone: Tone::Accent,
        layout: ButtonLayout::Row,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::new(BTN_PRIMARY, t!("Войти через браузер", "Sign in with browser", tw: "透過瀏覽器登入"), Some(Tone::Accent)),
            DialogButton::new(BTN_CANCEL, t!("Отмена", "Cancel", tw: "取消"), None),
        ],
    }
}

pub fn gcm_missing_spec(git_missing: bool) -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: if git_missing {
            t!("Требуется Git for Windows", "Git for Windows required", tw: "需要 Git for Windows").into()
        } else {
            t!("Требуется Git Credential Manager", "Git Credential Manager required", tw: "需要 Git Credential Manager").into()
        },
        body: t!(
            "Для загрузки сборок разработчика с GitHub Actions требуются Git for Windows и Git Credential Manager (GCM).",
            "Downloading developer builds from GitHub Actions requires Git for Windows with Git Credential Manager (GCM) configured.",
            tw: "從 GitHub Actions 下載開發者建置需要安裝 Git for Windows 並設定 Git Credential Manager (GCM)。"
        ).into(),
        bullets: vec![
            t!("Установите Git for Windows и оставьте включённым компонент Git Credential Manager.", "Install Git for Windows and keep Git Credential Manager enabled during setup.", tw: "安裝 Git for Windows，並於安裝過程中保留啟用 Git Credential Manager。").into(),
            t!("После установки повторите загрузку сборки разработчика.", "After installation completes, retry downloading this developer build.", tw: "安裝完成後，請重試下載此開發者建置。").into(),
        ],
        icon: "\u{E896}",
        icon_tone: Tone::Warn,
        layout: ButtonLayout::Row,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::new(BTN_PRIMARY, t!("Скачать Git for Windows", "Download Git for Windows", tw: "下載 Git for Windows"), Some(Tone::Accent)),
            DialogButton::new(BTN_CANCEL, t!("Закрыть", "Close", tw: "關閉"), None),
        ],
    }
}
