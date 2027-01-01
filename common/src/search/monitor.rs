//! Where the search card opens (#5466): on the monitor with the mouse pointer, or always on the primary one. The choice is
//! read at every opening, so a change in the settings applies at the next one.
use crate::user_fs;
use std::path::{Path, PathBuf};

/// `%APPDATA%\WinRust\search-primary.txt`: when it exists, the card opens on the primary monitor.
fn marker() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("WinRust").join("search-primary.txt"))
}

/// True when the search card always opens on the primary monitor.
pub fn on_primary_monitor() -> bool {
    marker().is_some_and(|f| f.exists())
}

pub fn set_on_primary_monitor(on: bool) {
    if let Some(f) = marker() {
        mark(&f, on);
    }
}

fn mark(f: &Path, on: bool) {
    if !on {
        let _ = user_fs::remove_file(f);
        return;
    }
    if let Some(dir) = f.parent() {
        let _ = user_fs::create_dir_all(dir); // not there yet when this is the first setting kept in it
    }
    let _ = user_fs::write(f, "1");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_file_is_the_choice() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("winrust-search-primary-{}-{nanos}", std::process::id()));
        let f = dir.join("search-primary.txt");
        mark(&f, false); // nothing to remove: the pointer's monitor, as by default
        assert!(!dir.exists());
        for _ in 0..2 {
            mark(&f, true); // the folder is made as well
            assert!(f.exists());
        }
        mark(&f, false);
        assert!(!f.exists());
        std::fs::remove_dir(&dir).unwrap(); // only the empty folder is left
    }

    #[test]
    fn the_marker_is_in_the_folder_the_uninstaller_clears() {
        let f = marker().unwrap();
        assert_eq!(f.parent().unwrap().file_name().unwrap(), "WinRust");
    }
}
