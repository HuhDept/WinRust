//! Code shared by the WinRust programs: the language switch (`tr!`, `trf!`, `lang!`, `en!`), the NTFS MFT reader, Win+D.
//! Use it with `#[macro_use] extern crate winrust_common;` at the crate root.
//!
//! The language of %ProgramData%\WinRust\lang.txt ("en", "ru", "ja", "pt", "zh", ..., "uk", written by the language list in the
//! installer and in rust-settings); until one is picked, the Windows display language (English if untranslated).
//! Every program follows a switch live: the file is read again at most once a second, and the switch broadcasts the
//! "style changed" message (`style::msg()`, which makes windows repaint and re-read it at once).
use std::path::PathBuf;

#[macro_use]
pub mod locales;
mod i18n;
pub mod account;
pub mod adaptive_brightness;
#[cfg(feature = "audio")]
pub mod audio;
pub mod apps;
pub mod assoc;
pub mod backbuf;
pub mod bar_displays;
pub mod barmenu;
pub mod brightness;
pub mod bt;
pub mod calm;
pub mod crash;
pub mod desktop;
pub mod deskicons;
pub mod dev_updates;
pub mod dialog;
pub mod dpi;
#[cfg(feature = "dwrite")]
pub mod dwrite;
#[cfg(feature = "ui")]
pub mod ui;
pub mod eco;
pub mod edits;
pub mod fg;
pub mod files;
pub mod icons;
pub mod install;
pub mod ipv4_backup;
pub mod journal;
pub mod launch;
pub mod live_wallpaper;
pub mod mem;
pub mod mft;
pub use mft::{read as mft_read, runs as mft_runs};
pub mod mods;
pub mod numbers;
pub mod frames;
pub mod hdr;
pub mod motion;
pub mod msg;
pub mod night_light;
pub mod place;
pub mod plural;
pub mod photo_order;
pub mod window_memory;
pub mod policy;
pub mod portal;
pub mod power;
pub mod power_mode;
pub mod proc;
pub mod proxy;
pub mod quiet;
#[cfg(feature = "radios")]
pub mod radios;
#[cfg(feature = "radios")]
pub mod wifi;
pub mod reg;
pub mod content;
pub mod extract;
pub mod scrollbar;
pub mod search;
pub mod settings;
pub mod shell_block;
pub mod shortcuts;
pub mod startmenu;
pub mod startup;
pub mod storage;
pub mod store;
pub mod style;
pub mod tables;
pub mod terminal;
pub mod touch;
pub mod tweaks;
pub mod usage;
pub mod user_fs;
pub mod utf16;
pub mod svc;
pub mod version;
pub mod vulkan;
pub mod wallpaper;
pub mod window_list;
pub mod wintools;

/// Reading order and alignment of a `MessageBoxW`, to be OR-ed into its flags.
pub fn message_flags() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_RIGHT, MB_RTLREADING};
    if lang().is_rtl() { MB_RTLREADING | MB_RIGHT } else { 0 }
}

/// Let Windows lay out popup menus, including submenus and check marks, in reading order.
pub fn popup_layout() -> u32 {
    if lang().is_rtl() { windows_sys::Win32::UI::WindowsAndMessaging::TPM_LAYOUTRTL } else { 0 }
}

/// The arrow key `vk` as a view laid out from left to right should read it: in a mirrored window Left and Right
/// trade places, so each arrow still moves the way it points on screen. Not for moving a text caret.
///
/// # Safety
/// `hwnd` must be a valid window.
pub unsafe fn visual_arrow(hwnd: windows_sys::Win32::Foundation::HWND, vk: u16) -> u16 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LEFT, VK_RIGHT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, WS_EX_LAYOUTRTL};
    if !matches!(vk, VK_LEFT | VK_RIGHT) || unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_LAYOUTRTL == 0 {
        return vk;
    }
    if vk == VK_LEFT { VK_RIGHT } else { VK_LEFT }
}

/// Segoe's chevrons and back and forward arrows point along the layout: a mirrored DC moves them without turning
/// them, so they are swapped here.
///
/// # Safety
/// `dc` is a valid DC.
pub unsafe fn pointing(dc: windows_sys::Win32::Graphics::Gdi::HDC, glyph: &str) -> &str {
    use windows_sys::Win32::Graphics::Gdi::{GDI_ERROR, GetLayout, LAYOUT_RTL};
    let layout = unsafe { GetLayout(dc) };
    if layout == GDI_ERROR as u32 || layout & LAYOUT_RTL == 0 {
        return glyph;
    }
    match glyph {
        "\u{E76B}" => "\u{E76C}",
        "\u{E76C}" => "\u{E76B}",
        "\u{E72B}" => "\u{E72A}",
        "\u{E72A}" => "\u{E72B}",
        g => g,
    }
}

/// What to OR into a plain `DrawTextW` so that `text` reads the right way on `dc` in a right-to-left language.
/// On a mirrored DC the default is already right-to-left (`C:` would come out as `:C`), and `DT_RTLREADING` there
/// turns it back to left-to-right.
///
/// # Safety
/// `dc` must be a valid device context.
pub unsafe fn reading_order(dc: windows_sys::Win32::Graphics::Gdi::HDC, text: &str) -> u32 {
    use windows_sys::Win32::Graphics::Gdi::{DT_RTLREADING, GDI_ERROR, GetLayout, LAYOUT_RTL};
    if !lang().is_rtl() {
        return 0;
    }
    let layout = unsafe { GetLayout(dc) };
    let mirrored = layout != GDI_ERROR as u32 && layout & LAYOUT_RTL != 0;
    if text.chars().any(is_hebrew) != mirrored { DT_RTLREADING } else { 0 }
}

/// A value for a control that reads all its text from the right (a mirrored list view), marked so that one without
/// Hebrew stays as written: "150.0 GB", a date, "C:\\". Whoever reads it back removes U+200E.
pub fn ltr_value(text: &str) -> std::borrow::Cow<'_, str> {
    if lang().is_rtl() { marked(text) } else { text.into() }
}

fn marked(text: &str) -> std::borrow::Cow<'_, str> {
    // a word at each end holds its place by itself, and type-to-search in a list still finds it
    let lead = text.chars().next().is_some_and(|c| !c.is_alphabetic());
    let trail = text.chars().next_back().is_some_and(|c| !c.is_alphanumeric());
    if !(lead || trail) || text.chars().any(is_hebrew) {
        return text.into();
    }
    let (a, b) = (if lead { "\u{200E}" } else { "" }, if trail { "\u{200E}" } else { "" });
    format!("{a}{text}{b}").into()
}

#[test]
fn values_without_hebrew_keep_their_order() {
    assert_eq!(marked("150.0 GB"), "\u{200E}150.0 GB");
    assert_eq!(marked(r"C:\"), "C:\\\u{200E}");
    assert_eq!(marked("Service Control Manager"), "Service Control Manager");
    assert_eq!(marked("7 קבצים"), "7 קבצים");
    assert_eq!(marked(""), "");
}

/// The Hebrew block and its presentation forms.
pub(crate) fn is_hebrew(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}')
}
pub mod zip_temp;

pub use i18n::{Lang, lang, oem_to_utf8, reload_lang, set_lang};
pub use version::{build_ubr_at_least, win11, windows_build, windows_build_at_least, windows_version};
#[cfg(test)]
use i18n::file;

/// Console programs print the UI language, and Rust writes UTF-8: a console decodes those bytes with its output code page,
/// which is 936 on a Chinese Windows, so every non-ASCII line would come out as noise. Switch this window's output code
/// page to UTF-8. A pipe or a file is left alone: another program reads those bytes as UTF-8 anyway (rtaskmgr reads rs-du).
pub fn utf8_console() {
    use windows_sys::Win32::System::Console::{GetConsoleMode, GetStdHandle, SetConsoleOutputCP, STD_OUTPUT_HANDLE};
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0u32;
        if !h.is_null() && h != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE && GetConsoleMode(h, &mut mode) != 0 {
            SetConsoleOutputCP(65001);
        }
    }
}

/// Loads a Windows system DLL from System32 only, never from the current directory or PATH.
pub fn load_system_dll(name: &str) -> windows_sys::Win32::Foundation::HMODULE {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

/// wlanapi.dll exists. Windows Server without the Wireless LAN Service feature has none; topbar and rust-settings load it
/// only on first use (/DELAYLOAD in their build.rs) so they start there anyway (#390). Ask this before any Wlan* call:
/// a delay-loaded call into a missing DLL ends the process.
pub fn wlan_api() -> bool {
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| !load_system_dll("wlanapi.dll").is_null()) // stays loaded for the delay-load stubs
}

/// The installed rust-explorer.
pub fn file_manager() -> Option<PathBuf> {
    Some(PathBuf::from(launch::program_files_dir()).join(r"rust-explorer\rust-explorer.exe")).filter(|p| p.is_file())
}

/// Redirect Windows Explorer entry points only while the replacement is enabled.
pub fn replacement_file_manager() -> Option<PathBuf> {
    (reg::get_dword(r"HKCU\Software\rs-shell", "ReplaceExplorer") == Some(1)).then(file_manager).flatten()
}

/// "Show in folder": opens `path`'s folder with the file selected in the installed rust-explorer, else in Windows Explorer.
pub fn reveal(path: &str) {
    if path.trim().is_empty() {
        return;
    }
    match file_manager() {
        Some(rx) => { launch::executable_args(&rx, &["--select", path]); }
        None => { launch::explorer_select(path); }
    }
}

pub const THIS_PC: &str = "shell:MyComputerFolder";

pub fn is_this_pc_address(address: &str) -> bool {
    [THIS_PC, "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"]
        .iter().any(|known| address.eq_ignore_ascii_case(known))
}

/// Open the supported This PC address in the active replacement; leave other addresses alone.
pub fn open_this_pc(address: &str) -> bool {
    is_this_pc_address(address) && replacement_file_manager().is_some_and(|exe| launch::executable_args(&exe, &[THIS_PC]))
}

pub const RECYCLE_BIN: &str = "shell:RecycleBinFolder";

pub fn is_recycle_bin_address(address: &str) -> bool {
    [RECYCLE_BIN, "::{645FF040-5081-101B-9F08-00AA002F954E}", "shell:::{645FF040-5081-101B-9F08-00AA002F954E}"]
        .iter().any(|known| address.eq_ignore_ascii_case(known))
}

/// Open the Recycle Bin in the active replacement, which has a window of its own for it. Handed to explorer.exe the
/// address opens Windows Explorer's bin instead, and leaves an Explorer process behind on every click.
pub fn open_recycle_bin(address: &str) -> bool {
    is_recycle_bin_address(address) && replacement_file_manager().is_some_and(|exe| launch::executable_args(&exe, &[RECYCLE_BIN]))
}

/// `lang!()`: the current `Lang`. `cfg!(test)` is checked in the calling crate, so its unit tests keep their Russian expectations.
#[macro_export]
macro_rules! lang {
    () => {
        if cfg!(test) { $crate::Lang::Ru } else { $crate::lang() }
    };
}

/// `en!()`: true for English only.
#[macro_export]
macro_rules! en {
    () => {
        $crate::lang!() == $crate::Lang::En
    };
}

/// `dot!()`: true where the decimal separator is a dot (English, Japanese, Chinese); Russian and Portuguese use a comma.
#[macro_export]
macro_rules! dot {
    () => {
        matches!($crate::lang!(), $crate::Lang::En | $crate::Lang::Ja | $crate::Lang::Zh | $crate::Lang::ZhTw | $crate::Lang::Ko | $crate::Lang::Ar | $crate::Lang::He)
    };
}

/// `tr!("common.ok")`: compile-time checked lookup from `locales/*.toml` in the current language (ADR-0002).
#[macro_export]
macro_rules! tr {
    ($key:literal) => {
        $crate::locales::lookup($crate::lang!(), const { $crate::locales::key_or_panic($key) })
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn tests_run_in_russian() {
        assert_eq!(lang!(), super::Lang::Ru);
        assert_eq!(tr!("common_lib.task_manager"), "Диспетчер задач");
    }

    #[test]
    fn lang_codes() {
        use super::Lang;
        assert_eq!(Lang::parse(" pt-BR "), Lang::Pt);
        assert_eq!(Lang::parse("ZH-cn"), Lang::Zh);
        assert_eq!(Lang::parse("zh_Hans"), Lang::Zh);
        assert_eq!(Lang::Zh.next(), Lang::Cs);
        assert_eq!(Lang::Cs.next(), Lang::Es);
        assert_eq!(Lang::Es.next(), Lang::De);
        assert_eq!(Lang::De.next(), Lang::Fr);
        assert_eq!(Lang::Fr.next(), Lang::Tr);
        assert_eq!(Lang::Tr.next(), Lang::ZhTw);
        assert_eq!(Lang::ZhTw.next(), Lang::Ko);
        assert_eq!(Lang::Ko.next(), Lang::Uk);
        assert_eq!(Lang::Uk.next(), Lang::Ar);
        assert_eq!(Lang::Ar.next(), Lang::Pl);
        assert_eq!(Lang::Pl.next(), Lang::He);
        assert_eq!(Lang::He.next(), Lang::En);
        assert_eq!(Lang::parse("he-IL"), Lang::He);
        assert_eq!(Lang::parse("iw"), Lang::He);
        assert!(Lang::He.is_rtl() && !Lang::Ar.is_rtl() && !Lang::En.is_rtl());
        assert_eq!(Lang::parse("pl-PL"), Lang::Pl);
        assert_eq!(Lang::parse("ar-SA"), Lang::Ar);
        assert_eq!(Lang::parse("ar"), Lang::Ar);
        assert_eq!(Lang::parse("uk-UA"), Lang::Uk);
        assert_eq!(Lang::parse("uk"), Lang::Uk);
        assert_eq!(Lang::parse("ko-KR"), Lang::Ko);
        assert_eq!(Lang::parse("zh-TW"), Lang::ZhTw);
        assert_eq!(Lang::parse("tr"), Lang::Tr);
        assert_eq!(Lang::parse("fr"), Lang::Fr);
        assert_eq!(Lang::parse("de"), Lang::De);
        assert_eq!(Lang::parse("es"), Lang::Es);
        assert_eq!(Lang::parse("cs-CZ"), Lang::Cs);
        assert_eq!(Lang::parse("JA"), Lang::Ja);
        assert_eq!(Lang::parse("ru"), Lang::Ru);
        assert_eq!(Lang::parse("x"), Lang::En);
        assert_eq!(Lang::Pt.next(), Lang::Zh);
    }

    fn known_folder_program_files() -> String {
        use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath}};
        let mut p: *mut u16 = std::ptr::null_mut();
        assert_eq!(unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut p) }, 0);
        assert!(!p.is_null());
        let n = unsafe { (0..).take_while(|&i| *p.add(i) != 0).count() };
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        unsafe { CoTaskMemFree(p as *mut _) };
        s
    }

    fn known_folder_program_data() -> String {
        use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_ProgramData, SHGetKnownFolderPath}};
        let mut p: *mut u16 = std::ptr::null_mut();
        assert_eq!(unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramData, 0, std::ptr::null_mut(), &mut p) }, 0);
        assert!(!p.is_null());
        let n = unsafe { (0..).take_while(|&i| *p.add(i) != 0).count() };
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        unsafe { CoTaskMemFree(p as *mut _) };
        s
    }

    fn known_folder_windows() -> String {
        use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Windows, SHGetKnownFolderPath}};
        let mut p: *mut u16 = std::ptr::null_mut();
        assert_eq!(unsafe { SHGetKnownFolderPath(&FOLDERID_Windows, 0, std::ptr::null_mut(), &mut p) }, 0);
        assert!(!p.is_null());
        let n = unsafe { (0..).take_while(|&i| *p.add(i) != 0).count() };
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        unsafe { CoTaskMemFree(p as *mut _) };
        s
    }

    #[test]
    fn system_folders_ignore_bogus_environment() {
        let root = std::env::temp_dir().join(format!("winrust-system-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bogus_pf = root.join("ProgramFiles");
        let bogus_pd = root.join("ProgramData");
        let bogus_win = root.join("Windows");
        let make = |path: &std::path::Path, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        for rel in [
            r"rust-explorer\rust-explorer.exe",
            r"rust-settings\rust-settings.exe",
            r"rust-settings\rs-wallpaper.exe",
            r"rust-shortcuts\rust-shortcuts.exe",
            r"WinRust\WinRust.exe",
            r"WinRust\version.txt",
            r"rs-search\rs.exe",
            r"topbar\topbar.exe",
            r"winrust-files\rs-files.exe",
            r"rtaskmgr\rtaskmgr-win32.exe",
            r"photoview\photoview.exe",
            r"winrust-disk\wiztree.exe",
            r"wintools\wintools.exe",
            r"debloat\debloat.exe",
            r"purge\purge.exe",
            r"PowerShell\7\pwsh.exe",
            r"bogus-only\probe.exe",
        ] {
            make(&bogus_pf.join(rel), "decoy");
        }
        make(&bogus_pf.join(r"wiztree\wiztree.exe"), "WinRust Disk decoy");
        for rel in [
            r"WinRust\lang.txt",
            r"WinRust\profile.txt",
            r"WinRust\autopurge.txt",
            r"WinRust\style.txt",
            r"WinRust\shortcuts.txt",
            r"WinRust\update-state.txt",
            r"Microsoft\Windows\Start Menu\Programs\Startup\Probe.lnk",
        ] {
            make(&bogus_pd.join(rel), "game");
        }
        make(&bogus_win.join("explorer.exe"), "decoy");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "tests::system_folders_ignore_bogus_environment_child"])
            .env("WINRUST_TEST_BOGUS_PF", &bogus_pf)
            .env("WINRUST_TEST_BOGUS_PD", &bogus_pd)
            .env("WINRUST_TEST_BOGUS_WIN", &bogus_win)
            .status()
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert!(status.success(), "child test failed");
    }

    #[test]
    #[ignore = "run by system_folders_ignore_bogus_environment with bogus environment variables"]
    fn system_folders_ignore_bogus_environment_child() {
        use std::path::PathBuf;
        let real_pf = known_folder_program_files();
        let real_pd = known_folder_program_data();
        let real_win = known_folder_windows();
        let real_pf_path = PathBuf::from(&real_pf);
        let real_pd_path = PathBuf::from(&real_pd);
        let real_win_path = PathBuf::from(&real_win);
        let bogus_pf = PathBuf::from(std::env::var_os("WINRUST_TEST_BOGUS_PF").expect("bogus ProgramFiles"));
        let bogus_pd = PathBuf::from(std::env::var_os("WINRUST_TEST_BOGUS_PD").expect("bogus ProgramData"));
        let bogus_win = PathBuf::from(std::env::var_os("WINRUST_TEST_BOGUS_WIN").expect("bogus Windows"));
        // Windows ignores ProgramFiles changes passed through CreateProcess, so set the variables in this process.
        unsafe {
            std::env::set_var("ProgramFiles", &bogus_pf);
            std::env::set_var("ProgramData", &bogus_pd);
            std::env::set_var("SystemRoot", &bogus_win);
            std::env::set_var("windir", &bogus_win);
            std::env::remove_var("WINRUST_TEST_BOGUS_PF");
            std::env::remove_var("WINRUST_TEST_BOGUS_PD");
            std::env::remove_var("WINRUST_TEST_BOGUS_WIN");
            std::env::remove_var("WINRUST_TEST_ROOT");
            std::env::remove_var("WINRUST_SHORTCUTS");
            std::env::remove_var("APPDATA");
        }
        assert_eq!(std::env::var_os("ProgramFiles").as_deref(), Some(bogus_pf.as_os_str()));
        assert_eq!(std::env::var_os("ProgramData").as_deref(), Some(bogus_pd.as_os_str()));
        assert_eq!(std::env::var_os("SystemRoot").as_deref(), Some(bogus_win.as_os_str()));
        assert_eq!(std::env::var_os("windir").as_deref(), Some(bogus_win.as_os_str()));
        assert_ne!(real_pf_path, bogus_pf);
        assert_ne!(real_pd_path, bogus_pd);
        assert_ne!(real_win_path, bogus_win);
        assert_eq!(super::launch::program_files_dir(), real_pf);
        assert_eq!(super::launch::program_data_dir(), real_pd);
        assert_eq!(super::launch::windows_dir(), real_win);
        assert_eq!(super::launch::system_program("explorer.exe"), format!(r"{real_win}\explorer.exe"));
        assert_eq!(super::launch::system_program("pwsh"), format!(r"{real_pf}\PowerShell\7\pwsh.exe"));
        assert_eq!(super::install::home(), real_pf_path.join("WinRust"));
        assert_eq!(super::install::self_exe(), real_pf_path.join(r"WinRust\WinRust.exe"));
        assert_eq!(super::install::version_file(), real_pf_path.join(r"WinRust\version.txt"));
        assert_eq!(super::install::settings_exe(), real_pf_path.join(r"rust-settings\rust-settings.exe"));
        assert_eq!(super::install::update_state_file(), real_pd_path.join(r"WinRust\update-state.txt"));
        assert_eq!(
            super::install::component_exe_paths("rust-settings"),
            vec![real_pf_path.join(r"rust-settings\rust-settings.exe"), real_pf_path.join(r"rust-settings\rs-wallpaper.exe")]
        );
        assert_eq!(super::install::installed_components(), super::install::installed_components_in(&real_pf_path));
        assert_eq!(super::style::data_dir(), Some(real_pd_path.join("WinRust")));
        assert_eq!(super::style::data_file("style.txt"), Some(real_pd_path.join(r"WinRust\style.txt")));
        assert_eq!(super::mem::auto_file(), Some(real_pd_path.join(r"WinRust\autopurge.txt")));
        assert_eq!(super::file(), Some(real_pd_path.join(r"WinRust\lang.txt")));
        assert_eq!(super::file_manager(), Some(real_pf_path.join(r"rust-explorer\rust-explorer.exe")).filter(|p| p.is_file()));
        assert_eq!(
            super::apps::own_start_menus(),
            vec![format!(r"{}\microsoft\windows\start menu\programs\", real_pd.trim_end_matches('\\').to_lowercase())]
        );
        assert_eq!(super::startup::Scope::HklmStartupFolder.folder_path(), Some(real_pd_path.join(r"Microsoft\Windows\Start Menu\Programs\Startup")));
        assert_eq!(super::shortcuts::file(), Some(real_pd_path.join(r"WinRust\shortcuts.txt")));
        assert_eq!(super::shortcuts::program_file(r"wiztree\wiztree.exe"), real_pf_path.join(r"wiztree\wiztree.exe"));
        assert!(!super::shortcuts::pf(r"bogus-only\probe.exe"), "bogus ProgramFiles probe must not be found");
        assert_eq!(super::shortcuts::pf(r"rust-explorer\rust-explorer.exe"), real_pf_path.join(r"rust-explorer\rust-explorer.exe").is_file());
        let installed = real_pf_path.join(r"rust-shortcuts\rust-shortcuts.exe");
        let beside = std::env::current_exe().ok().map(|e| e.with_file_name("rust-shortcuts.exe"));
        assert_eq!(super::shortcuts::tool_exe(), [Some(installed), beside].into_iter().flatten().find(|p| p.is_file()));
        assert_eq!(super::eco::profile_file(), Some(real_pd_path.join(r"WinRust\profile.txt")));
        assert_eq!(super::shell_block::noop_debugger(), format!(r"{real_win}\System32\systray.exe"));
        let own = real_pf_path.join("rust-settings").join("rust-settings.exe");
        assert_eq!(super::settings::own_exe(), own.is_file().then_some(own.clone()));
        assert_eq!(super::settings::rust_explorer_exe(), real_pf_path.join(r"rust-explorer\rust-explorer.exe"));
        #[cfg(feature = "apps")]
        assert_eq!(super::apps::start_menu_bases(), vec![real_pd_path]);
    }

    #[test]
    fn the_recycle_bin_is_known_by_its_shell_name_and_its_clsid() {
        for bin in [super::RECYCLE_BIN, "SHELL:recyclebinfolder", "::{645ff040-5081-101b-9f08-00aa002f954e}", "shell:::{645FF040-5081-101B-9F08-00AA002F954E}"] {
            assert!(super::is_recycle_bin_address(bin), "{bin}");
        }
        for other in [super::THIS_PC, "shell:ControlPanelFolder", r"C:\$Recycle.Bin", ""] {
            assert!(!super::is_recycle_bin_address(other), "{other}");
        }
    }

    #[test]
    fn load_system_dll_loads_system32_and_rejects_missing() {
        let h = super::load_system_dll("kernel32.dll");
        assert!(!h.is_null(), "kernel32.dll must load from System32");
        unsafe { windows_sys::Win32::Foundation::FreeLibrary(h) };
        assert!(super::load_system_dll("no_such_winrust_dll_4106.dll").is_null());
    }
}
