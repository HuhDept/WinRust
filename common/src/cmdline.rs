//! Parsing of a process command line, on its own so the rule can be unit-tested without Windows.

/// An explorer.exe started with no path: the one that runs as the shell. Folder windows (started with a path) and the COM host
/// (`/factory ... -Embedding`) are other explorer.exe processes and must stay. A shell Explorer may carry switches of its own,
/// such as `/LOADSAVEDWINDOWS` when Windows restores the folders that were open at logon (#512).
pub(crate) fn is_shell_cmdline(c: &str) -> bool {
    let s = c.trim().to_ascii_lowercase();
    let (exe, args) = match s.strip_prefix('"') {
        Some(rest) => match rest.split_once('"') {
            Some((exe, args)) => (exe, args),
            None => return false, // an opening quote with no closing one
        },
        None => s.split_once(char::is_whitespace).unwrap_or((s.as_str(), "")),
    };
    exe.ends_with("explorer.exe") && args.split_whitespace().all(|a| matches!(a, "/nouaccheck" | "/loadsavedwindows"))
}

#[cfg(test)]
mod tests {
    use super::is_shell_cmdline;

    #[test]
    fn only_a_shell_explorer_is_the_shell() {
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe"));
        assert!(is_shell_cmdline(r#""C:\Windows\explorer.exe""#));
        assert!(is_shell_cmdline(r#""C:\Windows\EXPLORER.EXE" /NoUACCheck "#));
        assert!(is_shell_cmdline(r#""C:\Windows\explorer.exe" /LOADSAVEDWINDOWS"#));
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe /LOADSAVEDWINDOWS"));
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe /LOADSAVEDWINDOWS /NoUACCheck"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe C:\Users"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /factory,{5BD95610-9434-43C2-886C-57852CC8A120} -Embedding"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe ms-settings:"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /e,C:\Users"));
    }
}
