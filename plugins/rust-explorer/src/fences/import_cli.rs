use super::*;

// ---------- import command line ----------

pub(crate) struct ImportArgs {
    pub(crate) path: Option<PathBuf>,
    pub(crate) preview: bool,
}

/// Pure: the import command line, or None when `--import-fences` is absent.
pub(crate) fn parse_import_args(args: &[String]) -> Option<ImportArgs> {
    let (mut found, mut path, mut preview) = (false, None, false);
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if let Some(p) = a.strip_prefix("--import-fences=") {
            found = true;
            path = Some(PathBuf::from(p));
        } else if a == "--import-fences" {
            found = true;
            path = it.peek().filter(|s| !s.starts_with("--")).map(|s| PathBuf::from(s.as_str()));
            if path.is_some() { it.next(); }
        } else if a == "--preview" || a == "--dry-run" {
            preview = true;
        }
    }
    found.then_some(ImportArgs { path, preview })
}

fn usage_text() -> String {
    tr!("rust_explorer.usage_rust_explorer_import_fences_file_p").to_string()
}

fn preview_line(p: &Preview) -> String {
    let (fences, tabs, items, matched, unmatched) = (p.fences.len(), p.tabs, p.items, p.matched, p.unmatched.len());
    trf!("rust_explorer.preview_of_the_source_file_fences_tabs_i", fences = fences, items = items, matched = matched, tabs = tabs, unmatched = unmatched)
}

fn applied_line(a: &Added) -> String {
    let (fences, tabs, items) = (a.fences, a.tabs, a.items);
    trf!("rust_explorer.imported_new_fences_tabs_items", fences = fences, items = items, tabs = tabs)
}

fn desktop_running_text() -> String {
    tr!("rust_explorer.the_winrust_desktop_is_running_close_it").to_string()
}

fn unmatched_line(u: &Unmatched) -> String {
    let (group, sheet, item) = (&u.group, &u.sheet, &u.item);
    trf!("rust_explorer.unmatched_fence_tab_file_left_untouched", group = group, item = item, sheet = sheet)
}

fn desktop_names_unavailable() -> String {
    tr!("rust_explorer.desktop_folders_are_unavailable_com_or_k").to_string()
}

fn desktop_dirs_unreadable() -> String {
    tr!("rust_explorer.neither_the_user_nor_the_public_desktop").to_string()
}

fn desktop_names() -> Result<Vec<String>, String> {
    let dirs = sh::desktop_dirs();
    if dirs.is_empty() { return Err(desktop_names_unavailable()); }
    let mut names = Vec::new();
    let mut readable = 0;
    for dir in dirs {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        readable += 1;
        names.extend(rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()));
    }
    if readable == 0 { return Err(desktop_dirs_unreadable()); }
    Ok(names)
}

/// True when a WinRust desktop owns its single-instance mutex or its `Progman`/`rs-desktop` window exists. That
/// desktop keeps fences in memory and saves them on later changes, which would overwrite an import written now.
fn desktop_running() -> bool {
    let h = unsafe { windows_sys::Win32::System::Threading::OpenMutexW(0x0010_0000 /* SYNCHRONIZE */, 0, w(r"Local\WinRust-RustExplorer-Desktop").as_ptr()) };
    if !h.is_null() {
        unsafe { CloseHandle(h) };
        return true;
    }
    !unsafe { FindWindowW(w("Progman").as_ptr(), w("rs-desktop").as_ptr()) }.is_null()
}

fn output() -> Box<dyn std::io::Write> {
    let h = unsafe { windows_sys::Win32::System::Console::GetStdHandle(windows_sys::Win32::System::Console::STD_OUTPUT_HANDLE) };
    if !h.is_null() && h != INVALID_HANDLE_VALUE { return Box::new(std::io::stdout()); }
    unsafe { windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS) };
    winrust_common::utf8_console();
    match fs::OpenOptions::new().write(true).open("CONOUT$") {
        Ok(f) => Box::new(f),
        Err(_) => Box::new(std::io::sink()),
    }
}

/// The `--import-fences` command: preview or append the documented layout file to the saved fences.
pub(crate) fn import_command() -> Option<i32> {
    let args: Vec<String> = winrust_common::launch::args().skip(1).collect();
    let opts = parse_import_args(&args)?;
    sh::init();
    ui::init_scale();
    Some(run_import(&opts))
}

fn run_import(opts: &ImportArgs) -> i32 {
    let mut out = output();
    run_import_in(opts, &file(), desktop_names(), desktop_running(), &mut *out)
}

fn run_import_in(opts: &ImportArgs, fences_file: &Path, desktop: Result<Vec<String>, String>, desktop_running: bool, out: &mut dyn std::io::Write) -> i32 {
    let mut say = |line: &str| { let _ = writeln!(out, "{line}"); };
    let Some(path) = opts.path.as_ref() else { say(&usage_text()); return 2; };
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => { say(&format!("{}: {e}", path.display())); return 1; }
    };
    let desktop = match desktop {
        Ok(d) => d,
        Err(e) => { say(&e); return 1; }
    };
    let p = match preview_import(&text, &desktop) {
        Ok(p) => p,
        Err(e) => { say(&format!("{}: {e}", path.display())); return 1; }
    };
    if opts.preview {
        say(&preview_line(&p));
    } else {
        if desktop_running { say(&desktop_running_text()); return 1; }
        let existing = match fs::read_to_string(fences_file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => { say(&format!("{}: {e}", fences_file.display())); return 1; }
        };
        let (merged, added) = apply_import(&existing, &p.fences);
        if added.fences > 0 {
            if let Some(dir) = fences_file.parent() { let _ = fs::create_dir_all(dir); }
            if let Err(e) = fs::write(fences_file, merged) {
                say(&format!("{}: {e}", fences_file.display()));
                return 1;
            }
        }
        say(&applied_line(&added));
    }
    for u in &p.unmatched { say(&unmatched_line(u)); }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> { list.iter().map(|s| s.to_string()).collect() }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx-fence-import-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_import(dir: &Path) -> PathBuf {
        let p = dir.join("layout.txt");
        fs::write(&p, "fence\t10\t20\t340\t280\nsheet\tWork\nitem\tFresh.lnk\nitem\tGone.lnk\n").unwrap();
        p
    }

    fn run_in(dir: &Path, opts: ImportArgs, desktop: Result<Vec<String>, String>, running: bool) -> (i32, String, PathBuf) {
        let fences = dir.join("WinRust").join("fences.txt");
        let mut out: Vec<u8> = Vec::new();
        let code = run_import_in(&opts, &fences, desktop, running, &mut out);
        (code, String::from_utf8_lossy(&out).into_owned(), fences)
    }

    #[test]
    fn run_import_preview_writes_nothing_even_when_the_desktop_runs() {
        let dir = temp_dir("preview");
        let src = write_import(&dir);
        let fences = dir.join("WinRust").join("fences.txt");
        fs::create_dir_all(fences.parent().unwrap()).unwrap();
        fs::write(&fences, "old\n").unwrap();
        let desktop = names(&["Fresh.lnk"]);
        let expected = preview_import(&fs::read_to_string(&src).unwrap(), &desktop).unwrap();
        let opts = ImportArgs { path: Some(src), preview: true };
        let (code, out, path) = run_in(&dir, opts, Ok(desktop), true);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(&preview_line(&expected)), "{out}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_import_appends_and_skips_duplicates_on_a_second_run() {
        let dir = temp_dir("write");
        let src = write_import(&dir);
        let opts = ImportArgs { path: Some(src), preview: false };
        let (code, out, fences) = run_in(&dir, opts, Ok(names(&["Fresh.lnk"])), false);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(&applied_line(&Added { fences: 1, tabs: 1, items: 1 })), "{out}");
        let first = fs::read_to_string(&fences).unwrap();
        let back = load_text(&first);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].sheets[0].items, ["Fresh.lnk"]);
        // Exists now: a second run adds no duplicate and leaves the file byte-identical.
        let src = dir.join("layout.txt");
        let (code, out, _) = run_in(&dir, ImportArgs { path: Some(src), preview: false }, Ok(names(&["Fresh.lnk"])), false);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(&applied_line(&Added { fences: 0, tabs: 0, items: 0 })), "{out}");
        assert_eq!(fs::read_to_string(&fences).unwrap(), first);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_import_reports_only_added_fences_on_partial_and_full_dedup() {
        let dir = temp_dir("dedup");
        let src = write_import(&dir);
        let desktop = names(&["Fresh.lnk", "Other.lnk"]);
        let (code, out, fences) = run_in(&dir, ImportArgs { path: Some(src), preview: false }, Ok(desktop.clone()), false);
        assert_eq!(code, 0, "{out}");
        let one = fs::read_to_string(&fences).unwrap();
        // Source repeats the saved fence and adds a second one with two tabs and three matched items.
        let two_fences = "fence\t10\t20\t340\t280\nsheet\tWork\nitem\tFresh.lnk\nitem\tGone.lnk\n\
            fence\t500\t100\t340\t280\nsheet\tTools\nitem\tFresh.lnk\nitem\tOther.lnk\nsheet\tMore\nitem\tFresh.lnk\n";
        fs::write(dir.join("layout.txt"), two_fences).unwrap();
        let (code, out, _) = run_in(&dir, ImportArgs { path: Some(dir.join("layout.txt")), preview: false }, Ok(desktop.clone()), false);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(&applied_line(&Added { fences: 1, tabs: 2, items: 3 })), "{out}");
        let after_partial = fs::read_to_string(&fences).unwrap();
        let back = load_text(&after_partial);
        assert_eq!(back.len(), 2);
        assert_ne!(after_partial, one);
        // Full dedup: nothing added, stats say so, and the file is not rewritten.
        let (code, out, _) = run_in(&dir, ImportArgs { path: Some(dir.join("layout.txt")), preview: false }, Ok(desktop), false);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(&applied_line(&Added { fences: 0, tabs: 0, items: 0 })), "{out}");
        assert_eq!(fs::read_to_string(&fences).unwrap(), after_partial);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_import_aborts_without_writing_when_existing_fences_cannot_be_read() {
        let dir = temp_dir("badread");
        let src = write_import(&dir);
        let fences = dir.join("WinRust").join("fences.txt");
        fs::create_dir_all(fences.parent().unwrap()).unwrap();
        let broken = [0xffu8, 0xfe, 0x00, 0x80];
        fs::write(&fences, broken).unwrap();
        let (code, out, path) = run_in(&dir, ImportArgs { path: Some(src), preview: false }, Ok(names(&["Fresh.lnk"])), false);
        assert_eq!(code, 1, "{out}");
        assert_eq!(fs::read(&path).unwrap(), broken);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_import_refuses_to_write_while_the_desktop_runs_and_on_missing_desktop_folders() {
        let dir = temp_dir("running");
        let src = write_import(&dir);
        let (code, out, fences) = run_in(&dir, ImportArgs { path: Some(src.clone()), preview: false }, Ok(names(&["Fresh.lnk"])), true);
        assert_eq!(code, 1, "{out}");
        assert!(!fences.exists());
        let (code, out, fences) = run_in(&dir, ImportArgs { path: Some(src), preview: false }, Err("desktop folders are unavailable".into()), false);
        assert_eq!(code, 1, "{out}");
        assert!(!fences.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_args_need_the_flag_and_parse_the_path_and_preview() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(parse_import_args(&args(&["C:\\"])).is_none());
        assert!(parse_import_args(&args(&["--preview"])).is_none());
        let a = parse_import_args(&args(&["--import-fences", "layout.txt", "--preview"])).unwrap();
        assert_eq!(a.path, Some(PathBuf::from("layout.txt")));
        assert!(a.preview);
        let b = parse_import_args(&args(&["--preview", "--import-fences=C:\\a b\\x.txt"])).unwrap();
        assert_eq!(b.path, Some(PathBuf::from(r"C:\a b\x.txt")));
        let c = parse_import_args(&args(&["--import-fences", "--preview"])).unwrap();
        assert_eq!(c.path, None);
        assert!(c.preview);
    }
}
