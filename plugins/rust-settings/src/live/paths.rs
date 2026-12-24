//! One spelling of a path for comparisons (#2062). `std::fs::canonicalize` answers `\\?\C:\…` and
//! `\\?\UNC\server\share\…`, Wallpaper Engine writes plain forward-slash paths and Windows keeps any case: all of them
//! can name the same file.

/// A path made comparable: `/` as `\`, no `\\?\` or `\\?\UNC\` prefix, no trailing `\`, lower case.
pub(super) fn path_key(p: &str) -> String {
    let p = p.replace('/', r"\");
    let p = match p.get(..4) {
        Some(head) if head.eq_ignore_ascii_case(r"\\?\") => {
            let rest = &p[4..];
            match rest.get(..4) {
                Some(unc) if unc.eq_ignore_ascii_case(r"UNC\") => format!(r"\\{}", &rest[4..]),
                _ => rest.to_string(),
            }
        }
        _ => p,
    };
    p.trim_end_matches('\\').to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::path_key;

    #[test]
    fn extended_prefixes_separators_and_case_name_the_same_path() {
        let plain = r"C:\Users\a\Videos\WinRust Wallpapers\Rain.mp4";
        assert_eq!(path_key(r"\\?\C:\Users\a\Videos\WinRust Wallpapers\Rain.mp4"), path_key(plain), "canonicalize's prefix");
        assert_eq!(path_key(plain), r"c:\users\a\videos\winrust wallpapers\rain.mp4");
        assert_eq!(path_key(r"C:/Users/a/Videos/WinRust Wallpapers/Rain.mp4"), path_key(plain), "forward slashes");
        assert_eq!(path_key(r"C:\Users\a\Videos\WinRust Wallpapers\Rain.mp4\"), path_key(plain), "a trailing separator");
        assert_eq!(path_key(r"\\?\UNC\server\share\WinRust Wallpapers\Rain.mp4"), r"\\server\share\winrust wallpapers\rain.mp4", "a canonical UNC path");
        assert_eq!(path_key(r"\\?\UNC\Server\Share\Rain.mp4"), path_key("//server/share/Rain.mp4"), "UNC in any case and slashes");
        assert_eq!(path_key(r"\\?\unc\server\share\Rain.mp4"), r"\\server\share\rain.mp4", "the prefix in lower case");
    }

    #[test]
    fn a_different_path_stays_different() {
        let canon = r"\\?\C:\Users\a\Videos\WinRust Wallpapers\Rain.mp4";
        assert_ne!(path_key(canon), path_key(r"C:\Users\a\Videos\WinRust Wallpapers\Rain (2).mp4"), "another file");
        assert_ne!(path_key(canon), path_key(r"D:\Users\a\Videos\WinRust Wallpapers\Rain.mp4"), "another drive");
        assert_ne!(path_key(r"\\?\UNC\server\share\Rain.mp4"), path_key(r"\\server\other\Rain.mp4"), "another share");
        assert_ne!(path_key(r"\\?\UNC\server\share\Rain.mp4"), path_key(r"\\server\share\Sea.mp4"), "another file on the share");
        assert_ne!(path_key(r"\\?\C:\Rain.mp4"), path_key(r"\\server\share\Rain.mp4"), "a drive is not a share");
    }
}
