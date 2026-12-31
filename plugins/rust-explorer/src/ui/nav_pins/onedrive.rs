//! OneDrive's registered local mount points, with the environment variables used as a fallback.
use std::{env, path::{Component, PathBuf, Prefix}};
use crate::pins;

const PROVIDER: &str = r"HKCU\Software\SyncEngines\Providers\OneDrive";

pub fn roots() -> Vec<PathBuf> {
    // Microsoft documents MountPoint under each sync-engine subkey; OneDrive registers
    // multiple business roots there and a Personal root. Read only mount paths, not identity data.
    let mut keys = winrust_common::reg::subkeys(PROVIDER);
    keys.sort();
    let registered = keys.iter()
        .filter_map(|key| winrust_common::reg::get_text(&format!(r"{PROVIDER}\{key}"), "MountPoint"))
        .map(PathBuf::from);
    let legacy = winrust_common::reg::get_text(PROVIDER, "MountPoint").map(PathBuf::from);
    let env = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .into_iter().filter_map(env::var_os).map(PathBuf::from);
    collect(registered.chain(legacy).chain(env))
}

fn collect(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut roots = Vec::<PathBuf>::new();
    for path in paths {
        // These are local folders; do not probe a UNC path or a device namespace from a stale registry entry.
        if !path.is_absolute() || !matches!(path.components().next(),
            Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))) { continue; }
        let Some(path) = pins::normalize(&path).filter(|p| p.is_dir()) else { continue };
        if !roots.iter().any(|p| pins::same_path(p, &path)) { roots.push(path); }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_existing_local_roots_and_ignores_duplicate_or_missing_paths() {
        let dir = env::temp_dir().join(format!("winrust-onedrive-roots-{}", std::process::id()));
        let a = dir.join("OneDrive");
        let b = dir.join("OneDrive - Example");
        let c = dir.join("OneDrive - 测试");
        for p in [&a, &b, &c] { std::fs::create_dir_all(p).unwrap(); }
        let alias = PathBuf::from(format!("{}\\", a.to_string_lossy().to_lowercase()));
        assert_eq!(collect([a.clone(), b.clone(), alias, c.clone(), dir.join("missing"), "relative".into()]),
            [a.clone(), b.clone(), c.clone()]);
        for p in [&a, &b, &c] { std::fs::remove_dir(p).unwrap(); }
        std::fs::remove_dir(dir).unwrap();
    }
}
