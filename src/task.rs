//! Scheduled tasks through the Task Scheduler COM API (ITaskService): no hidden PowerShell or schtasks.exe children,
//! which antivirus heuristics read as malware persistence (#519, #546, #603).
use std::path::Path;
use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TASK_LOGON_SERVICE_ACCOUNT, TaskScheduler};
use windows::Win32::System::Variant::VARIANT;
use windows::core::BSTR;

#[path = "task_xml.rs"]
mod task_xml;
use task_xml::esc;
pub use task_xml::verify_logon_task_xml_with;

/// When a task starts.
#[derive(Clone, Copy, PartialEq)]
pub enum When {
    /// At the user's sign-in.
    Logon,
    /// Only when something runs it (rtaskmgr re-launching itself elevated): parallel instances allowed.
    OnDemand,
    /// Every hour at this minute (0-59) when a network is up; one missed while the PC was off runs after the start (the SYSTEM updater).
    /// Not a boot trigger: that one does not fire after a Fast Startup shutdown.
    Hourly(u64),
}

/// Who it runs as: a user's SID with their interactive token, or None for SYSTEM.
pub struct Task<'a> {
    pub name: &'a str,
    pub exe: &'a Path,
    pub args: &'a str,
    pub user: Option<&'a str>,
    pub highest: bool,
    pub when: When,
}

fn is_missing_task(code: u32) -> bool {
    matches!(code, 0x80070002 | 0x80070003) // HRESULT_FROM_WIN32: file/path not found
}

fn already_disabled(on: bool, code: u32) -> bool {
    !on && is_missing_task(code)
}

impl Task<'_> {
    /// The task definition. Normal priority (4): the default 7 gives every child Low I/O priority (#486).
    pub fn xml(&self) -> String {
        let user = self.user.map(esc);
        let triggers = match (self.when, &user) {
            (When::Logon, Some(u)) => format!("<LogonTrigger><UserId>{u}</UserId></LogonTrigger>"),
            (When::Logon, None) => "<LogonTrigger/>".into(),
            (When::OnDemand, _) => String::new(),
            (When::Hourly(minute), _) => format!("<TimeTrigger><Repetition><Interval>PT1H</Interval></Repetition><StartBoundary>2000-01-01T00:{minute:02}:00</StartBoundary></TimeTrigger>"),
        };
        let principal = match &user {
            Some(u) => format!("<UserId>{u}</UserId><LogonType>InteractiveToken</LogonType>"),
            // no LogonType: the XML schema has no ServiceAccount value, Task Scheduler rejects it (0x80041318)
            None => "<UserId>S-1-5-18</UserId>".into(),
        };
        let level = if self.highest { "HighestAvailable" } else { "LeastPrivilege" };
        let (instances, limit, extra) = match self.when {
            When::OnDemand => ("Parallel", "PT0S", ""),
            When::Logon => ("IgnoreNew", "PT0S", ""),
            When::Hourly(_) => ("IgnoreNew", "PT2H", "<StartWhenAvailable>true</StartWhenAvailable><RunOnlyIfNetworkAvailable>true</RunOnlyIfNetworkAvailable>"),
        };
        let args = if self.args.is_empty() { String::new() } else { format!("<Arguments>{}</Arguments>", esc(self.args)) };
        format!(
            r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Triggers>{triggers}</Triggers><Principals><Principal id="Author">{principal}<RunLevel>{level}</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>{instances}</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>{limit}</ExecutionTimeLimit><Priority>4</Priority>{extra}</Settings><Actions Context="Author"><Exec><Command>{}</Command>{args}</Exec></Actions></Task>"#,
            esc(&self.exe.to_string_lossy())
        )
    }

    /// Creates or replaces the task in the root folder.
    pub fn register(&self) -> Result<(), String> {
        register_xml(self.name, &self.xml(), self.user)
    }
}

/// Registers or replaces a root-folder task from its XML definition.
pub fn register_xml(name: &str, xml: &str, user_sid: Option<&str>) -> Result<(), String> {
    let logon = if user_sid.is_some() { TASK_LOGON_INTERACTIVE_TOKEN } else { TASK_LOGON_SERVICE_ACCOUNT };
    let v = VARIANT::default();
    unsafe { root()?.RegisterTask(&BSTR::from(name), &BSTR::from(xml), TASK_CREATE_OR_UPDATE.0, &v, &v, logon, &v) }
        .map(|_| ())
        .map_err(|e| format!("task {name}: {e}"))
}

fn root() -> Result<ITaskFolder, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED); // already initialized on this thread (either model) is fine
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let v = VARIANT::default();
        s.Connect(&v, &v, &v, &v).map_err(|e| e.to_string())?;
        s.GetFolder(&BSTR::from("\\")).map_err(|e| e.to_string())
    }
}

/// Returns the registered task's XML, or `Ok(None)` when no such task exists.
pub fn task_xml(name: &str) -> Result<Option<String>, String> {
    match unsafe { root()?.GetTask(&BSTR::from(name)) } {
        Ok(t) => unsafe { t.Xml() }.map(|x| Some(x.to_string())).map_err(|e| format!("task {name}: {e}")),
        Err(e) if is_missing_task(e.code().0 as u32) => Ok(None),
        Err(e) => Err(format!("task {name}: {e}")),
    }
}

/// A logon task can survive the program it starts. Match the command as well as the task name.
pub fn launches(name: &str, exe: &Path) -> bool {
    let Ok(folder) = root() else { return false };
    let xml = unsafe { folder.GetTask(&BSTR::from(name)).and_then(|t| t.Xml()) };
    let command = format!("<Command>{}</Command>", esc(&exe.to_string_lossy()));
    xml.is_ok_and(|s| s.to_string().to_lowercase().contains(&command.to_lowercase()))
}

/// Pure evaluation backing [`inspect_task_for_exe`] and [`launches_enabled`]:
/// evaluates both COM `Enabled` and task-level `<Task><Settings><Enabled>` via `winrust_common::topbar_task`,
/// and matches `<Task><Actions><Exec><Command>` structurally against `exe`.
pub(crate) fn inspect_task_parts_for_exe(
    com_enabled: Option<bool>,
    xml: Option<&str>,
    exe: &Path,
) -> (winrust_common::topbar_task::TopbarTaskState, bool) {
    let state = winrust_common::topbar_task::classify_task_state(com_enabled, xml);
    let cmd_ok = xml.is_some_and(|s| task_xml::exec_command_matches(s, exe));
    (state, cmd_ok)
}

/// Queries a registered task's [`winrust_common::topbar_task::TopbarTaskState`] (combining COM `Enabled`,
/// task-level XML `<Settings><Enabled>`, and not-found vs inaccessible HRESULTs) together with whether its
/// structured `<Actions><Exec><Command>` points to `exe`.
pub fn inspect_task_for_exe(name: &str, exe: &Path) -> (winrust_common::topbar_task::TopbarTaskState, bool) {
    use winrust_common::topbar_task::{TopbarTaskState, classify_task_hresult};
    let Ok(folder) = root() else { return (TopbarTaskState::Inaccessible, false) };
    let task = match unsafe { folder.GetTask(&BSTR::from(name)) } {
        Ok(t) => t,
        Err(e) => return (classify_task_hresult(e.code().0 as u32), false),
    };
    let com_enabled = unsafe { task.Enabled() }.ok().map(|v| v == VARIANT_TRUE);
    let xml = unsafe { task.Xml() }.ok().map(|s| s.to_string());
    inspect_task_parts_for_exe(com_enabled, xml.as_deref(), exe)
}

/// Like [`launches`], and also checks both COM `Enabled` and task-level XML `<Settings><Enabled>` via
/// `winrust_common::topbar_task::classify_task_state` plus structured `<Task><Actions><Exec><Command>` matching,
/// so callers never kill a running process expecting a disabled, malformed, or unrelated task to restart it.
pub fn launches_enabled(name: &str, exe: &Path) -> bool {
    let (state, cmd_ok) = inspect_task_for_exe(name, exe);
    winrust_common::topbar_task::launch_action(false, state) == winrust_common::topbar_task::LaunchAction::RunTask
        && cmd_ok
}

/// Verifies a registered logon task's COM enabled flag and XML contract.
pub fn verify_logon_task(
    name: &str,
    exe: &Path,
    args: &str,
    user_sid: &str,
    matches_account: impl FnMut(&str, &str) -> bool,
) -> bool {
    let Ok(folder) = root() else { return false };
    let Ok(task) = (unsafe { folder.GetTask(&BSTR::from(name)) }) else { return false };
    let enabled = unsafe { task.Enabled() }.ok() == Some(VARIANT_TRUE);
    let Ok(xml) = (unsafe { task.Xml() }) else { return false };
    verify_logon_task_xml_with(&xml.to_string(), enabled, exe, args, user_sid, matches_account)
}

/// Starts a registered task now.
pub fn run(name: &str) -> Result<(), String> {
    unsafe { root()?.GetTask(&BSTR::from(name)).and_then(|t| t.Run(&VARIANT::default())) }.map(|_| ()).map_err(|e| format!("task {name}: {e}"))
}

/// Starts every enabled root-folder task whose name starts with `prefix`. Returns how many started.
pub fn run_prefix(prefix: &str) -> usize {
    let Ok(folder) = root() else { return 0 };
    let Ok(tasks) = (unsafe { folder.GetTasks(0) }) else { return 0 };
    let count = unsafe { tasks.Count() }.unwrap_or(0);
    let mut started = 0;
    for i in 1..=count {
        let Ok(t) = (unsafe { tasks.get_Item(&VARIANT::from(i)) }) else { continue };
        let Ok(name) = (unsafe { t.Name() }) else { continue };
        if !name.to_string().starts_with(prefix) {
            continue;
        }
        if unsafe { t.Enabled() }.ok() == Some(VARIANT_TRUE) && unsafe { t.Run(&VARIANT::default()) }.is_ok() {
            started += 1;
        }
    }
    started
}

/// Ends the running copies of a task: `delete` leaves them running (#1569).
pub fn stop(name: &str) -> Result<(), String> {
    unsafe { root()?.GetTask(&BSTR::from(name)).and_then(|t| t.Stop(0)) }.map_err(|e| format!("task {name}: {e}"))
}

/// Ends the running copies of a task when it exists; propagates all errors other than missing task.
pub fn stop_if_present(name: &str) -> Result<(), String> {
    match unsafe { root()?.GetTask(&BSTR::from(name)) } {
        Ok(t) => unsafe { t.Stop(0) }.map_err(|e| format!("task {name}: {e}")),
        Err(e) if is_missing_task(e.code().0 as u32) => Ok(()),
        Err(e) => Err(format!("task {name}: {e}")),
    }
}

/// Removes a task; a missing one is not an error worth reporting (callers ignore the result).
pub fn delete(name: &str) -> Result<(), String> {
    unsafe { root()?.DeleteTask(&BSTR::from(name), 0) }.map_err(|e| format!("task {name}: {e}"))
}

/// Removes a task when it exists; propagates all errors other than missing task.
pub fn delete_if_present(name: &str) -> Result<(), String> {
    match unsafe { root()?.DeleteTask(&BSTR::from(name), 0) } {
        Ok(()) => Ok(()),
        Err(e) if is_missing_task(e.code().0 as u32) => Ok(()),
        Err(e) => Err(format!("task {name}: {e}")),
    }
}

/// Queries a task's enabled state in one Task Scheduler call:
/// `Ok(None)` means genuinely missing; `Err` preserves query failures (access denied, RPC, etc.).
pub fn enabled_state(name: &str) -> Result<Option<bool>, String> {
    match unsafe { root()?.GetTask(&BSTR::from(name)) } {
        Ok(t) => unsafe { t.Enabled() }
            .map(|v| Some(v == VARIANT_TRUE))
            .map_err(|e| format!("task {name}: {e}")),
        Err(e) if is_missing_task(e.code().0 as u32) => Ok(None),
        Err(e) => Err(format!("task {name}: {e}")),
    }
}

/// Enables or disables a task without changing its definition.
pub fn set_enabled(name: &str, on: bool) -> Result<(), String> {
    match unsafe { root()?.GetTask(&BSTR::from(name)) } {
        Ok(t) => unsafe { t.SetEnabled(if on { VARIANT_TRUE } else { VARIANT_FALSE }) },
        Err(e) if already_disabled(on, e.code().0 as u32) => Ok(()),
        Err(e) => Err(e),
    }.map_err(|e| format!("task {name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SID: &str = "S-1-5-21-1037524373-2121690234-2342678715-1001";
    const EXE: &str = r"C:\Program Files\rust-explorer\rs-shell.exe";

    fn match_sid(raw: &str, want: &str) -> bool {
        raw.eq_ignore_ascii_case(want)
    }

    #[test]
    #[ignore = "creates a real scheduled task of the current user for a moment"]
    fn a_deleted_task_leaves_its_program_running_and_stop_ends_it() {
        let who = std::process::Command::new("whoami").args(["/user", "/fo", "csv", "/nh"]).output().unwrap();
        let sid = String::from_utf8_lossy(&who.stdout).trim().rsplit(',').next().unwrap().trim_matches('"').to_string();
        let name = format!("WinRust-test-stop-{}", std::process::id());
        let exe = std::env::temp_dir().join(format!("{name}.exe"));
        std::fs::copy(r"C:\Windows\System32\ping.exe", &exe).unwrap();
        let running = |want: bool| (0..50).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::OpenOptions::new().write(true).open(&exe).is_err() == want
        });
        let task = Task { name: &name, exe: &exe, args: "-n 60 127.0.0.1", user: Some(&sid), highest: false, when: When::OnDemand };
        let start = || task.register().and_then(|_| run(&name));
        let first = start().map(|_| running(true));
        let stopped = stop(&name).map(|_| running(false));
        let _ = delete(&name);
        let again = start().map(|_| running(true));
        let deleted = delete(&name).map(|_| !running(false));
        let _ = std::process::Command::new("taskkill").args(["/f", "/im", &format!("{name}.exe")]).output();
        running(false);
        let _ = std::fs::remove_file(&exe);
        assert_eq!((first, stopped), (Ok(true), Ok(true)), "stop ends the program");
        assert_eq!((again, deleted), (Ok(true), Ok(true)), "delete alone does not");
    }

    /// TASK_VALIDATE_ONLY: Task Scheduler reads the definition and registers nothing.
    #[test]
    fn task_scheduler_accepts_the_hourly_definition() {
        use windows::Win32::System::TaskScheduler::TASK_VALIDATE_ONLY;
        let x = Task { name: "x", exe: Path::new(r"C:\x.exe"), args: "", user: None, highest: true, when: When::Hourly(59) }.xml();
        let v = VARIANT::default();
        let check = |x: &str| match unsafe { root().unwrap().RegisterTask(&BSTR::from("WinRust-test-validate"), &BSTR::from(x), TASK_VALIDATE_ONLY.0, &v, &v, TASK_LOGON_SERVICE_ACCOUNT, &v) } {
            Err(e) if e.code().is_err() => Err(e),
            _ => Ok(()),
        };
        assert_eq!(check(&x), Ok(()));
        assert!(check(&x.replace("PT1H", "hourly")).is_err(), "a broken definition is refused");
    }

    #[test]
    fn xml_escapes_and_picks_the_settings() {
        let t = Task { name: "x", exe: Path::new(r"C:\A & B\x.exe"), args: "--overlay", user: Some("S-1-5-21-1"), highest: false, when: When::Logon };
        let x = t.xml();
        assert!(x.contains(r"<Command>C:\A &amp; B\x.exe</Command><Arguments>--overlay</Arguments>"));
        assert!(x.contains("<LogonTrigger><UserId>S-1-5-21-1</UserId></LogonTrigger>"));
        assert!(x.contains("<LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel>"));
        assert!(x.contains("<Priority>4</Priority>"));
        let u = Task { name: "u", exe: Path::new(r"C:\u.exe"), args: "", user: None, highest: true, when: When::Hourly(7) }.xml();
        assert!(u.contains("<UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel>"));
        assert!(u.contains("<RunOnlyIfNetworkAvailable>true</RunOnlyIfNetworkAvailable>") && !u.contains("<Arguments>"));
        assert!(u.contains("<Interval>PT1H</Interval>") && u.contains("T00:07:00<") && u.contains("<ExecutionTimeLimit>PT2H</ExecutionTimeLimit>"));
        let d = Task { name: "d", exe: Path::new(r"C:\d.exe"), args: "", user: Some("S-1-5-21-1"), highest: true, when: When::OnDemand }.xml();
        assert!(d.contains("<Triggers></Triggers>") && d.contains("<MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>"));
    }

    #[test]
    fn verify_logon_task_accepts_generated_and_windows_exported_xml() {
        let exe = Path::new(EXE);
        let generated = Task { name: "rs-overlay", exe, args: "--overlay", user: Some(SID), highest: false, when: When::Logon }.xml();
        assert!(verify_logon_task_xml_with(&generated, true, exe, "--overlay", SID, match_sid));

        // Matches real Windows 11 Export-ScheduledTask output: RunLevel and Enabled omitted, trigger UserId as DOMAIN\user.
        let exported = format!(
            r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><URI>\rs-overlay</URI></RegistrationInfo>
  <Principals><Principal id="Author"><UserId>{SID}</UserId><LogonType>InteractiveToken</LogonType></Principal></Principals>
  <Settings><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries></Settings>
  <Triggers><LogonTrigger><UserId>PC\user</UserId></LogonTrigger></Triggers>
  <Actions Context="Author"><Exec><Command>{EXE}</Command><Arguments>--overlay</Arguments></Exec></Actions>
</Task>"#
        );
        let resolve = |raw: &str, want: &str| raw.eq_ignore_ascii_case(want) || (raw == r"PC\user" && want == SID);
        assert!(verify_logon_task_xml_with(&exported, true, exe, "--overlay", SID, resolve));
        assert!(!verify_logon_task_xml_with(&exported, true, exe, "--overlay", SID, match_sid));
    }

    #[test]
    fn verify_logon_task_rejects_missing_args_disabled_wrong_sid_trigger_and_level() {
        let exe = Path::new(EXE);
        let base = Task { name: "rs-overlay", exe, args: "--overlay", user: Some(SID), highest: false, when: When::Logon }.xml();
        assert!(!verify_logon_task_xml_with(&base, false, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace("<Priority>4</Priority>", "<Enabled>false</Enabled><Priority>4</Priority>"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace("<LogonTrigger>", "<LogonTrigger><Enabled>false</Enabled>"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace("<Arguments>--overlay</Arguments>", ""), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace("--overlay", "--other"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace(SID, "S-1-5-21-999"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace(&format!("<LogonTrigger><UserId>{SID}</UserId></LogonTrigger>"), "<LogonTrigger/>"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace(&format!("<LogonTrigger><UserId>{SID}</UserId></LogonTrigger>"), "<TimeTrigger><StartBoundary>2000-01-01T00:00:00</StartBoundary></TimeTrigger>"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace("LeastPrivilege", "HighestAvailable"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace("InteractiveToken", "Password"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace(EXE, r"C:\Other\rs-shell.exe"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace("</Exec></Actions>", "</Exec><ComHandler><ClassId>{1}</ClassId></ComHandler></Actions>"), true, exe, "--overlay", SID, match_sid));
        assert!(!verify_logon_task_xml_with(&base.replace("<Arguments>--overlay</Arguments>", "<!-- <Arguments>--overlay</Arguments> -->"), true, exe, "--overlay", SID, match_sid));
    }

    #[test]
    fn verify_logon_task_handles_xml_entities_without_double_decoding() {
        let exe = Path::new(r"C:\A & B\rs-shell.exe");
        let xml = Task { name: "rs-overlay", exe, args: "--overlay", user: Some(SID), highest: false, when: When::Logon }.xml();
        assert!(verify_logon_task_xml_with(&xml, true, exe, "--overlay", SID, match_sid));
        assert_eq!(task_xml::unesc("&amp;lt;"), "&lt;");
        assert!(verify_logon_task_xml_with(&xml.replace(r"C:\A &amp; B\rs-shell.exe", r"&quot;C:\A &amp; B\rs-shell.exe&quot;"), true, exe, "--overlay", SID, match_sid));
    }

    #[test]
    fn launches_enabled_checks_com_and_xml_task_level_enabled_matching_topbar_task() {
        use winrust_common::topbar_task::TopbarTaskState;
        let exe = Path::new(r"C:\Program Files\topbar\topbar.exe");
        let generated = Task { name: "topbar", exe, args: "", user: Some(SID), highest: false, when: When::Logon }.xml();
        // Enabled via both COM and omitted task-level <Settings><Enabled>.
        assert_eq!(inspect_task_parts_for_exe(Some(true), Some(&generated), exe), (TopbarTaskState::Enabled, true));
        // Trigger-level disabled must NOT disable the task (matches common::topbar_task).
        let trig_disabled = generated.replace("<LogonTrigger>", "<LogonTrigger><Enabled>false</Enabled>");
        assert_eq!(inspect_task_parts_for_exe(Some(true), Some(&trig_disabled), exe), (TopbarTaskState::Enabled, true));
        // User-disabled via COM returns Disabled even if XML looks enabled.
        assert_eq!(inspect_task_parts_for_exe(Some(false), Some(&generated), exe), (TopbarTaskState::Disabled, true));
        // User-disabled via task-level <Settings><Enabled>false</Enabled> returns Disabled even if COM says true.
        let xml_disabled = generated.replace("<Priority>4</Priority>", "<Enabled>false</Enabled><Priority>4</Priority>");
        assert_eq!(inspect_task_parts_for_exe(Some(true), Some(&xml_disabled), exe), (TopbarTaskState::Disabled, true));
        let xml_zero = generated.replace("<Priority>4</Priority>", "<Enabled>0</Enabled><Priority>4</Priority>");
        assert_eq!(inspect_task_parts_for_exe(Some(true), Some(&xml_zero), exe), (TopbarTaskState::Disabled, true));
        // Inaccessible COM read or malformed XML never classifies as Enabled.
        assert_eq!(inspect_task_parts_for_exe(None, Some(&generated), exe), (TopbarTaskState::Inaccessible, true));
        assert_eq!(inspect_task_parts_for_exe(Some(true), None, exe), (TopbarTaskState::Inaccessible, false));
        assert_eq!(
            inspect_task_parts_for_exe(Some(true), Some("<Task><Settings><Enabled>false"), exe),
            (TopbarTaskState::Inaccessible, false)
        );
    }

    #[test]
    fn structured_command_matching_rejects_substrings_comments_and_non_exec_tags() {
        use winrust_common::topbar_task::TopbarTaskState;
        let exe = Path::new(r"C:\Program Files\topbar\topbar.exe");
        let base = Task { name: "topbar", exe, args: "", user: Some(SID), highest: false, when: When::Logon }.xml();

        // Case-insensitive, quoted, XML-entity-encoded, BOM-prefixed, and namespaced commands match.
        let quoted = base.replace(r"C:\Program Files\topbar\topbar.exe", r#"&quot;c:\program files\topbar\TOPBAR.EXE&quot;"#);
        assert_eq!(inspect_task_parts_for_exe(Some(true), Some(&quoted), exe), (TopbarTaskState::Enabled, true));
        let namespaced = "\u{feff}<t:Task xmlns:t=\"http://example\" note=\"a>b\"><t:Settings><t:Enabled>true</t:Enabled></t:Settings><t:Actions><t:Exec><t:Command>\"C:\\Program Files\\topbar\\topbar.exe\"</t:Command></t:Exec></t:Actions></t:Task>";
        assert_eq!(inspect_task_parts_for_exe(Some(true), Some(namespaced), exe), (TopbarTaskState::Enabled, true));
        let amp_exe = Path::new(r"C:\A & B\topbar.exe");
        let amp_xml = Task { name: "topbar", exe: amp_exe, args: "", user: Some(SID), highest: false, when: When::Logon }.xml();
        assert_eq!(inspect_task_parts_for_exe(Some(true), Some(&amp_xml), amp_exe), (TopbarTaskState::Enabled, true));

        // Partial path/suffix/prefix substrings, inline args, XML comments, and non-Exec tags are rejected.
        for bad in [
            base.replace(r"topbar.exe", r"topbar.exe.bak"),
            base.replace(r"topbar.exe", r"topbar.exe --flag"),
            base.replace(r"C:\Program Files\topbar\topbar.exe", r"C:\Evil\Program Files\topbar\topbar.exe"),
            base.replace(
                r"<Command>C:\Program Files\topbar\topbar.exe</Command>",
                r"<!-- <Command>C:\Program Files\topbar\topbar.exe</Command> --><Command>C:\Other\x.exe</Command>",
            ),
            r#"<Task><RegistrationInfo><Description><Command>C:\Program Files\topbar\topbar.exe</Command></Description></RegistrationInfo><Settings/><Actions><ComHandler><ClassId>{1}</ClassId></ComHandler></Actions></Task>"#.to_string(),
        ] {
            assert!(!task_xml::exec_command_matches(&bad, exe), "unexpected match for: {bad}");
        }
    }
}

#[test]
fn missing_task_only_satisfies_disable() {
    for code in [0x80070002, 0x80070003] {
        assert!(already_disabled(false, code));
        assert!(!already_disabled(true, code));
    }
    assert!(!already_disabled(false, 0x80070005));
    assert!(!already_disabled(false, 0x800706ba));
}
