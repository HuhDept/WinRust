//! Pure policy and task-level XML parsing for `topbar` startup (no Win32 or COM calls).

pub const TOPBAR_PAUSE_KEY: &str = r"HKLM\SOFTWARE\plugin-launcher\topbar-paused";
const ERROR_FILE_NOT_FOUND_HR: u32 = 0x8007_0002;
const ERROR_PATH_NOT_FOUND_HR: u32 = 0x8007_0003;
pub const SCHED_E_ALREADY_RUNNING: u32 = 0x8004_131F;
pub const SCHED_E_TASK_DISABLED: u32 = 0x8004_1326;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopbarTaskState {
    Enabled,
    Disabled,
    Missing,
    Inaccessible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    Paused,
    Disabled,
    Inaccessible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchAction {
    RunTask,
    DirectSpawn,
    Skip(SkipReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisabledPolicy {
    KeepDesktopOnly,
    FallbackToExplorer,
}

pub fn launch_action(paused: bool, task: TopbarTaskState) -> LaunchAction {
    if paused {
        return LaunchAction::Skip(SkipReason::Paused);
    }
    match task {
        TopbarTaskState::Enabled => LaunchAction::RunTask,
        TopbarTaskState::Missing => LaunchAction::DirectSpawn,
        TopbarTaskState::Disabled => LaunchAction::Skip(SkipReason::Disabled),
        TopbarTaskState::Inaccessible => LaunchAction::Skip(SkipReason::Inaccessible),
    }
}

pub fn run_error_action(hresult: u32) -> LaunchAction {
    // Task Scheduler returns S_OK with a null IRunningTask* (Err(Error::empty()) in windows-rs)
    // or SCHED_E_ALREADY_RUNNING when an IgnoreNew task is already running.
    if (hresult as i32) >= 0 || hresult == SCHED_E_ALREADY_RUNNING {
        return LaunchAction::RunTask;
    }
    if hresult == SCHED_E_TASK_DISABLED {
        return LaunchAction::Skip(SkipReason::Disabled);
    }
    if classify_task_hresult(hresult) == TopbarTaskState::Missing {
        LaunchAction::DirectSpawn
    } else {
        LaunchAction::Skip(SkipReason::Inaccessible)
    }
}

/// Checks whether DirectShell should fall back before spawning desktop/autostart (`Skipped`, or missing task with no `topbar.exe`).
pub fn precheck_blocks_direct_shell(action: LaunchAction, topbar_exists: bool) -> bool {
    match action {
        LaunchAction::Skip(_) => true,
        LaunchAction::DirectSpawn => !topbar_exists,
        LaunchAction::RunTask => false,
    }
}

pub fn disabled_policy(replace_or_direct_shell: bool) -> DisabledPolicy {
    if replace_or_direct_shell {
        DisabledPolicy::FallbackToExplorer
    } else {
        DisabledPolicy::KeepDesktopOnly
    }
}

/// Only genuine not-found HRESULTs mean the task does not exist; access/RPC/COM failures stay `Inaccessible`.
pub fn classify_task_hresult(code: u32) -> TopbarTaskState {
    if matches!(code, ERROR_FILE_NOT_FOUND_HR | ERROR_PATH_NOT_FOUND_HR) {
        TopbarTaskState::Missing
    } else {
        TopbarTaskState::Inaccessible
    }
}

pub fn classify_task_state(com_enabled: Option<bool>, xml: Option<&str>) -> TopbarTaskState {
    let xml_enabled = xml.and_then(parse_task_level_enabled);
    if com_enabled == Some(false) || xml_enabled == Some(false) {
        return TopbarTaskState::Disabled;
    }
    match (com_enabled, xml_enabled) {
        (Some(true), Some(true)) => TopbarTaskState::Enabled,
        _ => TopbarTaskState::Inaccessible,
    }
}

fn local_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

fn find_tag_end(xml: &str, from: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (off, b) in xml.as_bytes()[from..].iter().enumerate() {
        match (quote, *b) {
            (Some(q), c) if c == q => quote = None,
            (None, b'"' | b'\'') => quote = Some(*b),
            (None, b'>') => return Some(from + off),
            _ => {}
        }
    }
    None
}

/// Parses direct child elements `(local_name, body)` and rejects malformed/truncated markup.
fn child_tags(xml: &str) -> Result<Vec<(&str, &str)>, ()> {
    let mut out = Vec::new();
    let mut i = 0;
    let bytes = xml.as_bytes();
    while i < bytes.len() {
        let Some(rel) = xml[i..].find('<') else { break };
        let start = i + rel;
        if xml[start..].starts_with("<!--") {
            let end = xml[start + 4..].find("-->").ok_or(())?;
            i = start + 4 + end + 3;
            continue;
        }
        if xml[start..].starts_with("<![CDATA[") {
            let end = xml[start + 9..].find("]]>").ok_or(())?;
            i = start + 9 + end + 3;
            continue;
        }
        if xml[start..].starts_with("<?") {
            let end = xml[start + 2..].find("?>").ok_or(())?;
            i = start + 2 + end + 2;
            continue;
        }
        if xml[start..].starts_with("</") {
            return Err(());
        }
        let open_end = find_tag_end(xml, start + 1).ok_or(())?;
        let raw_header = xml[start + 1..open_end].trim();
        let self_closing = raw_header.ends_with('/');
        let header = raw_header.trim_end_matches('/').trim_end();
        let name = header.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or("");
        if name.is_empty() {
            return Err(());
        }
        let lname = local_name(name);
        if self_closing {
            out.push((lname, ""));
            i = open_end + 1;
            continue;
        }
        let body_start = open_end + 1;
        let mut depth = 1usize;
        let mut pos = body_start;
        let mut body_end = None;
        while pos < bytes.len() {
            let r = xml[pos..].find('<').ok_or(())?;
            let tag_at = pos + r;
            if xml[tag_at..].starts_with("<!--") {
                let e = xml[tag_at + 4..].find("-->").ok_or(())?;
                pos = tag_at + 4 + e + 3;
                continue;
            }
            if xml[tag_at..].starts_with("<![CDATA[") {
                let e = xml[tag_at + 9..].find("]]>").ok_or(())?;
                pos = tag_at + 9 + e + 3;
                continue;
            }
            if xml[tag_at..].starts_with("<?") {
                let e = xml[tag_at + 2..].find("?>").ok_or(())?;
                pos = tag_at + 2 + e + 2;
                continue;
            }
            let gt = find_tag_end(xml, tag_at + 1).ok_or(())?;
            let inner = xml[tag_at + 1..gt].trim();
            if let Some(close) = inner.strip_prefix('/') {
                if local_name(close.trim()) == lname {
                    depth -= 1;
                    if depth == 0 {
                        body_end = Some((tag_at, gt + 1));
                        break;
                    }
                }
            } else if !inner.ends_with('/') {
                let cname = local_name(inner.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or(""));
                if cname == lname {
                    depth += 1;
                }
            }
            pos = gt + 1;
        }
        let (end_at, next) = body_end.ok_or(())?;
        out.push((lname, &xml[body_start..end_at]));
        i = next;
    }
    Ok(out)
}

/// Evaluates only task-level `<Task><Settings><Enabled>` (never trigger-level `<Enabled>`).
/// Omitted `<Settings>` or `<Enabled>` defaults to `true`, matching Windows Task Scheduler semantics.
pub fn parse_task_level_enabled(xml: &str) -> Option<bool> {
    let stripped = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let root = child_tags(stripped).ok()?;
    let (_, task_body) = root.iter().find(|(n, _)| *n == "Task")?;
    let task_children = child_tags(task_body).ok()?;
    let Some((_, settings_body)) = task_children.iter().find(|(n, _)| *n == "Settings") else {
        return Some(true);
    };
    let settings = child_tags(settings_body).ok()?;
    let Some((_, raw_val)) = settings.iter().find(|(n, _)| *n == "Enabled") else {
        return Some(true);
    };
    let v = raw_val.trim();
    if v.eq_ignore_ascii_case("true") || v == "1" {
        Some(true)
    } else if v.eq_ignore_ascii_case("false") || v == "0" {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
