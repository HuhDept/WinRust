//! Executable paths shared by component restarts and taskbar identity after an update.
use std::path::PathBuf;

// Lower-case paths relative to Program Files. Keep restart order within each component.
const COMPONENT_EXES: &[(&str, &[&str])] = &[
    ("topbar", &[r"topbar\topbar.exe", r"topbar\reshell.exe", r"topbar\oxid-settings.exe", r"topbar\rusty-lyrics.exe"]),
    ("rust-explorer", &[r"rust-explorer\rs-shell.exe", r"rust-explorer\rust-explorer.exe"]),
    ("rust-explorer-app", &[r"winrust-files\rs-files.exe"]),
    ("winrust-shot", &[r"winrust-shot\rs-shot.exe"]),
    ("rust-search", &[r"rs-search\rs-launcher.exe", r"rs-search\rs.exe"]),
    ("rtaskmgr-win32", &[r"rtaskmgr\rtaskmgr-win32.exe"]),
    ("rust-settings", &[r"rust-settings\rust-settings.exe", r"rust-settings\rs-wallpaper.exe"]),
    ("voice-input", &[r"voice-input\voice-input.exe"]),
    ("rust-shortcuts", &[r"rust-shortcuts\rust-shortcuts.exe"]),
    ("mod-store", &[r"mod-store\mod-store.exe"]),
    ("photoview", &[r"photoview\photoview.exe"]),
    ("wiztree", &[r"winrust-disk\wiztree.exe"]),
    ("wintools", &[r"wintools\wintools.exe"]),
    ("debloat", &[r"debloat\debloat.exe"]),
    ("purge", &[r"purge\purge.exe"]),
];

/// Returns the executable paths belonging to a component id under `%ProgramFiles%`.
pub fn component_exe_paths(id: &str) -> Vec<PathBuf> {
    let pf = PathBuf::from(crate::launch::program_files_dir());
    let Some((_, paths)) = COMPONENT_EXES.iter().find(|(key, _)| *key == id) else { return vec![] };
    paths.iter().map(|p| pf.join(p)).collect()
}

/// Original path of a running image renamed by src/update/swap.rs. Input is a lower-case process path.
/// Only the updater's bare .old or unpadded positive u64 suffix belongs to the installed executable.
pub fn update_target_for_backup(image: &str) -> Option<&str> {
    let (target, suffix) = image.rsplit_once(".old")?;
    if !suffix.is_empty() && (suffix.starts_with(['0', '+']) || suffix.parse::<u64>().is_err()) {
        return None;
    }
    let pf = crate::launch::program_files_dir().to_lowercase();
    let rel = target.strip_prefix(&pf)?.strip_prefix('\\')?;
    // The installer and task manager helpers also receive updates but have no separate restart action.
    let helper = matches!(rel, r"winrust\winrust.exe" | r"winrust\winrust-dev-dl.exe" | r"rtaskmgr\rs-du.exe" | r"rtaskmgr\debloat.exe");
    (helper || COMPONENT_EXES.iter().any(|(_, paths)| paths.contains(&rel))).then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_updater_backup_names_of_known_install_paths_resolve() {
        let pf = crate::launch::program_files_dir().to_lowercase();
        let target = format!(r"{pf}\rust-explorer\rust-explorer.exe");
        for suffix in [".old", ".old1", ".old1798575847"] {
            assert_eq!(update_target_for_backup(&format!("{target}{suffix}")), Some(target.as_str()));
        }
        for suffix in ["", ".new", ".older", ".old.notes", ".old0", ".old01", ".old+1", ".old-1", ".old18446744073709551616"] {
            assert_eq!(update_target_for_backup(&format!("{target}{suffix}")), None, "{suffix}");
        }
        for other in [r"wiztree\wiztree.exe.old", r"rust-explorer\other.exe.old", r"other\rust-explorer.exe.old"] {
            assert_eq!(update_target_for_backup(&format!(r"{pf}\{other}")), None);
        }
        assert_eq!(update_target_for_backup(&format!(r"{pf}2\rust-explorer\rust-explorer.exe.old")), None);
    }

    #[test]
    fn voice_input_is_a_known_update_target() {
        let pf = PathBuf::from(crate::launch::program_files_dir());
        let path = pf.join(r"voice-input\voice-input.exe");
        assert_eq!(component_exe_paths("voice-input"), vec![path.clone()]);
        let lower = path.to_string_lossy().to_lowercase();
        assert_eq!(update_target_for_backup(&format!("{lower}.old")), Some(lower.as_str()));
    }

    #[test]
    fn rust_settings_component_tracks_wallpaper_player() {
        let pf = PathBuf::from(crate::launch::program_files_dir());
        assert_eq!(
            component_exe_paths("rust-settings"),
            vec![pf.join(r"rust-settings\rust-settings.exe"), pf.join(r"rust-settings\rs-wallpaper.exe")]
        );
    }
}
