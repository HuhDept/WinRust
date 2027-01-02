// purge              show what would be removed (nothing is modified)
// purge --apply      REMOVE it, for good (admin). There is no undo: only a log of what went is kept
// purge --ask        list, then ask to type YES before removing (what the topbar menu starts, in its own window)
// purge --all        (with --apply or --ask) also remove the apps people use every day (IN_USE): without it they stay
// purge --onedrive   (with --apply) also uninstall OneDrive      purge --edge   (with --apply) also try to uninstall Edge
//
// What Tiny11 cuts out of the image, done on a running system: bundled Store apps (installed and provisioned, so new
// users do not get them back) and the telemetry scheduled tasks. Never touched: the Store, Settings, the shell hosts,
// runtimes and everything in PROTECTED. Reinstalling an app means Store or winget; deleted tasks do not come back.
use std::{fs, io::Write, path::PathBuf, process::Command};
use winrust_common::{tweaks::TELEMETRY_TASKS, tr, trf};

/// Apps to remove: exact package names (case-insensitive), or publisher prefixes ending with '.' ("Disney.", "AmazonVideo.", "king.com.").
/// A publisher or brand word alone is not enough: "Facebook.Muse" and "Contoso.NetflixRemote" are unrelated apps (#2568, #2893).
const JUNK: &[&str] = &[
    "Clipchamp.Clipchamp", "Microsoft.BingNews", "Microsoft.BingWeather", "Microsoft.BingSearch", "Microsoft.Copilot",
    "Microsoft.Windows.Ai.Copilot.Provider", "Microsoft.549981C3F5F10", // Cortana
    "Microsoft.GamingApp", "Microsoft.XboxGameOverlay", "Microsoft.XboxGamingOverlay", "Microsoft.XboxSpeechToTextOverlay", "Microsoft.Xbox.TCUI",
    "Microsoft.GetHelp", "Microsoft.Getstarted", "Microsoft.MicrosoftOfficeHub", "Microsoft.Office.OneNote", "Microsoft.MicrosoftSolitaireCollection",
    "Microsoft.People", "Microsoft.PowerAutomateDesktop", "Microsoft.Todos", "Microsoft.WindowsAlarms", "microsoft.windowscommunicationsapps",
    "Microsoft.WindowsFeedbackHub", "Microsoft.WindowsMaps", "Microsoft.WindowsSoundRecorder", "Microsoft.YourPhone", "Microsoft.ZuneMusic",
    "Microsoft.ZuneVideo", "MicrosoftCorporationII.MicrosoftFamily", "MicrosoftCorporationII.QuickAssist", "MicrosoftTeams", "MSTeams",
    "Microsoft.OutlookForWindows", "Microsoft.Windows.DevHome", "MicrosoftWindows.Client.WebExperience", // Widgets
    "Microsoft.SkypeApp", "Microsoft.MixedReality.Portal", "Microsoft.Microsoft3DViewer", "Microsoft.Print3D", "Microsoft.Wallet",
    "SpotifyAB.SpotifyMusic", "Disney.", "AmazonVideo.", "king.com.",
    "4DF9E0F8.Netflix", "BytedancePte.Ltd.TikTok", "5319275A.Facebook", "Facebook.Facebook", "Facebook.Instagram", "Facebook.InstagramBeta",
    "7EE7776C.LinkedInforWindows", "9E2F88E3.TWITTER", "D5EA27B7.Duolingo-LearnLanguagesforFree", "Duolingo-LearnLanguagesforFree",
];

/// JUNK that many people use every day: it stays unless `--all` asks for it (#2568).
const IN_USE: &[&str] = &[
    "Microsoft.OutlookForWindows", "microsoft.windowscommunicationsapps", // Mail and Calendar
    "MicrosoftTeams", "MSTeams", "Microsoft.Todos", "Microsoft.Office.OneNote", "Microsoft.YourPhone", // Phone Link
    "MicrosoftCorporationII.QuickAssist", "Microsoft.PowerAutomateDesktop", "Microsoft.WindowsAlarms", "Microsoft.WindowsSoundRecorder",
    "Microsoft.ZuneMusic", "Microsoft.GamingApp", // Media Player, Xbox
];

/// Never removed, whatever JUNK says: removing these breaks Settings, Start, the Store, sign-in or other apps.
const PROTECTED: &[&str] = &[
    "Microsoft.WindowsStore", "Microsoft.StorePurchaseApp", "Microsoft.DesktopAppInstaller", "windows.immersivecontrolpanel",
    "Microsoft.Windows.ShellExperienceHost", "Microsoft.Windows.StartMenuExperienceHost", "MicrosoftWindows.Client.", "Microsoft.Windows.",
    "Microsoft.NET", "Microsoft.VCLibs", "Microsoft.UI.Xaml", "Microsoft.WindowsAppRuntime", "Microsoft.SecHealthUI", "Microsoft.AAD.BrokerPlugin",
    "Microsoft.AccountsControl", "Microsoft.LockApp", "Microsoft.XboxIdentityProvider", "Microsoft.GamingServices", "Microsoft.WindowsTerminal",
    "Microsoft.WindowsCalculator", "Microsoft.Paint", "Microsoft.ScreenSketch", "Microsoft.Windows.Photos", "Microsoft.WindowsNotepad",
];

fn starts(name: &str, list: &[&str]) -> bool {
    let n = name.to_lowercase();
    list.iter().any(|p| n.starts_with(&p.to_lowercase()))
}

/// Removable junk. "Microsoft.Windows." is protected as a whole, except the few items that are JUNK by their full name.
fn is_junk(name: &str) -> bool {
    let keep = starts(name, PROTECTED) && !starts(name, &["Microsoft.Windows.Ai.Copilot.Provider", "Microsoft.Windows.DevHome", "MicrosoftWindows.Client.WebExperience"]);
    let n = name.to_lowercase();
    !keep && JUNK.iter().any(|p| {
        let p = p.to_lowercase();
        if p.ends_with('.') { n.starts_with(&p) } else { n == p }
    })
}

enum Item {
    Appx { full: String, name: String },
    Prov { pkg: String, name: String },
}

impl Item {
    fn name(&self) -> &str {
        match self { Item::Appx { name, .. } | Item::Prov { name, .. } => name }
    }
}

/// What to remove and what stays: without `all`, the IN_USE apps stay.
fn split(items: Vec<Item>, all: bool) -> (Vec<Item>, Vec<Item>) {
    items.into_iter().partition(|i| all || !starts(i.name(), IN_USE))
}

fn resolve_program(prog: &str) -> String {
    winrust_common::launch::system_program(prog)
}

fn decode_output(bytes: &[u8]) -> String {
    std::str::from_utf8(bytes).map(str::to_owned).unwrap_or_else(|_| winrust_common::oem_to_utf8(bytes))
}

fn run(prog: &str, args: &[&str]) -> (bool, String, String) {
    match Command::new(resolve_program(prog)).args(args).env("PSModulePath", winrust_common::launch::system_modules()).output() {
        Ok(o) => (o.status.success(), decode_output(&o.stdout), decode_output(&o.stderr)),
        Err(e) => (false, String::new(), e.to_string()),
    }
}

fn ps(script: &str) -> (bool, String, String) {
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", script])
}

/// `appx|FullName|Name|NonRemovable` and `prov|PackageName|DisplayName` lines of the listing script.
fn parse(out: &str) -> Vec<Item> {
    let mut v = vec![];
    for l in out.lines().map(str::trim) {
        let f: Vec<&str> = l.split('|').collect();
        // a name with a quote would break out of the removal command: such a package is left alone
        if f.iter().any(|x| x.contains('\'')) {
            continue;
        }
        match f.as_slice() {
            ["appx", full, name, nonremovable] if *nonremovable != "True" && is_junk(name) => v.push(Item::Appx { full: full.to_string(), name: name.to_string() }),
            ["prov", pkg, name] if is_junk(name) => v.push(Item::Prov { pkg: pkg.to_string(), name: name.to_string() }),
            _ => {}
        }
    }
    v
}

fn found() -> Result<Vec<Item>, String> {
    let (ok, out, err) = ps(r#"Get-AppxPackage -AllUsers | ForEach-Object { "appx|$($_.PackageFullName)|$($_.Name)|$($_.NonRemovable)" }; Get-AppxProvisionedPackage -Online | ForEach-Object { "prov|$($_.PackageName)|$($_.DisplayName)" }"#);
    if !ok && out.trim().is_empty() {
        return Err(if err.trim().is_empty() { tr!("purge.cannot_list_apps").into() } else { err.trim().into() });
    }
    Ok(parse(&out))
}

fn task_exists(t: &str) -> bool {
    run("schtasks.exe", &["/Query", "/TN", t]).0
}

/// `%ProgramFiles(x86)%` as Windows reports it, not as the launcher environment says.
fn program_files_x86_dir() -> String {
    use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_ProgramFilesX86, SHGetKnownFolderPath}};
    let mut p: *mut u16 = std::ptr::null_mut();
    if unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFilesX86, 0, std::ptr::null_mut(), &mut p) } != 0 || p.is_null() {
        return r"C:\Program Files (x86)".into();
    }
    let n = unsafe { (0..).take_while(|&i| *p.add(i) != 0).count() };
    let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
    unsafe { CoTaskMemFree(p as *mut _) };
    s
}

fn onedrive_candidates() -> [PathBuf; 2] {
    let root = PathBuf::from(winrust_common::launch::windows_dir());
    [root.join("SysWOW64").join("OneDriveSetup.exe"), root.join("System32").join("OneDriveSetup.exe")]
}

fn onedrive_setup() -> Option<PathBuf> {
    onedrive_candidates().into_iter().find(|p| p.is_file())
}

fn edge_base_dir() -> PathBuf {
    PathBuf::from(program_files_x86_dir()).join(r"Microsoft\Edge\Application")
}

fn edge_setup() -> Option<PathBuf> {
    newest(fs::read_dir(edge_base_dir()).ok()?.flatten().map(|e| e.path()).filter(|d| d.join(r"Installer\setup.exe").is_file())).map(|d| d.join(r"Installer\setup.exe"))
}

/// The folder named by the highest version: by number, since as text "9" comes after "10".
fn newest(dirs: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    dirs.max_by_key(|d| d.file_name().and_then(|n| winrust_common::install::parse_ver(&n.to_string_lossy())))
}

fn log_dir() -> PathBuf {
    PathBuf::from(winrust_common::launch::program_data_dir()).join("winrust-purge")
}

fn plan(od: bool, edge: bool, all: bool) {
    println!("{}", tr!("purge.dry_run_nothing_is_removed"));
    match found() {
        Ok(items) => {
            let (items, stay) = split(items, all);
            for i in &items {
                match i {
                    Item::Appx { name, .. } => println!("{}", trf!("purge.app_installed", name = name)),
                    Item::Prov { name, .. } => println!("{}", trf!("purge.app_provisioned", name = name)),
                }
            }
            println!("{}", trf!("purge.app_entries_found", items.len()));
            let mut names: Vec<&str> = stay.iter().map(Item::name).collect();
            names.sort_unstable();
            names.dedup();
            for n in &names {
                println!("{}", trf!("purge.stays", n = n));
            }
            if !names.is_empty() {
                println!("{}", tr!("purge.people_often_use_these_apps"));
            }
        }
        Err(e) => println!("  {e}"),
    }
    for t in TELEMETRY_TASKS.iter().filter(|t| task_exists(t)) {
        println!("{}", trf!("purge.task", t = t));
    }
    if od {
        println!("{}", trf!("purge.onedrive", onedrive_setup().map_or(tr!("purge.not_present").to_string(), |p| p.display().to_string())));
    }
    if edge {
        println!("{}", trf!("purge.edge", edge_setup().map_or(tr!("purge.not_present").to_string(), |p| p.display().to_string())));
    }
}

fn apply(od: bool, edge: bool, all: bool) -> Result<(), String> {
    let dir = log_dir();
    fs::create_dir_all(&dir).map_err(|e| trf!("purge.run_as_admin", dir.display(), e))?;
    let mut log = fs::OpenOptions::new().create(true).append(true).open(dir.join("removed.txt")).map_err(|e| e.to_string())?;
    let mut failed = 0;
    let mut did = |what: String, (ok, stdout, stderr): (bool, String, String)| {
        println!("{}  {what}", if ok { tr!("purge.removed") } else { tr!("purge.failed") });
        if ok {
            let _ = writeln!(log, "{what}");
        } else {
            failed += 1;
            if let Some(detail) = failure_detail(&stdout, &stderr) { eprintln!("{what}: {detail}"); }
        }
    };
    for i in split(found()?, all).0 {
        match i {
            Item::Appx { full, name } => did(trf!("purge.app", name = name), ps(&format!("Remove-AppxPackage -Package '{full}' -AllUsers -ErrorAction Stop"))),
            Item::Prov { pkg, name } => did(trf!("purge.provisioned", name = name), ps(&format!("Remove-AppxProvisionedPackage -Online -PackageName '{pkg}' -ErrorAction Stop"))),
        }
    }
    for t in TELEMETRY_TASKS.iter().filter(|t| task_exists(t)) {
        did(trf!("purge.task_2", t = t), run("schtasks.exe", &["/Delete", "/TN", t, "/F"]));
    }
    if od {
        let _ = run("taskkill", &["/f", "/im", "OneDrive.exe"]);
        match onedrive_setup() {
            Some(p) => did("OneDrive".into(), run(&p.display().to_string(), &["/uninstall"])),
            None => println!("{}", tr!("purge.skip_onedrive_not_present")),
        }
    }
    if edge {
        match edge_setup() {
            // Windows only lets Edge go outside the EU when this value exists
            Some(p) => {
                let _ = run("reg", &["add", r"HKLM\SOFTWARE\Microsoft\EdgeUpdateDev", "/v", "AllowUninstall", "/t", "REG_SZ", "/d", "", "/f"]);
                did(tr!("purge.edge_best_effort_windows_may").into(), run(&p.display().to_string(), &["--uninstall", "--system-level", "--verbose-logging", "--force-uninstall"]))
            }
            None => println!("{}", tr!("purge.skip_edge_not_present")),
        }
    }
    println!("{}", trf!("purge.this_cannot_be_undone_a", dir.join("removed.txt").display()));
    if failed > 0 { Err(trf!("purge.item_s_failed", failed)) } else { Ok(()) }
}

fn failure_detail<'a>(stdout: &'a str, stderr: &'a str) -> Option<&'a str> {
    [stderr.trim(), stdout.trim()].into_iter().find(|s| !s.is_empty())
}

fn main() {
    winrust_common::launch::trust_env();
    winrust_common::utf8_console();
    let a: Vec<String> = winrust_common::launch::args().skip(1).collect();
    let has = |f: &str| a.iter().any(|x| x == f);
    let r = if has("--ask") {
        plan(has("--onedrive"), has("--edge"), has("--all"));
        print!("{}", tr!("purge.this_removes_the_apps_above"));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        let r = if line.trim() == "YES" { apply(has("--onedrive"), has("--edge"), has("--all")) } else { println!("{}", tr!("purge.nothing_removed")); Ok(()) };
        println!("{}", tr!("purge.press_enter_to_close"));
        let _ = std::io::stdin().read_line(&mut line);
        r
    } else if has("--apply") {
        apply(has("--onedrive"), has("--edge"), has("--all"))
    } else {
        plan(has("--onedrive"), has("--edge"), has("--all"));
        Ok(())
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_diagnostics_prefer_stderr_and_do_not_invent_a_reason() {
        assert_eq!(failure_detail("output", "access denied"), Some("access denied"));
        assert_eq!(failure_detail("failed", "  "), Some("failed"));
        assert_eq!(failure_detail("", ""), None);
        assert_eq!(decode_output("Ошибка".as_bytes()), "Ошибка");
    }

    #[test]
    fn junk_goes_and_the_system_stays() {
        for n in ["Microsoft.BingNews", "Clipchamp.Clipchamp", "Microsoft.ZuneMusic", "MicrosoftTeams", "king.com.CandyCrushSaga", "Microsoft.Windows.DevHome", "MicrosoftWindows.Client.WebExperience", "5319275A.Facebook", "Facebook.Facebook", "Facebook.InstagramBeta", "4DF9E0F8.Netflix", "BytedancePte.Ltd.TikTok", "7EE7776C.LinkedInforWindows", "AmazonVideo.PrimeVideo"] {
            assert!(is_junk(n), "{n}");
        }
        for n in ["Microsoft.WindowsStore", "windows.immersivecontrolpanel", "Microsoft.Windows.ShellExperienceHost", "Microsoft.Windows.StartMenuExperienceHost", "Microsoft.WindowsCalculator", "Microsoft.XboxIdentityProvider", "MicrosoftWindows.Client.CBS", "Microsoft.VCLibs.140.00", "Microsoft.Windows.Photos", "Facebook.Muse", "Contoso.NetflixRemote.Pro"] {
            assert!(!is_junk(n), "{n}");
        }
    }

    #[test]
    fn the_newest_edge_is_found_by_number() {
        let pick = |v: &[&str]| newest(v.iter().map(PathBuf::from));
        assert_eq!(pick(&["140.0.3485.54", "140.0.3485.9"]), Some("140.0.3485.54".into()));
        assert_eq!(pick(&["99.0.1.1", "100.0.0.0", "SetupMetrics"]), Some("100.0.0.0".into()));
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn third_party_exact_match_rejects_unrelated_apps() {
        for n in [
            "5319275A.Facebook", "Facebook.Facebook", "Facebook.InstagramBeta", "Facebook.Instagram",
            "4DF9E0F8.Netflix", "BytedancePte.Ltd.TikTok", "7EE7776C.LinkedInforWindows",
            "9E2F88E3.TWITTER", "9e2f88e3.twitter", "D5EA27B7.Duolingo-LearnLanguagesforFree",
            "Duolingo-LearnLanguagesforFree", "MicrosoftTeams", "MSTeams", "Disney.37853FC22B2CE",
        ] {
            assert!(is_junk(n), "{n}");
        }
        for n in [
            "Contoso.NetflixRemote", "Contoso.Netflix", "AnyDev.TwitterClient",
            "ThirdParty.FacebookDownloader", "Corp.LinkedInSync", "App.DuolingoCards",
            "Dev.TikTokHelper", "Other.MicrosoftTeamsHelper", "MicrosoftTeamsHelper",
            "Facebook.Muse", "Contoso.NetflixRemote.Pro", "Microsoft.PeopleExperienceHost",
        ] {
            assert!(!is_junk(n), "{n}");
        }
    }

    #[test]
    fn everyday_apps_stay_unless_all_is_asked_for() {
        let out = "appx|a|Microsoft.OutlookForWindows|False\nappx|b|MSTeams|False\nappx|c|Microsoft.BingNews|False\nprov|d|Microsoft.ZuneMusic\nprov|e|Microsoft.ZuneVideo\n";
        let names = |v: &[Item]| v.iter().map(|i| i.name().to_string()).collect::<Vec<_>>();
        let (go, stay) = split(parse(out), false);
        assert_eq!(names(&go), ["Microsoft.BingNews", "Microsoft.ZuneVideo"]);
        assert_eq!(names(&stay), ["Microsoft.OutlookForWindows", "MSTeams", "Microsoft.ZuneMusic"]);
        let (go, stay) = split(parse(out), true);
        assert_eq!((go.len(), stay.len()), (5, 0));
        // every entry is really JUNK: a typo here would leave an app out of the list without a word
        for n in IN_USE { assert!(is_junk(n), "{n}"); }
    }

    #[test]
    fn parses_listing_and_skips_nonremovable_and_quotes() {
        let out = "appx|Microsoft.BingNews_1_x64__8wekyb|Microsoft.BingNews|False\nappx|Microsoft.ZuneMusic_1|Microsoft.ZuneMusic|True\nprov|Clipchamp.Clipchamp_1|Clipchamp.Clipchamp\nprov|X'Y|Microsoft.BingNews\nappx|a|Microsoft.WindowsStore|False\n";
        assert_eq!(parse(out).len(), 2);
    }

    struct EnvGuard {
        key: &'static str,
        old: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, val: &str) -> Self {
            let old = std::env::var_os(key);
            unsafe { std::env::set_var(key, val) };
            Self { key, old }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.old {
                Some(v) => unsafe { std::env::set_var(self.key, v) },
                None => unsafe { std::env::remove_var(self.key) },
            }
        }
    }

    #[test]
    fn trusted_paths_ignore_env_vars() {
        let bogus_root = r"C:\winrust-bogus-systemroot";
        let bogus_x86 = r"C:\winrust-bogus-pfx86";
        let bogus_data = r"C:\winrust-bogus-programdata";
        let _g1 = EnvGuard::set("SystemRoot", bogus_root);
        let _g2 = EnvGuard::set("ProgramFiles(x86)", bogus_x86);
        let _g3 = EnvGuard::set("ProgramData", bogus_data);

        for (prog, suffix) in [
            ("powershell", r"\system32\windowspowershell\v1.0\powershell.exe"),
            ("schtasks.exe", r"\system32\schtasks.exe"),
            ("taskkill", r"\system32\taskkill.exe"),
            ("reg", r"\system32\reg.exe"),
        ] {
            let p = resolve_program(prog);
            assert!(!p.to_ascii_lowercase().starts_with(&bogus_root.to_ascii_lowercase()), "{p}");
            assert!(p.to_ascii_lowercase().ends_with(suffix), "{p}");
            assert!(std::path::Path::new(&p).is_file(), "{p}");
        }
        let full = r"C:\Custom\OneDriveSetup.exe";
        assert_eq!(resolve_program(full), full);

        let od = onedrive_candidates();
        assert!(!od[0].to_string_lossy().to_ascii_lowercase().starts_with(&bogus_root.to_ascii_lowercase()));
        assert!(od[0].to_string_lossy().to_ascii_lowercase().ends_with(r"\syswow64\onedrivesetup.exe"), "{}", od[0].display());
        assert!(od[1].to_string_lossy().to_ascii_lowercase().ends_with(r"\system32\onedrivesetup.exe"), "{}", od[1].display());

        let x86 = program_files_x86_dir();
        assert!(!x86.to_ascii_lowercase().starts_with(&bogus_x86.to_ascii_lowercase()), "{x86}");
        assert!(std::path::Path::new(&x86).is_dir(), "{x86}");
        let edge = edge_base_dir();
        assert!(!edge.to_string_lossy().to_ascii_lowercase().starts_with(&bogus_x86.to_ascii_lowercase()));
        assert!(edge.to_string_lossy().to_ascii_lowercase().ends_with(r"\microsoft\edge\application"), "{}", edge.display());

        let log = log_dir();
        assert!(!log.to_string_lossy().to_ascii_lowercase().starts_with(&bogus_data.to_ascii_lowercase()));
        assert!(log.parent().is_some_and(|p| p.is_dir()), "{}", log.display());
        assert!(log.to_string_lossy().to_ascii_lowercase().ends_with(r"\winrust-purge"), "{}", log.display());
    }
}
