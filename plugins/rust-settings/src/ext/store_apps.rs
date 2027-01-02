//! Store apps of the Apps page: those Start lists and Windows lets this user remove. Like the bar's Start menu, they are read
//! and removed through PowerShell, for the current user only.

use super::apps::App;
use crate::sys::wide;
use std::{collections::HashMap, os::windows::process::CommandExt, process::Command, sync::{Mutex, atomic::{AtomicBool, Ordering::Relaxed}}};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{MB_DEFBUTTON2, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW}};

/// The last list read, so that opening the page again shows these apps at once.
static LAST: Mutex<Vec<App>> = Mutex::new(Vec::new());

/// One `family|IsFramework|NonRemovable|SignatureKind|Version|date|InstallLocation` line.
const LIST: &str = r#"Get-AppxPackage | ForEach-Object { $d = ''; try { $d = [IO.Directory]::GetCreationTime($_.InstallLocation).ToString('yyyyMMdd', [Globalization.CultureInfo]::InvariantCulture) } catch {}; "$($_.PackageFamilyName)|$($_.IsFramework)|$($_.NonRemovable)|$($_.SignatureKind)|$($_.Version)|$d|$($_.InstallLocation)" }"#;

/// A package family as Windows writes it. It goes into a command, so nothing else may be in it.
fn plain_family(s: &str) -> bool {
    s.contains('_') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// Runs `script` in a hidden Windows PowerShell: what it wrote, or Windows' reason for the failure.
fn powershell(script: &str) -> Result<String, String> {
    const NO_WINDOW_BELOW_NORMAL: u32 = 0x0800_0000 | 0x4000;
    let script = format!("$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new(); try {{ {script} }} catch {{ $_.Exception.Message; exit 1 }}");
    let out = Command::new(winrust_common::launch::system_program("powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .env("PSModulePath", winrust_common::launch::system_modules())
        .creation_flags(NO_WINDOW_BELOW_NORMAL)
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() { Ok(text) } else if text.is_empty() { Err(out.status.to_string()) } else { Err(text) }
}

/// The apps of `start` ((name, app id), what the Apps folder lists) whose package may go, by the lines of `LIST`. Frameworks,
/// parts of Windows and the Store itself stay out: without the Store nothing brings an app back. One row per package, named
/// after all its apps, because they go together.
fn listed(out: &str, start: &[(String, String)]) -> Vec<App> {
    let mut apps: HashMap<String, (Vec<&str>, &str)> = HashMap::new(); // by family: the names, the first app's id
    for (name, id) in start {
        let Some((family, _)) = id.split_once('!') else { continue };
        let e = apps.entry(family.to_lowercase()).or_insert((vec![], id));
        if !name.trim().is_empty() && !e.0.contains(&name.as_str()) {
            e.0.push(name);
        }
    }
    out.lines()
        .filter_map(|l| {
            let f: Vec<_> = l.trim().splitn(7, '|').collect();
            let [family, "False", fixed, kind, version, date, location] = f[..] else { return None };
            let low = family.to_lowercase();
            if fixed == "True" || kind == "System" || low.starts_with("microsoft.windowsstore_") || !plain_family(family) {
                return None;
            }
            let (names, id) = apps.get(&low)?;
            let name = if names.is_empty() { family.to_string() } else { names.join(", ") };
            Some(App {
                search_name: name.to_lowercase(),
                name,
                version: version.into(),
                uninstall: String::new(),
                store: Some(family.into()),
                date: date.into(),
                kb: 0,
                location: location.into(),
                icon: Some((format!("{}{id}", winrust_common::apps::ROW_PREFIX), 0)),
            })
        })
        .collect()
}

/// The Store apps now; None when Windows did not answer, which is not an empty list.
pub(super) fn read() -> Option<Vec<App>> {
    crate::com::hold_mta(); // for the Apps folder
    Some(listed(&powershell(LIST).ok()?, &winrust_common::apps::apps_folder()))
}

pub(super) fn last() -> Vec<App> {
    LAST.lock().unwrap().clone()
}

pub(super) fn keep(list: Vec<App>) {
    *LAST.lock().unwrap() = list;
}

/// Asks first (No has the focus), then removes the package `family` with the apps `name` for this user in a thread and reads
/// the list again. false: the user said no.
pub fn remove_store_app(owner: HWND, name: &str, family: String, done: impl Fn() + Send + 'static) -> bool {
    let question = trf!("rust_settings.uninstall_store_app", name);
    static ASKING: AtomicBool = AtomicBool::new(false); // a click still waiting when the question opens must not open another
    if ASKING.swap(true, Relaxed) {
        return false;
    }
    let answer = message(owner, &question, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND);
    ASKING.store(false, Relaxed);
    remove_if(answer, name, family, powershell, done, failed)
}

fn message(owner: HWND, text: &str, style: u32) -> i32 {
    unsafe { MessageBoxW(owner, wide(text).as_ptr(), wide("WinRust").as_ptr(), style) }
}

fn failed(name: &str, why: &str) {
    message(std::ptr::null_mut(), &trf!("rust_settings.could_not_uninstall", name, why), MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND);
}

/// `remove_store_app` after the question: nothing runs unless `answer` is an explicit Yes.
fn remove_if(answer: i32, name: &str, family: String, run: fn(&str) -> Result<String, String>, done: impl Fn() + Send + 'static, failed: fn(&str, &str)) -> bool {
    let name = name.to_string();
    super::cleanup::after_confirmation(answer, move || {
        if !plain_family(&family) {
            return false;
        }
        std::thread::spawn(move || match run(&format!("Get-AppxPackage | Where-Object {{ $_.PackageFamilyName -eq '{family}' }} | Remove-AppxPackage")) {
            Ok(_) => {
                LAST.lock().unwrap().retain(|a| a.store.as_ref() != Some(&family));
                super::read_programs(done);
            }
            Err(why) => failed(&name, &why),
        });
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(n, i)| (n.to_string(), i.to_string())).collect()
    }

    #[test]
    fn only_removable_apps_of_start_are_listed() {
        let out = "Microsoft.OutlookForWindows_8wekyb3d8bbwe|False|False|Developer|1.2026.1207.200|20270102|C:\\Program Files\\WindowsApps\\Olk\r\n\
            Lib_1|True|False|Store|1.0|20260101|C:\\L\r\nFixed_1|False|True|Store|1.0|20260101|C:\\F\r\nShell_1|False|False|System|1.0|20260101|C:\\S\r\n\
            Microsoft.WindowsStore_8wekyb3d8bbwe|False|False|Store|1.0|20260101|C:\\W\r\nHidden_1|False|False|Store|1.0|20260101|C:\\H\r\n\
            x';calc;'_1|False|False|Store|1.0|20260101|C:\\X\r\nShort_1|False|False|Store\r\nnoise";
        let apps = start(&[("Outlook", "Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows"), ("Lib", "Lib_1!A"), ("Fixed", "Fixed_1!A"),
            ("Shell", "Shell_1!A"), ("Store", "Microsoft.WindowsStore_8wekyb3d8bbwe!App"), ("X", "x';calc;'_1!A"), ("Short", "Short_1!A"),
            ("Outlook", "Microsoft.Office.OUTLOOK.EXE.15")]);
        let got = listed(out, &apps);
        assert_eq!(got.len(), 1, "{:?}", got.iter().map(|a| &a.name).collect::<Vec<_>>());
        let a = &got[0];
        assert_eq!((a.name.as_str(), a.version.as_str(), a.date.as_str()), ("Outlook", "1.2026.1207.200", "20270102"));
        assert_eq!(a.store.as_deref(), Some("Microsoft.OutlookForWindows_8wekyb3d8bbwe"));
        assert_eq!(a.icon, Some((r"shell:AppsFolder\Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows".into(), 0)));
        assert_eq!(a.location, r"C:\Program Files\WindowsApps\Olk");
    }

    #[test]
    fn apps_of_one_package_share_a_row() {
        let apps = start(&[("Mail", "Comms_1!mail"), ("Calendar", "Comms_1!calendar"), ("Mail", "comms_1!other")]);
        let got = listed("Comms_1|False|False|Store|1.0||", &apps);
        assert_eq!(got.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Mail, Calendar"]);
    }

    #[test]
    fn a_name_that_is_no_family_never_reaches_powershell() {
        for f in ["", "NoUnderscore", "a_b'; calc; '", "a_b c", "a_b\n"] {
            assert!(!plain_family(f), "{f:?}");
            assert!(!remove_if(6, "X", f.into(), |_| panic!("started"), || (), |_, _| ()));
        }
    }

    #[test]
    fn only_yes_removes_and_a_failure_is_told() {
        use std::{sync::atomic::{AtomicU32, Ordering::SeqCst}, time::Duration};
        static RUNS: AtomicU32 = AtomicU32::new(0);
        static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());
        fn run(s: &str) -> Result<String, String> {
            assert_eq!(s, "Get-AppxPackage | Where-Object { $_.PackageFamilyName -eq 'Olk_1' } | Remove-AppxPackage");
            RUNS.fetch_add(1, SeqCst);
            Err("in use".into())
        }
        let go = |answer| remove_if(answer, "Outlook", "Olk_1".into(), run, || (), |n, w| TOLD.lock().unwrap().push(format!("{n}: {w}")));
        for no in [7, 2, 0] { // No, Cancel (Escape, the cross), no box at all
            assert!(!go(no));
        }
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(RUNS.load(SeqCst), 0);
        assert!(go(6)); // Yes
        for _ in 0..100 {
            if !TOLD.lock().unwrap().is_empty() { break; }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!((RUNS.load(SeqCst), TOLD.lock().unwrap().clone()), (1, vec!["Outlook: in use".to_string()]));
    }

    /// Reads this PC's Store apps; changes nothing.
    #[test]
    #[ignore]
    fn live_store_apps() {
        let t = std::time::Instant::now();
        let list = read().expect("PowerShell answered");
        for a in &list {
            println!("{} | {} | {} | {:?}", a.name, a.version, a.date, a.store);
        }
        println!("{} apps in {:?}", list.len(), t.elapsed());
        assert!(!list.is_empty());
    }
}
