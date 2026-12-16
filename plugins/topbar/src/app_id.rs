//! Pure rules about Start menu AppIDs and search hits (no Windows calls), so they run on any host.

/// Whether an AppID or a path ends in ".exe" (any ASCII case).
///
/// The tail is taken with `str::get`, never by byte offset arithmetic: an AppID may end in a
/// multibyte character, and `&s[s.len() - 4..]` would split it and panic (#527).
pub fn is_executable(s: &str) -> bool {
    s.len() >= 4
        && s.get(s.len() - 4..)
            .is_some_and(|tail| tail.eq_ignore_ascii_case(".exe"))
}

#[cfg(test)]
mod tests {
    use super::is_executable;

    /// #527: a Start menu shortcut named 卸载百度网盘 has an 18-byte AppID; 18 - 4 = 14
    /// falls inside "网" (bytes 12..15), so slicing by bytes panics at startup.
    #[test]
    fn an_app_id_ending_in_a_multibyte_char_is_not_an_exe() {
        assert!(!is_executable("卸载百度网盘"));
    }

    #[test]
    fn exe_tails_are_found_in_any_ascii_case() {
        assert!(is_executable(r"C:\Windows\notepad.exe"));
        let calculator = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App.EXE";
        assert!(is_executable(calculator));
        assert!(is_executable("网.exe")); // a multibyte head, an ASCII tail: fine
        assert!(is_executable("a.exe"));
        assert!(!is_executable("app"));
        assert!(!is_executable("exe"));
        assert!(!is_executable(""));
    }
}
