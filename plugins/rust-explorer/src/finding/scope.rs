use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SearchScope {
    Folder,
    Drive,
    All,
}

/// Drive letter (`'C'`, `'D'`, ...) of a local disk path, if it has one.
pub(crate) fn drive_of(dir: &Path) -> Option<char> {
    use std::path::{Component, Prefix};
    match dir.components().next()? {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(b) | Prefix::VerbatimDisk(b) => Some((b as char).to_ascii_uppercase()),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn is_drive_root(dir: &Path) -> bool {
    drive_of(dir).is_some() && dir.parent().is_none()
}

/// Resolves the active scope for `dir`: This PC can only search all drives, a drive root promotes
/// `Folder` to `Drive`, and paths without a drive letter fall back from `Drive` to `Folder`.
pub(crate) fn effective_scope(preferred: SearchScope, dir: &Path) -> SearchScope {
    if no_folder(dir) { return SearchScope::All; }
    match preferred {
        SearchScope::Folder if is_drive_root(dir) => SearchScope::Drive,
        SearchScope::Drive if drive_of(dir).is_none() => SearchScope::Folder,
        other => other,
    }
}

/// Cycles to the next usable scope for `dir`.
pub(crate) fn next_scope(current: SearchScope, dir: &Path) -> SearchScope {
    if no_folder(dir) { return SearchScope::All; }
    if is_drive_root(dir) {
        return match current {
            SearchScope::Drive => SearchScope::All,
            _ => SearchScope::Drive,
        };
    }
    if drive_of(dir).is_none() {
        return match current {
            SearchScope::Folder => SearchScope::All,
            _ => SearchScope::Folder,
        };
    }
    match current {
        SearchScope::Folder => SearchScope::Drive,
        SearchScope::Drive => SearchScope::All,
        SearchScope::All => SearchScope::Folder,
    }
}

pub(crate) fn search_hint(scope: SearchScope, dir: &Path) -> String {
    match effective_scope(scope, dir) {
        SearchScope::Folder => {
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.is_empty() {
                tr!("rust_explorer.search_in_this_folder").into()
            } else {
                trf!("rust_explorer.search_in", name)
            }
        }
        SearchScope::Drive => match drive_of(dir) {
            Some(d) => trf!("rust_explorer.search_on", d),
            None => tr!("rust_explorer.search_on_this_drive").into(),
        },
        SearchScope::All => tr!("rust_explorer.search_files_on_every_drive").into(),
    }
}

pub(crate) fn scope_chip_label(scope: SearchScope, dir: &Path) -> String {
    match effective_scope(scope, dir) {
        SearchScope::Folder => tr!("rust_explorer.this_folder").into(),
        SearchScope::Drive => match drive_of(dir) {
            Some(d) => trf!("rust_explorer.drive", d),
            None => tr!("rust_explorer.this_drive").into(),
        },
        SearchScope::All => tr!("rust_explorer.all_drives").into(),
    }
}

/// True for a path inside any drive's Recycle Bin (`$Recycle.Bin\<SID>\$R…`): deleted files are never search hits.
pub(super) fn in_recycle_bin(path: &str) -> bool {
    path.split(['\\', '/']).any(|c| c.eq_ignore_ascii_case("$Recycle.Bin"))
}
