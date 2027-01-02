//! The programs that always open a type of file here, picked in "Open with…" (`%APPDATA%\WinRust\open-with.txt`, one line
//! for a type: `txt | program | Name | C:\…\app.exe`). Windows lets only its own picker change its defaults, and that one
//! needs Explorer as the shell: these count for what is opened in WinRust Explorer and on its desktop.
use super::*;

/// Programs, scripts and shortcuts are run, not opened: a program for all of them would leave nothing to start.
const RUN: [&str; 9] = ["exe", "com", "scr", "pif", "bat", "cmd", "lnk", "url", "msi"];

/// The type of `file` in lower case, when a program can be picked for it.
pub(super) fn kind(file: &Path) -> Option<String> {
    let ext = file.extension()?.to_str()?.to_lowercase();
    (!ext.contains('|') && !RUN.contains(&&*ext)).then_some(ext)
}

fn path() -> Option<PathBuf> {
    env::var_os("APPDATA").filter(|v| !v.is_empty()).map(|a| PathBuf::from(a).join(r"WinRust\open-with.txt"))
}

/// (type, program) of a line. A name may hold `|`, a path cannot.
fn parse(line: &str) -> Option<(String, App)> {
    let (kind, rest) = line.trim_start_matches('\u{FEFF}').split_once('|')?;
    let (how, rest) = rest.split_once('|')?;
    let (name, exe) = rest.rsplit_once('|')?;
    let (name, exe) = (name.trim(), exe.trim());
    if name.is_empty() || kind.trim().is_empty() { return None; }
    Some((kind.trim().to_lowercase(), App { name: name.into(), exe: exe.into(), icon: None, program: how.trim() == "program" }))
}

fn find(text: &str, kind: &str) -> Option<App> { text.lines().filter_map(parse).find(|(k, _)| k == kind).map(|(_, app)| app) }

/// The text with `app` for `kind`, or with nothing for it. The other lines stay as they are.
fn with(text: &str, kind: &str, app: Option<&App>) -> String {
    let mut lines: Vec<String> = text.trim_start_matches('\u{FEFF}').lines().filter(|l| parse(l).is_none_or(|(k, _)| k != kind)).map(Into::into).collect();
    if let Some(a) = app { lines.push(format!("{kind} | {} | {} | {}", if a.program { "program" } else { "app" }, a.name.trim(), a.exe)); }
    lines.into_iter().map(|l| l + "\r\n").collect()
}

pub(crate) fn get(file: &Path) -> Option<App> { find(&fs::read_to_string(path()?).ok()?, &kind(file)?) }

/// From now on `app` opens files like `file`; `None`: what Windows has for them does.
pub(crate) fn set(h: HWND, file: &Path, app: Option<&App>) {
    let (Some(path), Some(kind)) = (path(), kind(file)) else { return };
    let text = with(&fs::read_to_string(&path).unwrap_or_default(), &kind, app);
    if let Some(dir) = path.parent() { let _ = winrust_common::user_fs::create_dir_all(dir); }
    let done = if text.is_empty() { winrust_common::user_fs::remove_file(&path) } else { winrust_common::user_fs::write(&path, text) };
    if let Err(e) = done && e.kind() != std::io::ErrorKind::NotFound { warn(h, &e.to_string()); }
}

/// Opens `file` with the program picked for its type. false: there is none, or it is gone, and Windows' own opens the file.
pub(crate) fn open(h: HWND, file: &Path) -> bool {
    let Some(app) = get(file) else { return false };
    unsafe {
        if app.program {
            if !Path::new(&app.exe).is_file() { return false; }
            run_exe(h, &app.exe, file);
            return true;
        }
        find_handler(file, &app).is_some_and(|handler| run_handler(&handler, file).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, exe: &str, program: bool) -> App { App { name: name.into(), exe: exe.into(), icon: None, program } }

    #[test]
    fn a_type_has_one_program_and_the_other_lines_stay() {
        let text = with("", "txt", Some(&app("Notepad", r"C:\n\notepad.exe", false)));
        assert_eq!(text, "txt | app | Notepad | C:\\n\\notepad.exe\r\n");
        let text = with(&format!("\u{FEFF}# mine\r\n{text}"), "zip", Some(&app("A | B", r"C:\a b\ab.exe", true)));
        let text = with(&text, "txt", Some(&app("Code", r"C:\c\code.exe", true)));
        assert_eq!(text.lines().count(), 3);
        let (zip, txt) = (find(&text, "zip").unwrap(), find(&text, "txt").unwrap());
        assert_eq!((&*zip.name, &*zip.exe, zip.program), ("A | B", r"C:\a b\ab.exe", true));
        assert_eq!((&*txt.name, txt.program), ("Code", true));
        assert!(find(&text, "md").is_none());
        let text = with(&with(&text, "txt", None), "zip", None);
        assert_eq!(text, "# mine\r\n");
    }

    #[test]
    fn broken_lines_are_no_choice() {
        for bad in ["", "txt", "txt | app", "txt | app | Name", "txt | app |  | C:\\a.exe", " | app | Name | C:\\a.exe"] { assert!(parse(bad).is_none(), "{bad}"); }
        assert_eq!(parse("TXT|program|Code|C:\\code.exe").unwrap().0, "txt");
    }

    #[test]
    fn what_is_run_gets_no_program() {
        assert_eq!(kind(Path::new(r"C:\a\Photo.JPG")).as_deref(), Some("jpg"));
        for run in ["a.exe", "a.BAT", "a.lnk", "a.url", "no extension", r"C:\dir.x\file"] { assert!(kind(Path::new(run)).is_none(), "{run}"); }
    }
}
