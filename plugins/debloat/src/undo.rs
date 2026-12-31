use crate::catalog::{Group, UPD_TASKS, WINGET_TASK, regs, services, upd_services};
use crate::hdd::{MmAgentFeature, all_hdd_regs, created_key_allowed, restore_created_key, restore_mmagent};
use crate::probe::{
    hosts_path, ps, psq, read_hosts, reg_set, run, starts_with_any, strip_block, undo_path,
    write_hosts,
};
use std::{
    fs,
    io,
    path::Path,
};
use winrust_common::{reg, tweaks::{TELEMETRY_TASKS, bg_regs, ntfs_regs, vbs_regs}, tr, trf};

mod task;

/// The left-margin marker of an undo line: eight columns in every language.
fn restored(ok: bool) -> &'static str {
    if ok {
        tr!("debloat.restored")
    } else {
        tr!("debloat.failed_2")
    }
}

pub(crate) enum UndoEntry<'a> {
    Service { name: &'a str, mode: &'a str },
    Registry { key: &'a str, value: &'a str, previous: &'a str },
    CreatedRegKey(&'a str),
    MmAgent { feature: MmAgentFeature, enabled: bool },
    EnableTask(&'a str),
    DeleteTask(&'a str),
    DefenderExclusion { kind: &'static str, value: &'a str },
    HostsBlock,
}

pub(crate) fn parse_undo_line(line: &str) -> Option<UndoEntry<'_>> {
    if line.contains('\0') {
        return None;
    }
    let fields: Vec<_> = line.split('|').collect();
    let present = |field: &str| !field.trim().is_empty();
    Some(match fields.as_slice() {
        ["svc", name, mode @ ("auto" | "delayed-auto" | "demand" | "disabled")] if present(name) => {
            UndoEntry::Service { name, mode }
        }
        ["reg", key, value, previous] if present(key) && present(value)
            && (*previous == "-" || previous.parse::<u32>().is_ok()) =>
        {
            UndoEntry::Registry { key, value, previous }
        }
        ["regkey", key] if present(key) => UndoEntry::CreatedRegKey(key),
        ["mmagent", feature, state @ ("true" | "false")] => {
            UndoEntry::MmAgent { feature: MmAgentFeature::parse(feature)?, enabled: *state == "true" }
        }
        ["task", name] if present(name) => UndoEntry::EnableTask(name),
        ["newtask", name] if present(name) => UndoEntry::DeleteTask(name),
        ["mpx", "path", value] if present(value) => UndoEntry::DefenderExclusion { kind: "Path", value },
        ["mpx", "proc", value] if present(value) => UndoEntry::DefenderExclusion { kind: "Process", value },
        ["hosts", "block"] => UndoEntry::HostsBlock,
        _ => return None,
    })
}

fn delete_saved_value(key: &str, value: &str) -> bool {
    let target = reg::user_path(key);
    if target != key {
        // A user's unloaded hive does not prove that the backed-up value is absent.
        let hive = target.splitn(3, '\\').take(2).collect::<Vec<_>>().join("\\");
        if !reg::exists(&hive, None) {
            return false;
        }
    }
    reg::delete_value(&target, value)
}

pub(crate) fn powershell_confirms_absence((ok, output): (bool, String)) -> bool {
    ok && output.trim() == "absent"
}

pub(crate) fn task_is_missing(path: &str, powershell: impl FnOnce(&str) -> (bool, String)) -> bool {
    let Some((folder, task)) = path.rsplit_once('\\') else { return false };
    if task.is_empty() {
        return false;
    }
    let folder = psq(if folder.is_empty() { r"\" } else { folder });
    let task = psq(task);
    // Ask for the exact task. Only file/path-not-found from the lookup proves absence.
    let script = format!(
        "$s=New-Object -ComObject Schedule.Service -ErrorAction Stop; $s.Connect(); \
         try {{ $null=$s.GetFolder({folder}).GetTask({task}) }} catch {{ \
             $e=$_.Exception; while ($null -ne $e) {{ \
                 if ($e.HResult -eq -2147024894 -or $e.HResult -eq -2147024893) {{ 'absent'; return }} \
                 $e=$e.InnerException \
             }}; throw \
         }}"
    );
    powershell_confirms_absence(powershell(&script))
}

pub(crate) fn restore_defender_exclusion(
    kind: &str,
    value: &str,
    mut powershell: impl FnMut(&str) -> (bool, String),
) -> bool {
    let value = psq(value);
    if powershell(&format!("Remove-MpPreference -ErrorAction Stop -Exclusion{kind} {value}")).0 {
        return true;
    }

    // A prior attempt can have removed it. A hidden or unverifiable list cannot prove absence.
    powershell_confirms_absence(powershell(&format!(
        "$p=Get-MpPreference -ErrorAction Stop; \
         if ($null -ne $p) {{ \
             $visibility = $p.PSObject.Properties['HideExclusionsFromLocalAdmins']; \
             if ($null -ne $visibility -and $null -ne $visibility.Value -and $visibility.Value -eq 0 \
                 -and $p.Exclusion{kind} -notcontains {value}) {{ 'absent' }} \
         }}"
    )))
}

/// An undo file sits in ProgramData, where another user could have planted one: only what debloat itself changes is put back.
pub(crate) fn known(entry: &UndoEntry<'_>) -> bool {
    match *entry {
        // Older Debloat releases saved WerSvc's original mode before disabling it.
        UndoEntry::Service { name, mode } if name.eq_ignore_ascii_case("WerSvc") => {
            matches!(mode, "auto" | "delayed-auto" | "demand")
        }
        UndoEntry::Service { name, .. } => services().iter().chain(&upd_services()).any(|s| s.0.eq_ignore_ascii_case(name)),
        // debloat up to 0.8.8 wrote SubscribedContent-<id>Value, a name Windows does not read: its undo files must still work
        UndoEntry::Registry { key, value, .. } if value.starts_with("SubscribedContent-") && value.ends_with("Value") => known(&UndoEntry::Registry { key, value: &value.replace("Value", "Enabled"), previous: "-" }),
        UndoEntry::Registry { key, value, .. } => regs().into_iter().chain(ntfs_regs()).chain(bg_regs()).chain(vbs_regs()).chain(all_hdd_regs()).any(|r| r.0.eq_ignore_ascii_case(key) && r.1.eq_ignore_ascii_case(value)),
        UndoEntry::CreatedRegKey(key) => created_key_allowed(key),
        UndoEntry::MmAgent { .. } => true,
        UndoEntry::EnableTask(name) => starts_with_any(name, UPD_TASKS) || starts_with_any(name, TELEMETRY_TASKS),
        UndoEntry::DeleteTask(name) => name == WINGET_TASK,
        UndoEntry::DefenderExclusion { .. } | UndoEntry::HostsBlock => true,
    }
}

pub(crate) fn restore_entry(entry: UndoEntry<'_>) -> bool {
    if !known(&entry) {
        return false;
    }
    match entry {
        // the program was uninstalled since and took its service along: nothing to put back
        UndoEntry::Service { name, mode } => winrust_common::svc::set_start(name, mode) || !winrust_common::svc::exists(name),
        UndoEntry::Registry { key, value, previous: "-" } => delete_saved_value(key, value),
        UndoEntry::Registry { key, value, previous } => {
            previous.parse().is_ok_and(|data| reg_set(key, value, data))
        }
        UndoEntry::CreatedRegKey(key) => restore_created_key(key),
        UndoEntry::MmAgent { feature, enabled } => restore_mmagent(feature, enabled),
        UndoEntry::EnableTask(name) => task::enable(name),
        UndoEntry::DeleteTask(name) => {
            run("schtasks.exe", &["/delete", "/tn", name, "/f"]).0 || task_is_missing(name, ps)
        }
        // Defender was removed from Windows: its cmdlets are gone too, only the registry can still hold the exclusion
        UndoEntry::DefenderExclusion { kind, value } if !winrust_common::svc::exists("WinDefend") => {
            let key = if kind == "Path" { "Paths" } else { "Processes" };
            reg::delete_value(&format!(r"HKLM\SOFTWARE\Microsoft\Windows Defender\Exclusions\{key}"), value)
        }
        UndoEntry::DefenderExclusion { kind, value } => restore_defender_exclusion(kind, value, ps),
        UndoEntry::HostsBlock => {
            let path = hosts_path();
            let ok = read_hosts(&path).is_ok_and(|text| {
                let new = strip_block(&text);
                new == text || write_hosts(&path, &new).is_ok() // without the block there is nothing to undo
            });
            let _ = run("ipconfig.exe", &["/flushdns"]);
            ok
        }
    }
}

pub(crate) fn undo_journal(path: &Path, read: io::Result<String>, mut restore: impl FnMut(UndoEntry<'_>) -> bool) -> Result<(), String> {
    let text = match read {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            println!("{}", tr!("debloat.nothing_to_undo_no_undo"));
            return Ok(());
        }
        Err(error) => return Err(trf!("debloat.could_not_read_undo_file", path.display(), error = error)),
    };
    let invalid = |line| trf!("debloat.invalid_line_in_undo_file", path.display(), line = line);
    let entries: Vec<_> = text.lines().enumerate().map(|(index, line)| {
        parse_undo_line(line).map(|entry| (line, entry)).ok_or_else(|| invalid(index + 1))
    }).collect::<Result<_, _>>()?;
    // The writer terminates each record before applying its change. A torn final record can still look valid.
    if !text.is_empty() && !text.ends_with('\n') {
        return Err(invalid(entries.len()));
    }

    let mut failed = 0;
    // The first entry for each item holds the original value, so play later entries back first.
    for (line, entry) in entries.into_iter().rev() {
        let ok = restore(entry);
        failed += !ok as u32;
        println!("{}", trf!("debloat.label_5", restored(ok), line));
    }
    if failed > 0 {
        return Err(trf!("debloat.item_s_not_restored_the", path.display(), failed = failed));
    }
    fs::remove_file(path).map_err(|e| e.to_string())?;
    println!("{}", tr!("debloat.restored_services_start_again_after"));
    Ok(())
}

/// Keep the journal open through replay and deletion. FILE_SHARE_DELETE allows the
/// final remove_file, but neither an Apply writer nor a second Undo reader can enter.
pub(crate) fn undo_file(path: &Path, restore: impl FnMut(UndoEntry<'_>) -> bool) -> Result<(), String> {
    use std::{io::Read, os::windows::fs::OpenOptionsExt};
    let mut file = match fs::File::options().read(true).share_mode(4).open(path) {
        Ok(file) => file,
        Err(e) => return undo_journal(path, Err(e), restore),
    };
    let mut text = String::new();
    let read = file.read_to_string(&mut text).map(|_| text);
    undo_journal(path, read, restore)
}

pub(crate) fn undo(g: Group) -> Result<(), String> {
    undo_file(&undo_path(g), restore_entry)
}

