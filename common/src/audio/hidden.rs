//! The sound devices left out of the bar's lists: their Windows endpoint IDs, one per line of `FILE` in `%APPDATA%`.
//! Both the bar and WinRust Settings write it.

pub const FILE: &str = "topbar-hidden-sound-devices.txt";

pub fn parse(text: &str) -> Vec<String> {
    text.trim_start_matches('\u{FEFF}').lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

pub fn has(ids: &[String], id: &str) -> bool {
    ids.iter().any(|i| i.eq_ignore_ascii_case(id))
}

pub fn set(ids: &mut Vec<String>, id: &str, hide: bool) {
    ids.retain(|i| !i.eq_ignore_ascii_case(id));
    if hide { ids.push(id.into()); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_kept_once_and_any_case_finds_them() {
        let mut ids = parse("\u{FEFF}{0.0.0}.{AB}\r\n\r\n  {0.0.1}.{cd}  \n");
        assert_eq!(ids, ["{0.0.0}.{AB}", "{0.0.1}.{cd}"]);
        set(&mut ids, "{0.0.0}.{ab}", true);
        assert_eq!(ids, ["{0.0.1}.{cd}", "{0.0.0}.{ab}"]);
        assert!(has(&ids, "{0.0.1}.{CD}"));
        set(&mut ids, "{0.0.1}.{CD}", false);
        assert_eq!(ids, ["{0.0.0}.{ab}"]);
        assert!(parse("").is_empty());
    }
}
