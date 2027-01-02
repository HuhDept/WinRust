//! The program that the Start button and the Win key open instead of WinRust's Start (#1737): a command line in
//! `%APPDATA%\topbar-start-program.txt`, `"C:\Program Files\Open-Shell\StartMenu.exe" -toggle`. Chosen in Bar settings and
//! in WinRust Settings, opened by topbar. No file: our own Start.

pub const FILE: &str = "topbar-start-program.txt";

/// The program and its arguments of a command line; a program without quotes is the whole line.
pub fn parse(line: &str) -> Option<(String, String)> {
    let line = line.trim_start_matches('\u{FEFF}').lines().next()?.trim();
    let (exe, args) = match line.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?,
        None => (line, ""),
    };
    (!exe.trim().is_empty()).then(|| (exe.trim().to_string(), args.trim().to_string()))
}

/// The command line for the picked `exe`. Open-Shell's StartMenu.exe only shows its menu when it is told to.
pub fn line_for(exe: &str) -> String {
    let open_shell = exe.rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case("StartMenu.exe"));
    format!("\"{exe}\"{}", if open_shell { " -toggle" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_gives_the_program_and_its_arguments() {
        let is = |line: &str, exe: &str, args: &str| assert_eq!(parse(line), Some((exe.to_string(), args.to_string())), "{line}");
        is("\"C:\\Program Files\\Open-Shell\\StartMenu.exe\" -toggle\r\n", r"C:\Program Files\Open-Shell\StartMenu.exe", "-toggle");
        is(r"C:\My Tools\menu.exe", r"C:\My Tools\menu.exe", "");
        is("\u{FEFF}\"C:\\a.exe\"", r"C:\a.exe", "");
        for none in ["", "  \r\n", "\"\"", "\"C:\\a.exe"] {
            assert_eq!(parse(none), None, "{none:?}");
        }
    }

    #[test]
    fn a_picked_program_is_read_back_and_open_shell_gets_its_toggle() {
        assert_eq!(parse(&line_for(r"C:\My Tools\menu.exe")), Some((r"C:\My Tools\menu.exe".into(), String::new())));
        assert_eq!(parse(&line_for(r"C:\Program Files\Open-Shell\startmenu.EXE")).unwrap().1, "-toggle");
        assert_eq!(parse(&line_for(r"C:\MyStartMenu.exe")).unwrap().1, "");
    }
}
