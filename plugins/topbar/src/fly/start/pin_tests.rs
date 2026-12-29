//! Pin-to-catalog row matching (`pin_rows.rs`), including reading real `.lnk` files from disk.

use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

fn catalog_entry(name: &str, lnk: &str, target: &str, has_args: bool) -> AppEntry {
    let mut a = AppEntry::new(name.into(), wide(lnk), false);
    a.program = catalog::program(lnk, Some(&(target.to_lowercase(), has_args)));
    a
}

struct TempDir(std::path::PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn temp_dir(tag: &str) -> TempDir {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("topbar-pin-rows-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    TempDir(dir)
}

fn init_com() {
    // Like main_tests.rs: leave COM initialised on this worker thread (tests share threads).
    unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
}

fn save_shell_link(sl: &windows::Win32::UI::Shell::IShellLinkW, file: &std::path::Path) {
    use windows::{core::PCWSTR, Win32::System::Com::IPersistFile};
    let pf: IPersistFile = windows::core::Interface::cast(sl).unwrap();
    unsafe { pf.Save(PCWSTR(wide(&file.to_string_lossy()).as_ptr()), true).unwrap() };
}

fn write_exe_lnk(file: &std::path::Path, target: &str, args: &str) {
    use windows::{core::PCWSTR, Win32::{System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER}, UI::Shell::{IShellLinkW, ShellLink}}};
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        sl.SetPath(PCWSTR(wide(target).as_ptr())).unwrap();
        if !args.is_empty() {
            sl.SetArguments(PCWSTR(wide(args).as_ptr())).unwrap();
        }
        save_shell_link(&sl, file);
    }
}

/// A Store app's shortcut shape: only PKEY_AppUserModel_ID, no file path (`pins/store.rs`'s `write_link`).
fn write_aumid_lnk(file: &std::path::Path, aumid: &str) {
    use windows::{
        core::GUID,
        Win32::{
            Foundation::PROPERTYKEY,
            System::Com::{CoCreateInstance, StructuredStorage::PROPVARIANT, CLSCTX_INPROC_SERVER},
            UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink},
        },
    };
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        let ps: IPropertyStore = windows::core::Interface::cast(&sl).unwrap();
        let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
        ps.SetValue(&key, &PROPVARIANT::from(aumid)).unwrap();
        ps.Commit().unwrap();
        save_shell_link(&sl, file);
    }
}

#[test]
fn bar_pins_and_exe_pins_of_a_catalog_app_reuse_its_row() {
    let lnk = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Firefox.lnk";
    let exe = r"C:\Program Files\Mozilla Firefox\firefox.exe";
    let mut apps = vec![catalog_entry("Firefox", lnk, exe, false)];
    // a shortcut pinned from the bar lives in TaskBar's pin folder, not the Start menu folders
    let bar_pin = wide(r"C:\Users\june\AppData\Roaming\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\Firefox.lnk");
    assert_eq!(pin_row_index_in(&mut apps, &bar_pin, &exe.to_lowercase(), false, || panic!("must reuse catalog")), 0);
    assert_eq!(apps.len(), 1);
    assert!(apps[0].admin_eligible());
    assert_eq!(catalog_row_for(&apps, r"C:\Users\june\...\Firefox.lnk", &exe.to_lowercase(), false), Some(0));
    // a bare exe pin (Add to Start on an unpinned running window, or a dropped exe) likewise
    assert_eq!(pin_row_index_in(&mut apps, &wide(exe), &exe.to_lowercase(), false, || panic!("must reuse catalog")), 0);
    assert_eq!(apps.len(), 1);
}

#[test]
fn pins_with_arguments_or_other_targets_are_pin_only_and_never_admin() {
    let ff_exe = r"C:\Program Files\Mozilla Firefox\firefox.exe";
    let cmd_exe = r"C:\Windows\System32\cmd.exe";
    let mut apps = vec![
        catalog_entry("Firefox", r"C:\Start\Firefox.lnk", ff_exe, false),
        // the catalog shortcut itself has arguments, so program() leaves it empty
        catalog_entry("Developer Prompt", r"C:\Start\Dev.lnk", cmd_exe, true),
    ];
    // a pin with its own arguments keeps its own row (and click behaviour) and is never admin-eligible
    let work_pin = r"C:\Users\june\Firefox work.lnk";
    let at = pin_row_index_in(&mut apps, &wide(work_pin), &ff_exe.to_lowercase(), true, || "Firefox work".into());
    assert_eq!(at, 2);
    assert!(apps[at].pin_only && apps[at].path_str == work_pin);
    assert!(!apps[at].admin_eligible());
    assert_eq!(catalog_row_for(&apps, work_pin, &ff_exe.to_lowercase(), true), None);
    assert_eq!(pin_row_index_in(&mut apps, &wide(work_pin), &ff_exe.to_lowercase(), true, || panic!("reuse pin_only")), at);
    assert_eq!(apps.len(), 3);

    // a bare cmd.exe pin does not match the catalog prompt that passes arguments (its program is empty)
    assert_eq!(pin_row_index_in(&mut apps, &wide(cmd_exe), &cmd_exe.to_lowercase(), false, || "cmd".into()), 3);
    assert_eq!(catalog_row_for(&apps, cmd_exe, &cmd_exe.to_lowercase(), false), None);

    // an uncataloged exe is pin_only and not admin-eligible either
    let plain = wide(r"C:\Tools\portable.exe");
    let p_at = pin_row_index_in(&mut apps, &plain, r"c:\tools\portable.exe", false, || "Portable".into());
    assert!(!apps[p_at].admin_eligible());
    assert_eq!(catalog_row_for(&apps, r"C:\Tools\portable.exe", r"c:\tools\portable.exe", false), None);
}

#[test]
fn case_different_pins_match_catalog_rows_without_com_or_duplicates() {
    let lnk = "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Caf\u{e9} Tools.lnk";
    let mut apps = vec![catalog_entry("Caf\u{e9} Tools", lnk, "C:\\Apps\\Caf\u{e9}\\caf\u{e9}.exe", false)];
    let lower_w = wide(&lnk.to_lowercase());
    assert_eq!(pin_row_index(&mut apps, &lower_w, || panic!("same path in lower case reuses catalog")), 0);
    let non_ascii_case = wide("c:\\programdata\\microsoft\\windows\\start menu\\programs\\CAF\u{c9} TOOLS.LNK");
    assert_eq!(pin_row_index(&mut apps, &non_ascii_case, || panic!("non-ASCII case variant also reuses catalog")), 0);
    assert_eq!(apps.len(), 1);
    assert_eq!(catalog_row_for(&apps, &lnk.to_uppercase(), "", false), Some(0));
}

#[test]
fn real_lnks_resolve_targets_and_arguments_through_one_shared_resolver() {
    init_com();
    let dir = temp_dir("exe-lnk");
    let exe_path = dir.0.join("DemoApp.exe");
    std::fs::write(&exe_path, b"MZ").unwrap();
    let exe_str = exe_path.to_string_lossy().to_lowercase();
    let plain_lnk = dir.0.join("Plain.lnk");
    let args_lnk = dir.0.join("Args.lnk");
    write_exe_lnk(&plain_lnk, &exe_path.to_string_lossy(), "");
    write_exe_lnk(&args_lnk, &exe_path.to_string_lossy(), "-P work");
    let (plain_s, args_s) = (plain_lnk.to_string_lossy().into_owned(), args_lnk.to_string_lossy().into_owned());

    assert_eq!(pin_target(&plain_s), (exe_str.clone(), false));
    assert_eq!(pin_target(&args_s), (exe_str.clone(), true));
    assert_eq!(pins_io::resolved_pin_target(&plain_s), pin_target(&plain_s).0);
    assert_eq!(pins_io::resolved_pin_target(&args_s), pin_target(&args_s).0);

    let mut apps = vec![catalog_entry("DemoApp", r"C:\Start\DemoApp.lnk", &exe_path.to_string_lossy(), false)];
    assert_eq!(pin_row_index(&mut apps, &wide(&plain_s), || panic!("plain .lnk pin reuses catalog")), 0);
    assert_eq!(apps.len(), 1);
    let at = pin_row_index(&mut apps, &wide(&args_s), || "DemoApp work".into());
    assert!(at > 0 && apps[at].pin_only && !apps[at].admin_eligible());
    assert_eq!(apps[at].path_str, args_s);
}

#[test]
fn store_aumid_only_lnk_reuses_its_appsfolder_catalog_row() {
    init_com();
    let dir = temp_dir("aumid-lnk");
    let lnk_path = dir.0.join("Contoso Notes.lnk");
    write_aumid_lnk(&lnk_path, "Contoso.Notes_1abc!App");
    let lnk_s = lnk_path.to_string_lossy().into_owned();
    let w = wide(&lnk_s);
    // the premise: the shortcut carries no file target, only its AppUserModelID (`pins/store.rs`'s test)
    assert_eq!(unsafe { crate::lnk_target(&w) }, "");
    assert_eq!(unsafe { crate::lnk_aumid(&w) }, "Contoso.Notes_1abc!App");

    assert_eq!(pin_target(&lnk_s), (r"shell:appsfolder\contoso.notes_1abc!app".to_string(), false));
    assert_eq!(pins_io::resolved_pin_target(&lnk_s), r"shell:appsfolder\contoso.notes_1abc!app");
    assert!(pins_io::same_start_app(&lnk_s, r"shell:AppsFolder\Contoso.Notes_1abc!App"));

    let mut apps = vec![AppEntry::new("Contoso Notes".into(), wide(r"shell:AppsFolder\Contoso.Notes_1abc!App"), false)];
    assert!(apps[0].admin_eligible());
    assert_eq!(pin_row_index(&mut apps, &w, || panic!("Store pin reuses its catalog row")), 0);
    assert_eq!(apps.len(), 1);
    assert_eq!(catalog_row_for(&apps, &lnk_s, &pin_target(&lnk_s).0, false), Some(0));
    // a Store pin path not held by any row of APPS also resolves to the catalog's AppsFolder entry in the gate
    let gate_target = crate::fly::menus::admin_target_in(&apps, &lnk_s);
    assert_eq!(gate_target, Some((apps[0].path.clone(), apps[0].path_str.clone())));
    // and if APPS holds this pin as a non-eligible pin_only row instead, the gate refuses it (same as the row)
    let mut pin_only_apps = vec![apps[0].clone()];
    let mut only = AppEntry::new("Contoso Notes".into(), w, false);
    only.pin_only = true;
    pin_only_apps.push(only);
    assert!(crate::fly::menus::admin_target_in(&pin_only_apps, &lnk_s).is_none());
}

#[test]
fn admin_target_in_reads_real_lnks_and_never_borrows_targets_for_ineligible_rows() {
    init_com();
    let dir = temp_dir("admin-lnk");
    let write_lnk = |name: &str, target: &std::path::Path, args: &str| -> String {
        let file = dir.0.join(name);
        write_exe_lnk(&file, &target.to_string_lossy(), args);
        file.to_string_lossy().into_owned()
    };
    let exe_path = dir.0.join("DemoApp.exe");
    std::fs::write(&exe_path, b"MZ").unwrap();
    // a non-row path (Pinned grid pin) pointing at the catalog app's plain exe: resolves to the catalog .lnk
    let pin_lnk = write_lnk("Pin.lnk", &exe_path, "");
    // a real .lnk with its own arguments: refused
    let args_lnk = write_lnk("Args.lnk", &exe_path, "-P work");
    // loose / pin_search / pin_only rows in APPS pointing at the same argument-free target: all refused, so
    // "Run as administrator" never launches a different file than "Open" (and Ctrl+Shift+Enter agrees)
    let loose_lnk = write_lnk("Loose.lnk", &exe_path, "");
    let search_lnk = write_lnk("Search.lnk", &exe_path, "");
    let pinned_only_lnk = write_lnk("PinnedOnly.lnk", &exe_path, "");

    let catalog_lnk = r"C:\Start\DemoApp.lnk";
    let mut catalog = AppEntry::new("DemoApp".into(), wide(catalog_lnk), false);
    catalog.program = exe_path.to_string_lossy().to_lowercase();
    let mut search_row = AppEntry::new("DemoApp".into(), wide(&search_lnk), false);
    search_row.pin_search = true;
    let mut pinned_only_row = AppEntry::new("DemoApp".into(), wide(&pinned_only_lnk), false);
    pinned_only_row.pin_only = true;
    let apps = [
        catalog,
        AppEntry::new("Loose Demo".into(), wide(&loose_lnk), true),
        search_row,
        pinned_only_row,
    ];
    let gate = crate::fly::menus::admin_target_in;
    assert_eq!(gate(&apps, &pin_lnk), Some((wide(catalog_lnk), catalog_lnk.to_string())));
    assert!(gate(&apps, &args_lnk).is_none());
    assert!(gate(&apps, &loose_lnk).is_none());
    assert!(gate(&apps, &search_lnk).is_none());
    assert!(gate(&apps, &pinned_only_lnk).is_none());
}
