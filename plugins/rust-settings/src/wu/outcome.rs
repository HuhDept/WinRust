//! What became of each update of the last install, and why one failed.
use windows::{
    Win32::{Foundation::E_ACCESSDENIED, System::UpdateAgent::*},
    core::HRESULT,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Installed,
    Restart, // installed, but only a restart finishes it
    NotDownloaded(HRESULT),
    Failed(HRESULT),
}

impl Outcome {
    pub fn installed(self) -> bool {
        matches!(self, Outcome::Installed | Outcome::Restart)
    }

    /// The outcome in a word or two.
    pub fn text(self) -> &'static str {
        match self {
            Outcome::Installed => tr!("rust_settings.installed_2"),
            Outcome::Restart => tr!("rust_settings.restart_to_finish"),
            Outcome::NotDownloaded(_) => tr!("rust_settings.not_downloaded"),
            Outcome::Failed(_) => tr!("rust_settings.not_installed_3"),
        }
    }

    /// Why it failed; empty when it did not.
    pub fn why(self) -> String {
        match self {
            Outcome::Installed | Outcome::Restart => String::new(),
            Outcome::NotDownloaded(code) | Outcome::Failed(code) => reason(code),
        }
    }
}

/// An error of Windows Update in words, with its code to look up. Windows itself has no text for most of these codes.
pub fn reason(code: HRESULT) -> String {
    let words = match code {
        E_ACCESSDENIED | WU_E_PER_MACHINE_UPDATE_ACCESS_DENIED => tr!("rust_settings.administrator_rights_are_needed").into(),
        WU_E_INSTALL_NOT_ALLOWED | WU_E_OPERATIONINPROGRESS => tr!("rust_settings.another_installation_is_running_or_windo").into(),
        WU_E_UH_INSTALLERFAILURE => tr!("rust_settings.the_update_s_own_installer_failed").into(),
        WU_E_NO_CONNECTION | WU_E_PT_WINHTTP_NAME_NOT_RESOLVED => tr!("rust_settings.no_internet_connection").into(),
        // not a failure code: its text would read "The operation completed successfully"
        c if c.is_ok() => tr!("rust_settings.windows_gave_no_reason").into(),
        c => c.message().trim().to_string(),
    };
    let code = format!("0x{:08X}", code.0);
    if words.is_empty() { code } else { format!("{words} ({code})") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_shows_its_code_and_the_known_ones_words() {
        for code in [WU_E_INSTALL_NOT_ALLOWED, WU_E_UH_INSTALLERFAILURE, WU_E_NO_CONNECTION, WU_E_PER_MACHINE_UPDATE_ACCESS_DENIED, E_ACCESSDENIED, HRESULT(0)] {
            let (text, hex) = (reason(code), format!("(0x{:08X})", code.0));
            assert!(text.ends_with(&hex) && text.len() > hex.len() + 1, "{text}");
        }
        assert!(reason(HRESULT(0x8024_FFFF_u32 as i32)).contains("0x8024FFFF"), "one without any text");
    }

    #[test]
    fn only_a_failure_has_a_reason() {
        for (o, ok) in [(Outcome::Installed, true), (Outcome::Restart, true), (Outcome::NotDownloaded(WU_E_NO_CONNECTION), false), (Outcome::Failed(HRESULT(0)), false)] {
            assert_eq!((o.installed(), o.why().is_empty()), (ok, ok), "{o:?}");
        }
    }
}
