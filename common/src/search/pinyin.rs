//! The pinyin search option, shared by the search card (which shows the switch) and the search
//! service (which reads it when it builds its index).
//!
//! The setting lives in `%ProgramData%\WinRust\search-pinyin.txt`: `on` means a Han character's
//! name is also found by its pinyin ("gaojing" finds 告警规则.md). ProgramData and not APPDATA:
//! the service runs as SYSTEM, whose APPDATA is its own profile — a setting there could never be
//! changed by the user.
//!
//! Off by default. The service reads the file when it starts; a service that starts with the
//! other setting than its index rescans, so a switch takes effect at once (the switch asks for
//! administrator rights to restart the tasks).

use std::path::PathBuf;

/// The setting's file.
pub fn file() -> Option<PathBuf> {
    std::env::var_os("ProgramData").map(|p| PathBuf::from(p).join(r"WinRust\search-pinyin.txt"))
}

/// The setting's spelling: `on`, `1` or `true` (any case, trimmed) mean on; anything else is off.
pub fn parse(text: &str) -> bool {
    let t = text.trim();
    t.eq_ignore_ascii_case("on") || t.eq_ignore_ascii_case("1") || t.eq_ignore_ascii_case("true")
}

/// Is the option on now? (The file is read every time: it is one small file, and the user may
/// have changed it in another program.)
pub fn on() -> bool {
    file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|t| parse(&t))
}

/// Writes the option. Err when the file cannot be written (no rights on ProgramData).
pub fn set(on: bool) -> Result<(), String> {
    let f = file().ok_or("no ProgramData")?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    }
    std::fs::write(&f, if on { "on" } else { "off" }).map_err(|e| format!("cannot write {}: {e}", f.display()))
}

/// The search tasks, by name prefix: `rs-search-C`, `rs-search-D`, ... (the switch and `rs --pinyin`
/// restart them, so a changed option takes effect at once).
pub const TASK_PREFIX: &str = "rs-search-";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spelling_is_read_as_on_or_off() {
        assert!(parse("on"));
        assert!(parse(" ON \n"));
        assert!(parse("1"));
        assert!(parse("True"));
        assert!(!parse("off"));
        assert!(!parse(""));
        assert!(!parse("yes"));
    }

    #[test]
    fn the_file_is_in_programdata() {
        // the service runs as SYSTEM: its APPDATA is its own profile, so the setting cannot live there
        let f = file().expect("ProgramData");
        assert!(f.to_string_lossy().contains("ProgramData"));
        assert!(f.to_string_lossy().ends_with(r"WinRust\search-pinyin.txt"));
    }
}
