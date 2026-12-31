//! Run as administrator for an Apps folder entry. The entry's own shell verb decides: an AppContainer app has none.
use super::{Apartment, program_path};
use crate::apps::{ROW_PREFIX, is_app_id};
use windows::Win32::UI::Shell::{BHID_SFUIObject, CMF_NORMAL, CMINVOKECOMMANDINFO, GCS_VERBA, IContextMenu, IShellItem, SHCreateItemFromParsingName};
use windows::Win32::UI::WindowsAndMessaging::{HMENU, SW_SHOWNORMAL};
use windows::core::{PCSTR, PCWSTR, PSTR};

const TERMINALS: [&str; 2] = ["Microsoft.WindowsTerminal_8wekyb3d8bbwe", "Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe"];
const CMIC_MASK_NOASYNC: u32 = 0x100;

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// An app id worth asking about. A web link can hold a `!` too; only a drive letter may come before a `:`.
fn eligible(id: &str) -> bool {
    is_app_id(id) && id.split_once(':').is_none_or(|(drive, _)| drive.len() == 1)
}

/// The package family of a Windows Terminal entry. Its shell item has no working `runas` verb, so `wt.exe` of that
/// same edition is elevated, as topbar's Start does.
fn terminal(id: &str) -> Option<&'static str> {
    let (family, app) = id.split_once('!')?;
    TERMINALS.into_iter().find(|f| app.eq_ignore_ascii_case("App") && family.eq_ignore_ascii_case(f))
}

/// The program file behind a desktop app's entry. Never a package's private executable.
fn desktop_program(id: &str) -> Option<String> {
    if id.contains('!') { return None; }
    program_path(id).filter(|p| crate::launch::is_program(p) && !p.to_lowercase().contains(r"\windowsapps\"))
}

fn package_dir(family: &str) -> Option<std::path::PathBuf> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily};
    let fam = wide(family);
    let (mut count, mut len) = (0u32, 0u32);
    unsafe {
        GetPackagesByPackageFamily(fam.as_ptr(), &mut count, null_mut(), &mut len, null_mut());
        if count == 0 { return None; }
        let (mut names, mut buf) = (vec![null_mut::<u16>(); count as usize], vec![0u16; len as usize]);
        if GetPackagesByPackageFamily(fam.as_ptr(), &mut count, names.as_mut_ptr(), &mut len, buf.as_mut_ptr()) != 0 || count == 0 { return None; }
        let mut path = [0u16; 520];
        let mut plen = path.len() as u32;
        if GetPackagePathByFullName(names[0], &mut plen, path.as_mut_ptr()) != 0 { return None; }
        let end = path.iter().position(|&c| c == 0)?;
        Some(String::from_utf16_lossy(&path[..end]).into())
    }
}

/// The entry's context menu and the offset of its `runas` command. Call inside an [`Apartment`].
unsafe fn runas_verb(id: &str) -> Option<(IContextMenu, usize)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu};
    let address = wide(&format!("{ROW_PREFIX}{id}"));
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(address.as_ptr()), None).ok()?;
        let menu: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject).ok()?;
        let popup = CreatePopupMenu();
        if popup.is_null() { return None; }
        let result = menu.QueryContextMenu(HMENU(popup), 0, 1, 0x7fff, CMF_NORMAL);
        let command = if result.is_ok() {
            (0..(result.0 as usize & 0xffff)).find(|&offset| {
                let mut verb = [0u8; 64];
                menu.GetCommandString(offset, GCS_VERBA, None, PSTR(verb.as_mut_ptr()), verb.len() as u32).is_ok()
                    && verb[..6].eq_ignore_ascii_case(b"runas\0")
            })
        } else { None };
        DestroyMenu(popup);
        command.map(|offset| (menu, offset))
    }
}

fn runas_file(file: &str, args: &str) -> bool {
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
    let (verb, file, args_w) = (wide("runas"), wide(file), wide(args));
    unsafe {
        let mut ei: SHELLEXECUTEINFOW = std::mem::zeroed();
        ei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        ei.fMask = SEE_MASK_NOASYNC;
        ei.lpVerb = verb.as_ptr();
        ei.lpFile = file.as_ptr();
        if !args.is_empty() { ei.lpParameters = args_w.as_ptr(); }
        ei.nShow = SW_SHOWNORMAL.0;
        ShellExecuteExW(&mut ei) != 0
    }
}

/// Whether the Apps folder entry `id` can be started as administrator.
pub fn can_run_as_admin(id: &str) -> bool {
    if !eligible(id) { return false; }
    if let Some(family) = terminal(id) { return package_dir(family).is_some(); }
    let _com = Apartment::new();
    unsafe { runas_verb(id) }.is_some() || desktop_program(id).is_some()
}

/// Starts the Apps folder entry `id` as administrator, after the UAC prompt. Waits for the prompt: call it off the UI thread.
pub fn run_as_admin(id: &str) -> bool {
    if !eligible(id) { return false; }
    let _com = Apartment::new();
    if let Some(family) = terminal(id) {
        return package_dir(family).is_some_and(|dir| runas_file(&dir.join("wt.exe").to_string_lossy(), "-w new"));
    }
    if let Some((menu, offset)) = unsafe { runas_verb(id) } {
        // The offset belongs to the menu that listed the verb.
        let info = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            fMask: CMIC_MASK_NOASYNC,
            lpVerb: PCSTR(offset as *const u8),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        return unsafe { menu.InvokeCommand(&info) }.is_ok();
    }
    desktop_program(id).is_some_and(|p| runas_file(&p, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_keeps_its_edition() {
        assert_eq!(terminal("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"), Some(TERMINALS[0]));
        assert_eq!(terminal("microsoft.windowsterminalpreview_8wekyb3d8bbwe!app"), Some(TERMINALS[1]));
        assert_eq!(terminal("Other.Terminal_8wekyb3d8bbwe!App"), None);
        assert_eq!(terminal("Microsoft.WindowsTerminal_8wekyb3d8bbwe!Other"), None);
    }

    #[test]
    fn only_desktop_programs_fall_back_to_their_file() {
        assert_eq!(desktop_program(r"C:\Tools\x.exe").as_deref(), Some(r"C:\Tools\x.exe"));
        assert_eq!(desktop_program(r"C:\Docs\readme.txt"), None);
        assert_eq!(desktop_program(r"C:\Program Files\WindowsApps\Some.App_1.0_x64__abc\app.exe"), None);
        assert_eq!(desktop_program("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), None);
        assert!(!can_run_as_admin("https://example.com"));
        assert!(!can_run_as_admin("https://example.com/#!forum"));
        assert!(eligible(r"C:\Tools\x.exe") && eligible("Microsoft.Windows.ControlPanel"));
        assert!(!run_as_admin(r"C:\Docs\readme.txt"));
    }

    #[test]
    #[ignore = "inspect the local shell's verbs without launching anything"]
    fn inspect_apps_folder() {
        let _keep = Apartment::new();
        let ids: Vec<String> = super::super::apps_folder().into_iter().map(|(_, id)| id).filter(|id| eligible(id)).collect();
        let supported = ids.iter().filter(|id| can_run_as_admin(id)).count();
        eprintln!("{supported}/{} Apps folder entries offer runas", ids.len());
        assert!(!ids.is_empty());
    }
}
