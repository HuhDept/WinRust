//! rust-explorer: open, new, rename, paste, properties and ZIP handling.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;
mod photo_order;

/// Our own tools installed by the launcher (photoview): the exe in Program Files, None when not installed.
pub(super) fn tool(name: &str) -> Option<PathBuf> {
    let p = PathBuf::from(env::var_os("ProgramFiles")?).join(name).join(format!("{name}.exe"));
    p.is_file().then_some(p)
}

/// Same list as photoview's EXTS.
/// Windows' "single-click to open an item" folder option (#139).
pub(super) fn single_click() -> bool {
    let mut f: SHELLFLAGSTATE = unsafe { std::mem::zeroed() };
    unsafe { SHGetSettings(&mut f, SSF_DOUBLECLICKINWEBVIEW) };
    f._bitfield & 0x20 == 0 // fDoubleClickInWebView, the 6th flag
}

const SINGLE_CLICK_STYLE_MASK: u32 = LVS_EX_ONECLICKACTIVATE | LVS_EX_UNDERLINEHOT | LVS_EX_UNDERLINECOLD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnderlineMode { None, Hot, All }

impl UnderlineMode {
    pub(crate) fn applies(self, hot: bool) -> bool {
        match self { Self::None => false, Self::Hot => hot, Self::All => true }
    }
    fn to_u8(self) -> u8 {
        match self { Self::None => 0, Self::Hot => 1, Self::All => 2 }
    }
    fn from_u8(v: u8) -> Option<Self> {
        match v { 0 => Some(Self::None), 1 => Some(Self::Hot), 2 => Some(Self::All), _ => None }
    }
}

static UNDERLINE_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);

/// Maps Windows' single-click, `IconUnderline`, and browser `Anchor Underline` settings to label underlining.
pub(crate) fn underline_mode_from(single: bool, icon_underline: Option<u32>, anchor_underline: Option<&str>) -> UnderlineMode {
    if !single { return UnderlineMode::None; }
    match icon_underline.unwrap_or(3) {
        2 => UnderlineMode::Hot,
        3 => match anchor_underline.map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("no") => UnderlineMode::None,
            Some(s) if s.eq_ignore_ascii_case("hover") => UnderlineMode::Hot,
            _ => UnderlineMode::All,
        },
        _ => UnderlineMode::None,
    }
}

fn read_underline_mode(single: bool) -> UnderlineMode {
    if !single { return UnderlineMode::None; }
    let icon = winrust_common::reg::get_dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer", "IconUnderline");
    let anchor = winrust_common::reg::get_text(r"HKCU\Software\Microsoft\Internet Explorer\Main", "Anchor Underline");
    underline_mode_from(true, icon, anchor.as_deref())
}

pub(crate) fn single_click_ex_style(single: bool, mode: UnderlineMode) -> u32 {
    if !single { return 0; }
    LVS_EX_ONECLICKACTIVATE | match mode {
        UnderlineMode::None => 0,
        UnderlineMode::Hot => LVS_EX_UNDERLINEHOT,
        UnderlineMode::All => LVS_EX_UNDERLINEHOT | LVS_EX_UNDERLINECOLD,
    }
}

pub(crate) fn underline_label(hot: bool) -> bool {
    let mode = UnderlineMode::from_u8(UNDERLINE_MODE.load(Relaxed)).unwrap_or_else(|| {
        let m = read_underline_mode(single_click());
        UNDERLINE_MODE.store(m.to_u8(), Relaxed);
        m
    });
    mode.applies(hot)
}

pub(crate) fn is_single_click_setting_change(section: Option<&str>) -> bool {
    match section {
        None => false,
        Some("") => true,
        Some(s) => s.eq_ignore_ascii_case("ShellState")
            || s.eq_ignore_ascii_case(r"Software\Microsoft\Windows\CurrentVersion\Explorer\IconUnderline")
            || s.eq_ignore_ascii_case(r"Software\Microsoft\Internet Explorer\Main"),
    }
}

fn refresh_single_click_style() -> isize {
    let single = single_click();
    let mode = read_underline_mode(single);
    UNDERLINE_MODE.store(mode.to_u8(), Relaxed);
    single_click_ex_style(single, mode) as isize
}

pub(super) unsafe fn apply_single_click_style(list: HWND) {
    put(list, LVM_SETEXTENDEDLISTVIEWSTYLE, SINGLE_CLICK_STYLE_MASK as usize, refresh_single_click_style());
}

/// Keeps single-click activation and label-underline styles in sync with Windows Folder Options (#4859, #5500).
pub(crate) unsafe fn sync_single_click(section: Option<&str>) {
    if !is_single_click_setting_change(section) { return; }
    let val = refresh_single_click_style();
    let lists = ST.with_borrow(|st| [st.main_list, st.glist]);
    for list in lists {
        if !list.is_null() && unsafe { IsWindow(list) } != 0 {
            put(list, LVM_SETEXTENDEDLISTVIEWSTYLE, SINGLE_CLICK_STYLE_MASK as usize, val);
            unsafe { InvalidateRect(list, ptr::null(), 0) };
        }
    }
}

pub(super) fn is_pic(p: &std::path::Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jpg", "jpeg", "jfif", "png", "bmp", "gif", "tif", "tiff", "webp", "heic", "avif"].contains(&e.to_ascii_lowercase().as_str()))
}

/// Home lists links to real items; the virtual page itself has no property sheet.
pub(super) fn has_property_sheet(path: &Path) -> bool { !is_home(path) }

pub(super) fn properties(path: &PathBuf) {
    if !has_property_sheet(path) { return; }
    if sh::is_portable(path) {
        let _ = sh::portable_properties(ptr::null_mut(), path);
        return;
    }
    let (f, v) = (w(&path.to_string_lossy()), w("properties"));
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = 0x0C; // SEE_MASK_INVOKEIDLIST
    sei.lpVerb = v.as_ptr(); sei.lpFile = f.as_ptr(); sei.nShow = SW_SHOW;
    unsafe { ShellExecuteExW(&mut sei) };
}

pub(super) fn properties_many(h: HWND, paths: &[PathBuf]) {
    match paths {
        [] => {}
        [one] => properties(one),
        many => {
            if let Ok(data) = sh::data_object_for(h, many) {
                let _ = unsafe { windows::Win32::UI::Shell::SHMultiFileProperties(&data, 0) };
            }
        }
    }
}

/// "New" as the menus show it.
pub(super) fn new_label() -> &'static str { tr!("rust_explorer.new") }

/// The menu entry that makes a folder.
pub(super) fn new_folder_label() -> &'static str { tr!("rust_explorer.new_folder_2") }

/// The menu entry that makes a text document.
pub(super) fn new_text_label() -> &'static str { tr!("rust_explorer.new_text_file") }

/// The name a new text document gets on disk.
pub(super) fn new_text_name() -> &'static str { tr!("rust_explorer.new_text_document_txt") }

/// True when the current view can get new items: a real folder (not This PC, an archive, a phone or the Recycle Bin) and not search results.
pub(super) fn can_create(dir: &Path) -> bool {
    !ui::searching() && !no_folder(dir) && !is_bin(dir) && zipx::split_zip(dir).is_none() && !sh::is_portable(&dir.to_path_buf())
}

/// The name a new item gets on try `n`: "New folder", "New folder (2)", ...; a file keeps its extension.
pub(super) fn new_entry_name(base: &str, folder: bool, n: u32) -> String {
    if n <= 1 { return base.to_string(); }
    let (stem, ext) = match base.rsplit_once('.') { Some((s, e)) if !folder && !s.is_empty() => (s, format!(".{e}")), _ => (base, String::new()) };
    format!("{stem} ({n}){ext}")
}

pub(super) fn creation_error(dir: &Path, name: &str, e: &std::io::Error) -> String {
    trf!("rust_explorer.couldn_t_create_in", name, dir.display(), e)
}

/// New folder / new empty file with a free name ("New folder", "New folder (2)", ...); returns the name it got.
/// An existing item is never opened or truncated: folders are made with mkdir, files with CREATE_NEW, and a name taken
/// since the last try is simply the next number. Failures come back as a text for the user; None: the user was asked for
/// administrator rights and said no.
pub(super) fn new_entry(dir: &PathBuf, base: &str, folder: bool) -> Result<Option<String>, String> {
    new_entry_with(dir, base, folder, |_| Ok(()))
}

pub(super) fn new_entry_with(dir: &PathBuf, base: &str, folder: bool, mut fill: impl FnMut(&mut fs::File) -> std::io::Result<()>) -> Result<Option<String>, String> {
    if zipx::split_zip(dir).is_some() {
        return Err(tr!("rust_explorer.this_folder_is_inside_an_archive_new_ite").to_string());
    }
    let mut last = (new_entry_name(base, folder, 1), None);
    for n in 1..=9999u32 {
        let name = new_entry_name(base, folder, n);
        let path = dir.join(&name);
        let made = if folder {
            fs::create_dir(&path)
        } else {
            match fs::File::create_new(&path) {
                Ok(mut file) => {
                    if let Err(e) = fill(&mut file) {
                        drop(file);
                        let _ = fs::remove_file(&path);
                        return Err(creation_error(dir, &name, &e));
                    }
                    Ok(())
                }
                Err(e) => Err(e),
            }
        };
        match made {
            Ok(()) => {
                record_created(&path, folder);
                return Ok(Some(name));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = (name, Some(e)),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                if fs::symlink_metadata(&path).is_ok() { last = (name, Some(e)); continue; } // taken: the shell would offer to replace it
                return match as_admin::create(&path, folder, &mut fill) {
                    Ok(true) => { record_created(&path, folder); Ok(Some(name)) }
                    Ok(false) => Ok(None),
                    Err(_) => Err(creation_error(dir, &name, &e)),
                };
            }
            Err(e) => return Err(creation_error(dir, &name, &e)),
        }
    }
    let e = last.1.unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::AlreadyExists, "name not free"));
    Err(creation_error(dir, &last.0, &e))
}

/// Makes a new folder or text document in `dir`, reloads the view and opens the name box on the new row.
/// A failure is shown to the user; nothing changes silently.
pub(super) fn create_entry(h: HWND, dir: &PathBuf, folder: bool) {
    let base = if folder { new_folder_label() } else { new_text_name() };
    match new_entry(dir, base, folder) {
        Ok(name) => if name.is_some() { reload_then(h, || rename_new(name)) },
        Err(e) => warn(h, &e),
    }
}

/// After the reload that shows it: selects the new entry `name` and opens the name box on it, as Explorer does.
pub(super) fn rename_new(name: Option<String>) {
    let Some(name) = name else { return };
    select_row(&name);
    let (list, i) = ST.with_borrow(|st| (st.list, st.rows.iter().position(|r| r.name.eq_ignore_ascii_case(&name))));
    if let Some(i) = i { unsafe { SetFocus(list); } put(list, LVM_EDITLABELW, i, 0); }
}

// A same-drive move can merge two trees one file at a time. Keep the shell's conflict
// dialogs and undo, but never wait for PerformOperations in the browser's message loop.

mod as_admin;
pub(crate) mod unblock;
mod folder;
pub(super) use folder::{folder_program, folder_program_label, switch_folder_program};
mod from_zip;
pub(super) use from_zip::{copy_paths, materialize, drag_taken_by_job, real_paths, taken, taken_out};
use from_zip::taken_by_job;
mod opening;
pub(super) use opening::{MOST, open_all, open_row};
mod admin_plan;
mod open;
pub(crate) use admin_plan::{cmd_quote, read_link_info};
pub(crate) use open::{ComGuard, is_lnk, link_runas, run_admin, run_admin_in, shell_execute_path};
mod paste;
mod pasted;
mod shell_transfer;
pub(super) use pasted::{arrived, paste_here, show_pasted};
pub(super) use paste::*;
pub(crate) use shell_transfer::{AfterTransfer, DropTransfer, ShellTransferDone, cancel_external, external_done, finish_shell_transfer, register_external, start_fileop};

pub(super) fn in_zip() -> bool { zipx::split_zip(&cur_dir()).is_some() }

/// Whether the Rename key works on what the list shows. The rows of This PC, Network and Home are no files of theirs, but
/// the hits of a search started there are.
pub(super) fn can_rename(dir: &Path) -> bool { (ui::searching() || !no_folder(dir)) && !in_zip() }

pub(super) fn warn(h: HWND, text: &str) {
    if text.trim().is_empty() { return; }
    unsafe { MessageBoxW(h, w(text).as_ptr(), w("WinRust Explorer").as_ptr(), MB_ICONWARNING) };
}

/// What to say when `path` did not open; `why`: Windows' own words, if there are any.
pub(super) fn not_opened_text(path: &Path, why: &str) -> String {
    let header = trf!("rust_explorer.couldn_t_open", path.to_string_lossy());
    format!("{header}\n\n{why}").trim_end().to_string()
}

/// (archive, archive paths) when every one of `paths` is something inside one and the same .zip.
pub(super) fn zip_names(paths: &[PathBuf]) -> Option<(PathBuf, Vec<String>)> {
    let mut arc = None;
    let mut names = vec![];
    for p in paths {
        let (a, inner) = zipx::split_zip(p).filter(|(_, i)| !i.is_empty())?;
        if arc.get_or_insert_with(|| a.clone()) != &a { return None; }
        names.push(inner);
    }
    Some((arc?, names))
}

/// What activating a .zip file does (#1788): the user's default program when the folder menu's "Open .zip files with
/// the default app" option is on, its own window on the desktop, or the built-in viewer in a folder window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ZipOpen { Shell, NewWindow, Viewer }

pub(super) fn zip_open(desktop: bool, default_app: bool) -> ZipOpen {
    if default_app { ZipOpen::Shell } else if desktop { ZipOpen::NewWindow } else { ZipOpen::Viewer }
}

/// Enter / double click on a row.
pub(super) unsafe fn activate(h: HWND, p: PathBuf, is_dir: bool) {
    // a namespace row of the desktop (Recycle Bin, This PC, Control Panel, Network): desk_sys opens it, the rest of
    // this function only ever sees real files
    if activate_row(h, &p) { return; }
    // a file inside a zip: a real copy in the temp folder first
    if !is_dir && taken_by_job(h, std::slice::from_ref(&p), true) { return; }
    let p = match zip_names(std::slice::from_ref(&p)) {
        Some((arc, names)) if !is_dir => match materialize(&arc, &names) {
            Ok(mut v) => match v.pop() { Some(p) => p, None => return },
            Err(e) => return warn(h, &e),
        },
        _ => p,
    };
    // Opening and previewing never touch the Mark of the Web: Windows keeps its origin warning until the user picks
    // the explicit "Unblock" action in the item menu.
    let zip = (!is_dir && jobs::is_archive(&p) && p.is_file()).then(|| zip_open(desk(), zip_default_app()));
    if is_bin(&p) { let _ = std::process::Command::new(env::current_exe().unwrap_or_default()).arg("--bin").spawn(); }
    else if is_dir && desk() { folder::open_desk_folder(h, p) }
    else if zip == Some(ZipOpen::NewWindow) { let _ = std::process::Command::new(env::current_exe().unwrap_or_default()).arg(p).spawn(); }
    else if is_dir && unc_server(&p).is_some() { open_path(h, p) } // a computer: its shares are read, and a password asked for, on a worker
    else if is_dir { go(h, p) }
    else if sh::is_portable(&p) { let _ = sh::open_portable(h, &p); } // a file on a phone: the shell copies it out and opens it
    else if zip == Some(ZipOpen::Viewer) { load(h, p) } // a zip opens like a folder (on the desktop: in its own window, above, #738); "Extract here" is in its menu
    else if let Some(exe) = tool("photoview").filter(|exe| is_pic(&p) && photo_order::is_default_viewer(&p, exe)) {
        winrust_common::files::add_to_recent(&p);
        photo_order::launch(&exe, &p);
    }
    else {
        if !is_dir && p.is_file() {
            winrust_common::files::add_to_recent(&p);
        }
        shell_open(h, p);
    }
}

/// Opens a file with the user's default program on a worker thread (a zip too, when the folder menu's option is on,
/// #1788). Shortcuts marked "Run as administrator" (`SLDF_RUNAS_USER`) use the Shell's runas verb so
/// elevation is preserved instead of running the unelevated `"open"` verb (#3106).
fn shell_open(h: HWND, p: PathBuf) {
    // On a worker: a handler can hold the call a long time (Media Player's "play" verb starts its COM
    // server, a phone or a slow network file), and the window's messages (right click, keys) must keep
    // running meanwhile. For regular files, "open" comes first: on Media Player's file types the default
    // verb is "play", a COM delegate that hands the file over through COM. Our Player only gets the file
    // as the argument of "open", so the default verb opened an empty Player and left the menu loop stuck.
    let hw = h as usize; // HWND is not Send
    let path = p;
    let (on_desk, request) = (desk(), wm::NETWORK_NAV.current());
    std::thread::spawn(move || unsafe {
        let _com = open::ComGuard::init_sta();
        let lnk = open::is_lnk(&path);
        let run_as = lnk && open::link_runas(&path);
        // a normal shortcut to a folder is that folder: Windows would open it in its own Explorer (#2455)
        let folder_target = (lnk && !run_as).then(|| link_path(&path).filter(|t| t.is_dir())).flatten();
        match open::plan_open(lnk, run_as, folder_target) {
            open::OpenPlan::Folder(dir) => {
                if on_desk { return folder::open_desk_folder(hw as HWND, dir); }
                let _ = wm::NET.post(hw as isize, (request, dir, Ok(())));
                return;
            }
            open::OpenPlan::RunAs => open::shell_execute_path(hw as HWND, &path, None, true),
            open::OpenPlan::Open => open::shell_execute_path(hw as HWND, &path, None, false),
        }
        // an unassociated file makes Windows show its "How do you want to open this file?" chooser, which lands partly off
        // screen without Explorer as the shell (#191): pull it back in, as the context menu's own dialogs already are
        sh::keep_on_screen(sh::top_windows());
    });
}

#[cfg(test)]
mod new_entry_tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("rx-new-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_get_numbers_after_the_first() {
        assert_eq!(new_entry_name("New folder", true, 1), "New folder");
        assert_eq!(new_entry_name("New folder", true, 2), "New folder (2)");
        assert_eq!(new_entry_name("New text document.txt", false, 3), "New text document (3).txt");
        assert_eq!(new_entry_name("v1.2", true, 2), "v1.2 (2)");
    }

    #[test]
    fn creating_skips_taken_names_without_touching_existing_files() {
        let d = temp_dir("taken");
        fs::write(d.join("New text document.txt"), "keep me").unwrap();
        fs::create_dir(d.join("New folder")).unwrap();
        let file = new_entry(&d, "New text document.txt", false).unwrap().unwrap();
        let folder = new_entry(&d, "New folder", true).unwrap().unwrap();
        assert_eq!(file, "New text document (2).txt");
        assert_eq!(folder, "New folder (2)");
        assert_eq!(fs::read_to_string(d.join("New text document.txt")).unwrap(), "keep me");
        assert!(d.join(&file).is_file() && fs::metadata(d.join(&file)).unwrap().len() == 0);
        assert!(d.join(&folder).is_dir());
        fs::write(d.join("New text document (2).txt"), "").unwrap();
        assert_eq!(new_entry(&d, "New text document.txt", false).unwrap().unwrap(), "New text document (3).txt");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_zip_opens_with_the_default_app_only_when_the_option_is_on() {
        assert_eq!(zip_open(false, false), ZipOpen::Viewer); // a folder window: the built-in viewer
        assert_eq!(zip_open(true, false), ZipOpen::NewWindow); // the desktop: in its own window (#738)
        assert_eq!(zip_open(false, true), ZipOpen::Shell); // "Open .zip files with the default app"
        assert_eq!(zip_open(true, true), ZipOpen::Shell);
    }

    #[test]
    fn zip_cleanup_keeps_edits_moved_documents_and_unfinished_extractions() {
        use std::time::{Duration, SystemTime};
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
        let d = temp_dir("edited");
        for name in ["123-0", "123-1", "123-2", "123-3"] {
            let dir = d.join(name);
            fs::create_dir_all(dir.join("sub")).unwrap();
            fs::write(dir.join("sub/a.txt"), "a").unwrap();
            if name != "123-2" { fs::write(dir.with_extension("done"), "").unwrap(); }
        }
        let now = SystemTime::now();
        let day = Duration::from_secs(86_400);
        let moved = d.join("123-0/sub/notes.txt");
        let edited = d.join("123-1/sub/a.txt");
        fs::write(d.join("notes.txt"), "only copy").unwrap();
        std::fs::File::options().write(true).open(d.join("notes.txt")).unwrap().set_modified(now - day).unwrap();
        fs::rename(d.join("notes.txt"), &moved).unwrap();
        // Make the directory change unambiguous even on a coarse filesystem clock.
        let later = now + Duration::from_secs(60);
        std::fs::File::options().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(moved.parent().unwrap()).unwrap().set_modified(later).unwrap();
        std::fs::File::options().write(true).open(&edited).unwrap().set_modified(later).unwrap();
        from_zip::clean_old(&d, now);
        assert!(d.join("123-3/sub/a.txt").exists());
        from_zip::clean_old(&d, now + day * 2);
        assert_eq!(fs::read_to_string(moved).unwrap(), "only copy");
        assert!(edited.exists() && d.join("123-2/sub/a.txt").exists());
        assert!(!d.join("123-3").exists() && !d.join("123-3.done").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_failed_creation_reports_the_reason() {
        let d = temp_dir("fail");
        let gone = d.join("missing");
        let err = new_entry(&gone, "New folder", true).unwrap_err();
        assert!(err.contains("New folder") && err.contains("missing"), "{err}");
        fs::remove_dir_all(&d).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_file_never_unblocks_it() {
        // The normal open path must not remove the Mark of the Web (`Zone.Identifier`): only the explicit Unblock
        // action calls `mark::unblock`. Keep this guard so a silent unblock cannot return to activate().
        let src = include_str!("mod.rs");
        let start = src.find("pub(super) unsafe fn activate").unwrap();
        let end = src[start..].find("\nfn shell_open(").unwrap() + start;
        let activate = &src[start..end];
        assert!(!activate.contains("unblock") && !activate.contains("Zone.Identifier"));
    }

    #[test]
    fn home_itself_has_no_properties_but_real_items_keep_their_verb() {
        assert!(!has_property_sheet(Path::new(HOME)));
        for path in [r"C:\Work", r"C:\Work\paper.txt", r"\\server\share", sh::PORTABLE] {
            assert!(has_property_sheet(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn f2_renames_the_hits_of_a_search_from_a_page_without_files() {
        for page in [THIS_PC, HOME, NETWORK] {
            ui::set_search(None);
            assert!(!can_rename(Path::new(page)), "{page}");
            ui::set_search(Some("report".into()));
            assert!(can_rename(Path::new(page)), "{page}");
        }
        ui::set_search(None);
        assert!(can_rename(Path::new(r"C:\Users")));
    }

    #[test]
    fn underline_mode_and_ex_style_match_windows_folder_options() {
        assert_eq!(underline_mode_from(false, Some(2), Some("yes")), UnderlineMode::None);
        assert_eq!(underline_mode_from(false, Some(3), Some("yes")), UnderlineMode::None);
        assert_eq!(underline_mode_from(true, Some(2), Some("yes")), UnderlineMode::Hot);
        assert_eq!(underline_mode_from(true, Some(3), None), UnderlineMode::All);
        assert_eq!(underline_mode_from(true, None, None), UnderlineMode::All);
        assert_eq!(underline_mode_from(true, Some(3), Some("yes")), UnderlineMode::All);
        assert_eq!(underline_mode_from(true, Some(3), Some("hover")), UnderlineMode::Hot);
        assert_eq!(underline_mode_from(true, Some(3), Some("no")), UnderlineMode::None);
        assert_eq!(underline_mode_from(true, Some(1), Some("yes")), UnderlineMode::None);
        assert!(!UnderlineMode::None.applies(true));
        assert!(UnderlineMode::Hot.applies(true) && !UnderlineMode::Hot.applies(false));
        assert!(UnderlineMode::All.applies(true) && UnderlineMode::All.applies(false));
        assert_eq!(single_click_ex_style(false, UnderlineMode::All), 0);
        assert_eq!(single_click_ex_style(true, UnderlineMode::None), LVS_EX_ONECLICKACTIVATE);
        assert_eq!(single_click_ex_style(true, UnderlineMode::Hot), LVS_EX_ONECLICKACTIVATE | LVS_EX_UNDERLINEHOT);
        assert_eq!(single_click_ex_style(true, UnderlineMode::All), LVS_EX_ONECLICKACTIVATE | LVS_EX_UNDERLINEHOT | LVS_EX_UNDERLINECOLD);
        assert!(is_single_click_setting_change(Some("")));
        assert!(is_single_click_setting_change(Some("ShellState")));
        assert!(is_single_click_setting_change(Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\IconUnderline")));
        assert!(is_single_click_setting_change(Some(r"Software\Microsoft\Internet Explorer\Main")));
        assert!(!is_single_click_setting_change(None));
        assert!(!is_single_click_setting_change(Some("Environment")));
    }
}
