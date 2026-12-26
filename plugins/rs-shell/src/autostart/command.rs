use std::path::Path;
use winrust_common::launch::system_program;

/// Expands `%VAR%` references present in the environment; unknown names are left untouched.
pub(crate) fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        let after = &rest[a + 1..];
        let Some(b) = after.find('%') else { break; };
        let name = &after[..b];
        if let Some(val) = (!name.is_empty()).then(|| std::env::var(name).ok()).flatten() {
            out.push_str(&rest[..a]);
            out.push_str(&val);
        } else {
            out.push_str(&rest[..a + b + 2]);
        }
        rest = &after[b + 1..];
    }
    out.push_str(rest);
    out
}

pub(crate) fn find_in_path(exe_name: &str) -> Option<String> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(exe_name))
            .find(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned())
    })
}

pub(crate) fn exe_exists(p: &str) -> bool {
    if p.contains(['\\', '/', ':']) { Path::new(p).is_file() } else { find_in_path(p).is_some() }
}

pub(crate) fn first_arg(line: &str) -> (&str, &str) {
    if let Some(rest) = line.strip_prefix('"') {
        return rest.split_once('"').map_or(("", ""), |(a, b)| (a.trim(), b.trim()));
    }
    line.split_once(char::is_whitespace).map_or((line, ""), |(a, b)| (a, b.trim()))
}

fn file_command(path: &str) -> bool {
    !path.contains(':') || (!path.contains("://") && matches!(Path::new(path).components().next(), Some(std::path::Component::Prefix(_))))
}

fn extension(path: &str) -> String {
    Path::new(path).extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

fn script(path: &str) -> bool {
    matches!(extension(path).as_str(), "bat" | "cmd" | "vbs" | "vbe" | "js" | "jse" | "wsf" | "hta")
}

fn shell_target(path: &str) -> bool {
    matches!(extension(path).as_str(), "ps1" | "msc" | "msi" | "lnk" | "reg" | "inf")
}

fn possible_path_tail(args: &str) -> bool {
    !args.starts_with(['-', '/', '"']) && !Path::new(first_arg(args).0).has_root()
}

fn mapped_drive(letter: u8) -> bool {
    const DRIVE_REMOTE: u32 = 4;
    let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
}

fn remote(path: &str, mapped: impl FnOnce(u8) -> bool) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(p)) = Path::new(path).components().next() else { return false };
    match p.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => mapped(letter),
        _ => false,
    }
}

pub(super) fn host(path: &str) -> bool {
    let Some(name) = Path::new(path).file_name() else { return false };
    let name = name.to_string_lossy().to_ascii_lowercase();
    matches!(name.strip_suffix(".exe").unwrap_or(&name), "cmd" | "powershell" | "pwsh" | "wscript" | "cscript" | "mshta")
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Exe(String, String),
    Script(String),
    Other,
}

pub(crate) fn start_args(line: &str) -> String {
    format!(r#"/d /c start "" {line}"#)
}

fn script_command(path: &str, raw: &str, args: &str) -> Target {
    // Let cmd expand the original variables once. START uses /K for batch files, leaving a prompt open.
    let line = format!(r#""{raw}" {args}"#);
    let line = line.trim_end();
    let low = path.to_ascii_lowercase();
    if low.ends_with(".cmd") || low.ends_with(".bat") {
        Target::Script(format!(r#"/d /s /c "{line}""#))
    } else {
        Target::Script(start_args(line))
    }
}

/// An unquoted path can start with a host name (C:\PowerShell Tools\Agent.exe)
/// or end with one (C:\Program Files\PowerShell\7\pwsh). Prefer a runnable file over a shorter document name.
fn unquoted_target(line: &str) -> Option<Target> {
    let ends = line.match_indices(char::is_whitespace).map(|(i, _)| i).chain([line.len()]);
    let mut other = None;
    for end in ends {
        let raw = &line[..end];
        let path = expand_env(raw);
        if path.contains('"') { break; }
        if path.to_ascii_lowercase().ends_with(".exe") {
            // A shorter document prefix must not hide a missing executable from RunOnce.
            if (other.is_some() && path.contains(['\\', '/'])) || Path::new(&path).is_file() {
                return Some(Target::Exe(path, expand_env(line[end..].trim())));
            }
        } else if host(&path) && path.contains(['\\', '/', ':']) {
            let exe = format!("{path}.exe");
            if Path::new(&exe).is_file() { return Some(Target::Exe(exe, expand_env(line[end..].trim()))); }
        } else {
            if !Path::new(&path).is_file() { continue; }
            let args = line[end..].trim();
            if script(&path) { return Some(script_command(&path, raw, args)); }
            if shell_target(&path) { return Some(Target::Other); }
            other = Some(Target::Other);
        }
    }
    other
}

// An unquoted variable may contain the whole command. Feed paths with spaces back through the normal scanner.
fn variable_command(expanded: &str, args: &str) -> Option<String> {
    let expanded = expanded.trim();
    let (name, switches) = first_arg(expanded);
    if !expanded.starts_with('"') {
        if switches.is_empty() || !file_command(name) || (!remote(expanded, mapped_drive) && Path::new(expanded).is_file()) { return None; }
        if host(expanded) && !host(name) && !script(name) && split_explicit_exe(expanded).is_none_or(|(_, tail)| tail.is_empty()) {
            return None;
        }
    }
    Some(format!("{expanded} {args}"))
}

/// Hosts and scripts can name executables in their arguments. Only the command itself counts.
pub(crate) fn parse(cmd: &str) -> Target {
    parse_with(cmd, system_program, find_in_path, expand_env)
}

fn parse_with(cmd: &str, system: impl FnOnce(&str) -> String, lookup: impl Fn(&str) -> Option<String>,
    expand_first: impl FnOnce(&str) -> String) -> Target {
    let mut cmd = cmd.trim();
    let (mut raw, mut args) = first_arg(cmd);
    let mut first = expand_first(raw); // %ProgramFiles% can introduce spaces inside the host path
    let line;
    if raw.starts_with('%') && raw.ends_with('%') && !cmd.starts_with('"') {
        if let Some(expanded) = variable_command(&first, args) {
            line = expanded;
            cmd = line.trim_end();
            (raw, args) = first_arg(cmd);
            first = raw.to_owned();
        }
    }
    if !file_command(&first) { return Target::Other; }
    let is_script = script(&first);
    let is_shell_target = !is_script && shell_target(&first);
    // A metadata query on an offline share can block every later RunOnce entry.
    if (is_script || is_shell_target) && remote(&first, mapped_drive) {
        return if is_script { script_command(&first, raw, args) } else { Target::Other };
    }
    let host_exe = host(&first).then(|| {
        let exe = if first.to_ascii_lowercase().ends_with(".exe") { first.clone() } else { format!("{first}.exe") };
        if first.contains(['\\', '/', ':']) { return exe; }
        let path = system(&exe);
        if Path::new(&path).is_file() { path } else { lookup(&exe).unwrap_or(path) }
    });
    let host_found = host_exe.as_ref().is_some_and(|p| Path::new(p).is_file());
    let local = if is_script || (host_exe.is_some() && !host_found) { Path::new(&first).metadata().ok() } else { None };
    let is_dir = local.as_ref().is_some_and(|m| m.is_dir());
    if !cmd.starts_with('"') && !args.is_empty() && !first.to_ascii_lowercase().ends_with(".exe") && !host_found {
        let mut full = unquoted_target(cmd);
        // A directory cannot take switches. Even "PowerShell - Setup.exe" may be a missing executable.
        let prefix = is_script || (host_exe.is_some() && first.contains(['\\', '/']));
        if full.is_none() && (is_dir || (prefix && possible_path_tail(args))) {
            if let Some((exe, args)) = split_explicit_exe(cmd) {
                full = Some(Target::Exe(exe, args));
            }
        }
        if let Some(full) = full {
            // Only a competing target can make a PATH search change the result.
            if is_script && local.is_none() && !first.contains(['\\', '/', ':']) && lookup(&first).is_some() {
                return script_command(&first, raw, args);
            }
            return full;
        }
    }
    if is_dir { return Target::Other; }
    if is_script { return script_command(&first, raw, args); }
    if let Some(exe) = host_exe {
        return Target::Exe(exe, expand_env(args));
    }
    if is_shell_target { return Target::Other; }
    split_explicit_exe(cmd).map_or(Target::Other, |(exe, args)| Target::Exe(exe, args))
}

pub(crate) fn split_exe_command(cmd: &str) -> Option<(String, String)> {
    match parse(cmd) {
        Target::Exe(exe, args) => Some((exe, args)),
        _ => None,
    }
}

fn split_explicit_exe(cmd: &str) -> Option<(String, String)> {
    if cmd.starts_with('"') {
        let (raw, args) = first_arg(cmd);
        let exe = expand_env(raw);
        return exe.to_ascii_lowercase().ends_with(".exe").then(|| (exe, expand_env(args)));
    }
    let expanded = expand_env(cmd);
    let low = expanded.to_ascii_lowercase();
    let mut from = 0;
    while let Some(rel) = low[from..].find(".exe") {
        let end = from + rel + 4;
        let exe = &expanded[..end];
        let tail = &expanded[end..];
        let valid_tail = tail.is_empty() || tail.starts_with(|ch: char| ch.is_ascii_whitespace());
        let valid_exe = !exe.contains('"') && (exe.contains(['\\', '/']) || !exe.chars().any(char::is_whitespace));
        if valid_tail && valid_exe {
            return Some((exe.to_string(), tail.trim().to_string()));
        }
        from = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_keep_executable_arguments_and_expand_the_environment() {
        let (exe, args) = split_exe_command(r#"cmd /c mkdir "%TEMP%\wr-ran""#).unwrap();
        assert_eq!(exe, system_program("cmd"));
        assert!(exe_exists(&exe));
        assert_eq!(args, format!(r#"/c mkdir "{}\wr-ran""#, std::env::var("TEMP").unwrap()));
        for name in ["cmd", "PoWeRsHeLl", "pwsh", "wscript", "CSCRIPT", "mshta"] {
            for token in [name.to_owned(), format!(r#""{name}.EXE""#)] {
                let (exe, args) = split_exe_command(&format!(r"{token} /c C:\tools\sync.exe")).unwrap();
                assert!(exe.to_ascii_lowercase().ends_with(&format!("{}.exe", name.to_ascii_lowercase())));
                assert_eq!(args, r"/c C:\tools\sync.exe");
            }
        }
        assert_eq!(split_exe_command(r#""C:\My Tools\PwSh" -File "a b.ps1""#),
            Some((r"C:\My Tools\PwSh.exe".into(), r#"-File "a b.ps1""#.into())));
        assert_eq!(split_exe_command(r"%ProgramFiles%\PowerShell\7\pwsh -Command app.exe"),
            Some((format!(r"{}\PowerShell\7\pwsh.exe", std::env::var("ProgramFiles").unwrap()), "-Command app.exe".into())));
        assert_eq!(split_exe_command(r"%SystemRoot%\System32\cmd /c sync.exe"),
            Some((format!(r"{}\System32\cmd.exe", std::env::var("SystemRoot").unwrap()), "/c sync.exe".into())));
    }

    #[test]
    fn expanded_variables_can_include_host_switches() {
        let cmd = variable_command(r#""C:\My Tools\pwsh.exe""#, r"-File C:\jobs\sync.ps1").unwrap();
        assert_eq!(parse(&cmd), Target::Exe(r"C:\My Tools\pwsh.exe".into(), r"-File C:\jobs\sync.ps1".into()));
        let list = super::super::entries(vec![cmd], vec![]);
        assert!(matches!(super::super::watch(&list[0]), super::super::Watch::HostOrScript));
        assert_eq!(parse_job("%JOB% echo hi", "cmd /c"), Target::Exe(system_program("cmd"), "/c echo hi".into()));
        assert_eq!(parse_job("%JOB% sync.ps1", r#""C:\My Tools\pwsh.exe" -File"#),
            Target::Exe(r"C:\My Tools\pwsh.exe".into(), "-File sync.ps1".into()));
        assert_eq!(variable_command(r"C:\Program Files\PowerShell\7\pwsh", ""), None);
    }

    fn parse_job(cmd: &str, job: &str) -> Target {
        parse_with(cmd, system_program, find_in_path, |raw| {
            assert_eq!(raw, "%JOB%");
            job.into()
        })
    }

    #[test]
    fn unquoted_job_scans_the_expanded_path_once_and_keeps_both_sets_of_arguments() {
        let job = r"C:\Program Files\PowerShell\7\pwsh.exe -File sync.ps1";
        let exe = r"C:\Program Files\PowerShell\7\pwsh.exe";
        assert_eq!(parse_job("%JOB%", job), Target::Exe(exe.into(), "-File sync.ps1".into()));
        assert_eq!(parse_job(r#"%JOB% "two words""#, job), Target::Exe(exe.into(), r#"-File sync.ps1 "two words""#.into()));
        assert_eq!(parse_job("%JOB%", "%JOB%"), Target::Other);
        assert_eq!(parse_job("%JOB% -Quiet", r"C:\PowerShell Tools\pwsh.exe -File sync.ps1"),
            Target::Exe(r"C:\PowerShell Tools\pwsh.exe".into(), "-File sync.ps1 -Quiet".into()));
    }

    #[test]
    fn expanded_commands_are_classified_by_the_program_not_the_argument() {
        for (line, expected) in [
            (r"C:\Program Files\Tools\agent.exe --shell C:\Windows\System32\cmd.exe",
                Target::Exe(r"C:\Program Files\Tools\agent.exe".into(), r"--shell C:\Windows\System32\cmd.exe".into())),
            (r"C:\Tools\agent.exe C:\Jobs\login.cmd", Target::Exe(r"C:\Tools\agent.exe".into(), r"C:\Jobs\login.cmd".into())),
            (r"C:\Jobs\login.cmd C:\Tools\sync.exe", Target::Script(r#"/d /s /c ""C:\Jobs\login.cmd" C:\Tools\sync.exe""#.into())),
        ] {
            assert_eq!(parse_job("%JOB%", line), expected);
        }
    }

    #[test]
    fn drive_relative_commands_are_files_but_urls_are_not() {
        assert_eq!(parse(r"C:tools\Agent.exe -bg"), Target::Exe(r"C:tools\Agent.exe".into(), "-bg".into()));
        assert_eq!(parse(r"C:cmd /c sync.exe"), Target::Exe("C:cmd.exe".into(), "/c sync.exe".into()));
        assert!(matches!(parse(r"C:tools\sync.cmd"), Target::Script(_)));
        assert_eq!(parse("x://example.org/test.js"), Target::Other);
    }

    #[test]
    fn keeps_verbatim_and_unquoted_executable_paths() {
        assert_eq!(split_exe_command(r#""\\?\C:\Tools\Agent.exe" -bg"#),
            Some((r"\\?\C:\Tools\Agent.exe".into(), "-bg".into())));
        let base = format!("rs-shell-2985-{}", std::process::id());
        let dir = Path::new(&std::env::var("TEMP").unwrap()).join(&base);
        std::fs::create_dir(&dir).unwrap();
        for name in ["Node.js", "PowerShell"] {
            let folder = dir.join(name);
            std::fs::create_dir(&folder).unwrap();
            assert_eq!(parse(&format!(r#""{}""#, folder.display())), Target::Other);
            let path = format!(r"%TEMP%\{base}\{name} - Setup.exe");
            assert_eq!(parse(&format!("{path} -s")), Target::Exe(expand_env(&path), "-s".into()));
        }
        for file in ["PowerShell Tools.exe", "Example.cmd Tools.exe"] {
            std::fs::write(dir.join(file), []).unwrap();
            let path = format!(r"%TEMP%\{base}\{file}");
            assert_eq!(split_exe_command(&format!("{path} -bg")), Some((expand_env(&path), "-bg".into())));
        }
        let home = dir.join("PowerShell Tools");
        std::fs::create_dir(&home).unwrap();
        let agent = home.join("Agent.exe");
        std::fs::write(&agent, []).unwrap();
        assert_eq!(variable_command(&agent.to_string_lossy(), ""), None);
        let job = format!("{} -File sync.ps1", agent.display());
        assert_eq!(parse_job("%JOB%", &job), Target::Exe(agent.to_string_lossy().into_owned(), "-File sync.ps1".into()));
        let bin = dir.join("Program Files").join("PowerShell").join("7");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("pwsh.exe"), []).unwrap();
        let cmd = format!(r"{}\pwsh -Command C:\tools\sync.exe", bin.display());
        let result = split_exe_command(&cmd);
        let script = bin.join("start.cmd");
        std::fs::write(&script, []).unwrap();
        let script_target = parse(&format!(r"{} C:\tools\sync.exe", script.display()));
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(script_target, Target::Script(format!(r#"/d /s /c ""{}" C:\tools\sync.exe""#, script.display())));
        assert_eq!(result, Some((format!(r"{}\pwsh.exe", bin.display()), r"-Command C:\tools\sync.exe".into())));
    }

    #[test]
    fn relative_paths_with_spaces_keep_their_arguments() {
        let dir = format!("Node.js Tools {}", std::process::id());
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(Path::new(&dir).join("start.cmd"), []).unwrap();
        std::fs::write(Path::new(&dir).join("Agent.exe"), []).unwrap();
        std::fs::write(Path::new(&dir).join("License"), []).unwrap();
        let long = format!(r"{dir}\License Manager.exe");
        std::fs::write(&long, []).unwrap();
        assert_eq!(parse(&format!("{long} -bg")), Target::Exe(long, "-bg".into()));
        for file in ["Notes.txt", "Agent.lnk"] {
            let path = format!(r"{dir}\{file}");
            std::fs::write(&path, []).unwrap();
            assert_eq!(parse(&path), Target::Other);
        }
        assert_eq!(parse(&format!(r"{dir}\Agent.lnk cleanup helper.exe")), Target::Other);
        let app = parse(&format!(r"{dir}\Agent.exe -bg"));
        let target = parse(&format!(r"{dir}\start.cmd C:\tools\sync.exe"));
        let list = super::super::entries(vec![format!(r"{dir}\start.cmd cleanup helper.exe")], vec![]);
        std::fs::remove_dir_all(&dir).unwrap();
        // Watch and replay must keep the script path resolved while the file existed.
        let replay = super::super::fallback_commands(list, &Default::default(), Default::default());
        assert_eq!(replay[0].target, Target::Script(format!(r#"/d /s /c ""{dir}\start.cmd" cleanup helper.exe""#)));
        assert_eq!(app, Target::Exe(format!(r"{dir}\Agent.exe"), "-bg".into()));
        assert_eq!(parse(&format!(r"{dir}\Agent.exe -bg")), app);
        assert!(!exe_exists(&format!(r"{dir}\Agent.exe")));
        assert_eq!(target, Target::Script(format!(r#"/d /s /c ""{dir}\start.cmd" C:\tools\sync.exe""#)));
    }

    #[test]
    fn clear_remote_targets_go_straight_to_the_shell() {
        let mapped = |letter| letter == b'Z';
        assert!(remote(r"\\server\share\finish.cmd", mapped));
        assert!(remote(r"\\?\UNC\server\share\finish.cmd", mapped));
        assert!(remote(r"Z:\Jobs\finish.cmd", mapped));
        assert!(remote(r"\\?\Z:\Jobs\finish.lnk", mapped));
        assert!(!remote(r"\\?\C:\share\finish.cmd", mapped));
        assert_eq!(parse(r#""\\server\share\finish.cmd" cleanup"#),
            Target::Script(r#"/d /s /c ""\\server\share\finish.cmd" cleanup""#.into()));
        assert_eq!(parse(r"\\server\share\finish.vbs /quiet"),
            Target::Script(r#"/d /c start "" "\\server\share\finish.vbs" /quiet"#.into()));
        assert_eq!(parse(r"\\offline\share\finish.cmd cleanup C:\Temp\old.exe"),
            Target::Script(r#"/d /s /c ""\\offline\share\finish.cmd" cleanup C:\Temp\old.exe""#.into()));
    }

    #[test]
    fn batch_files_exit_and_other_scripts_use_the_file_association() {
        assert_eq!(parse(r#""C:\My Scripts\go.BAT" "C:\My Tools\sync.exe""#),
            Target::Script(r#"/d /s /c ""C:\My Scripts\go.BAT" "C:\My Tools\sync.exe"""#.into()));
        assert_eq!(parse(r#""%TEMP%\go.vbs" a.exe"#),
            Target::Script(r#"/d /c start "" "%TEMP%\go.vbs" a.exe"#.into()));
    }

    #[test]
    fn unambiguous_scripts_do_not_search_path() {
        let local = format!("local-{}.cmd", std::process::id());
        std::fs::File::create_new(&local).unwrap();
        let local_cmd = format!("{local} cleanup app.exe");
        for line in ["no-args.cmd", "login.cmd /quiet", "login.cmd cleanup", r#""quoted.cmd" cleanup"#, local_cmd.as_str()] {
            let target = parse_with(line, |_| unreachable!(), |_| unreachable!(), expand_env);
            assert!(matches!(target, Target::Script(_)));
        }
        std::fs::remove_file(local).unwrap();
    }

    #[test]
    fn batch_on_path_keeps_its_executable_argument() {
        let target = parse_with(r"wrapper.cmd run C:\tools\sync.exe", |_| unreachable!(), |name| {
            assert_eq!(name, "wrapper.cmd");
            Some(r"D:\bin\wrapper.cmd".into())
        }, expand_env);
        assert_eq!(target, Target::Script(r#"/d /s /c ""wrapper.cmd" run C:\tools\sync.exe""#.into()));
    }

    #[test]
    fn portable_pwsh_uses_path_only_for_bare_names() {
        let missing = |_: &str| r"Z:\missing\pwsh.exe".to_string();
        let portable = r"D:\portable\pwsh.exe";
        let target = parse_with("pwsh -File sync.ps1", missing, |name| {
            assert_eq!(name, "pwsh.exe");
            Some(portable.into())
        }, expand_env);
        assert_eq!(target, Target::Exe(portable.into(), "-File sync.ps1".into()));
        let dir = format!("pwsh Portable {}", std::process::id());
        std::fs::create_dir(&dir).unwrap();
        let path = format!(r"{dir}\pwsh.exe");
        std::fs::write(&path, []).unwrap();
        let cmd = format!("{path} -File sync.ps1");
        let relative = parse_with(&cmd, missing, |_| None, expand_env);
        let installed = parse_with(&cmd, |_| system_program("cmd"), |_| unreachable!(), expand_env);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(relative, Target::Exe(path, "-File sync.ps1".into()));
        assert_eq!(installed, Target::Exe(system_program("cmd"), cmd[5..].into()));
    }
}
