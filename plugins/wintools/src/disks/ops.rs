use super::{HEADS, Volume, current, list_h, load};
use crate::gui::*;
use std::ptr::null;
use windows_sys::Win32::{
    Storage::FileSystem::{
        DeleteVolumeMountPointW, GetLogicalDrives, GetVolumeNameForVolumeMountPointW,
        SetVolumeLabelW, SetVolumeMountPointW,
    },
    UI::Shell::{SHFMT_ERROR, SHFMT_ID_DEFAULT, SHFMT_NOFORMAT, SHFormatDrive, ShellExecuteW},
};
use winrust_common::{tr, trf};

pub(super) fn denied(h: HWND) {
    let e = std::io::Error::last_os_error();
    info(h, &format!("{e}\n\n{}", tr!("wintools.administrator_rights_are_needed_see_the")));
}

pub(super) fn rename(h: HWND) {
    let Some(v) = current(h) else { return };
    let Some(label) = prompt(h, tr!("wintools.new_volume_label"), &v.label) else { return };
    if unsafe { SetVolumeLabelW(w(&v.guid).as_ptr(), w(&label).as_ptr()) } == 0 {
        denied(h);
    }
    load();
}

/// "d", "D:" -> "D:\". A and B are left alone.
pub fn mount_point(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches(['\\', ':']);
    let c = s.chars().next()?.to_ascii_uppercase();
    (s.len() == 1 && ('C'..='Z').contains(&c)).then(|| format!("{c}:\\"))
}

pub(super) fn letter(h: HWND) {
    let Some(v) = current(h) else { return };
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\";
    if v.mount.eq_ignore_ascii_case(&system) {
        return info(h, tr!("wintools.the_system_drive_keeps_its_letter"));
    }
    if !v.mount.is_empty() && v.mount.len() != 3 {
        return info(h, tr!("wintools.the_volume_is_mounted_in_a_folder_it_can"));
    }
    let Some(s) = prompt(h, tr!("wintools.new_letter_empty_removes_it"), v.mount.get(..1).unwrap_or("")) else { return };
    let new = if s.trim().is_empty() {
        None
    } else {
        match mount_point(&s) {
            Some(m) if unsafe { GetLogicalDrives() } & (1 << (m.as_bytes()[0] - b'A')) == 0 => Some(m),
            _ => return info(h, tr!("wintools.that_letter_is_taken_or_not_valid")),
        }
    };
    if !v.mount.is_empty() && !confirm(h, &trf!("wintools.programs_that_use_will_no_longer_find_th", v.mount)) {
        return;
    }
    if !v.mount.is_empty() && !still_there(h, &v) {
        return;
    }
    // a volume holds one letter here: free the old one first and give it back if the new one fails
    if !v.mount.is_empty() && unsafe { DeleteVolumeMountPointW(w(&v.mount).as_ptr()) } == 0 {
        return denied(h);
    }
    if let Some(m) = new {
        if unsafe { SetVolumeMountPointW(w(&m).as_ptr(), w(&v.guid).as_ptr()) } == 0 {
            denied(h);
            if !v.mount.is_empty() {
                unsafe { SetVolumeMountPointW(w(&v.mount).as_ptr(), w(&v.guid).as_ptr()) };
            }
        }
    }
    load();
}

pub(super) fn open(h: HWND) {
    let Some(v) = current(h) else { return };
    if !v.mount.is_empty() {
        unsafe { ShellExecuteW(h, w("open").as_ptr(), w(&v.mount).as_ptr(), null(), null(), SW_SHOW) };
    }
}

/// The letter of a volume that may be formatted, deleted or resized: "D:\\" that is neither the system drive
/// nor the one holding `exe`.
pub fn destructible(mount: &str, system: &str, exe: &str) -> Option<char> {
    let m = mount_point(mount).filter(|m| mount.len() == 3 && m.eq_ignore_ascii_case(mount))?;
    let on = |path: &str| path.get(..2).is_some_and(|p| p.eq_ignore_ascii_case(&m[..2]));
    (!on(system) && !on(exe)).then(|| m.as_bytes()[0] as char)
}

/// The letter of `v` when it may be formatted, deleted or resized.
pub(super) fn erasable(v: &Volume) -> Option<char> {
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    destructible(&v.mount, &system, &exe)
}

pub(super) fn target(h: HWND) -> Option<(Volume, char)> {
    let v = current(h)?;
    match erasable(&v) {
        Some(c) => Some((v, c)),
        None => {
            info(h, tr!("wintools.only_lettered_volumes_other_than_the_sys"));
            None
        }
    }
}

/// The letter still leads to the volume that was picked: after a stick is swapped, the list still shows the old one.
pub(super) fn still_there(h: HWND, v: &Volume) -> bool {
    let mut guid = [0u16; 64];
    let same = unsafe { GetVolumeNameForVolumeMountPointW(w(&v.mount).as_ptr(), guid.as_mut_ptr(), 64) } != 0 && from_w(&guid).eq_ignore_ascii_case(&v.guid);
    if !same {
        info(h, &trf!("wintools.drive_has_changed_the_list_was_refreshed", v.mount));
        load();
    }
    same
}

pub(super) fn typed_letter(h: HWND, letter: char) -> bool {
    // the title bar has room for this only; what will happen was in the question before
    let ask = trf!("wintools.type_to_confirm", letter = letter);
    let Some(typed) = prompt(h, &ask, "") else { return false };
    let same = typed.trim().eq_ignore_ascii_case(&letter.to_string());
    if !same {
        info(h, tr!("wintools.that_was_not_the_letter_nothing_was_done"));
    }
    same
}

fn powershell_program() -> String {
    winrust_common::launch::system_program("powershell")
}

/// One Storage command; only numbers and a checked letter ever go into it.
pub(super) fn storage(h: HWND, command: String) {
    use std::os::windows::process::CommandExt;
    let script = format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; try {{ {command} | Out-Null }} catch {{ [Console]::Out.Write($_.Exception.Message); exit 1 }}");
    // shortcut: the window waits for the command; move to a thread if a resize takes too long to sit through
    let out = std::process::Command::new(powershell_program())
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x0800_0000)
        .output();
    match out {
        Ok(o) if o.status.success() => {}
        Ok(o) => info(h, &format!("{}\n\n{}", String::from_utf8_lossy(&o.stdout).trim(), tr!("wintools.administrator_rights_may_be_needed_see_t"))),
        Err(e) => info(h, &e.to_string()),
    }
    load();
}

pub(super) fn format_volume(h: HWND) {
    let Some((v, c)) = target(h) else { return };
    if !still_there(h, &v) {
        return;
    }
    // Windows' own dialog: it shows what will be lost and asks again
    let code = unsafe { SHFormatDrive(h, (c as u8 - b'A') as u32, SHFMT_ID_DEFAULT, 0) };
    if code == SHFMT_ERROR || code == SHFMT_NOFORMAT {
        info(h, tr!("wintools.not_formatted_administrator_rights_neede"));
    }
    load();
}

pub(super) fn delete(h: HWND) {
    let Some((v, c)) = target(h) else { return };
    let what = trf!("wintools.delete_partition_and_every_file_on_it_th", v.label, c = c);
    if confirm(h, &what) && typed_letter(h, c) && still_there(h, &v) {
        storage(h, format!("Remove-Partition -DriveLetter {c} -Confirm:$false"));
    }
}

/// "12,5" GB -> bytes.
pub fn gigabytes(s: &str) -> Option<u64> {
    let v: f64 = s.trim().replace(',', ".").parse().ok()?;
    (0.01..1e7).contains(&v).then_some((v * (1u64 << 30) as f64) as u64)
}

pub(super) fn resize(h: HWND) {
    let Some((v, c)) = target(h) else { return };
    let Some(s) = prompt(h, &trf!("wintools.new_size_of_in_gigabytes", c = c), "") else { return };
    let Some(bytes) = gigabytes(&s) else { return info(h, tr!("wintools.that_is_not_a_size")) };
    let what = trf!("wintools.resize_to_gb", c = c, s = s);
    if confirm(h, &what) && typed_letter(h, c) && still_there(h, &v) {
        storage(h, format!("Resize-Partition -DriveLetter {c} -Size {bytes}"));
    }
}

/// A new NTFS volume in the free space of the selected disk; nothing existing is touched.
pub(super) fn create(h: HWND) {
    let row = selected(list_h());
    let Some(n) = HEADS.with_borrow(|v| v.iter().find(|d| Some(d.0) == row).map(|d| d.1)) else {
        return info(h, tr!("wintools.select_a_disk_line"));
    };
    let Some(s) = prompt(h, tr!("wintools.size_in_gigabytes_empty_all_free_space"), "") else { return };
    let size = if s.trim().is_empty() {
        "-UseMaximumSize".to_string()
    } else {
        match gigabytes(&s) {
            Some(b) => format!("-Size {b}"),
            None => return info(h, tr!("wintools.that_is_not_a_size")),
        }
    };
    if confirm(h, &trf!("wintools.create_a_new_ntfs_volume_on_disk", n = n)) {
        // only the partition made here is formatted
        storage(h, format!("New-Partition -DiskNumber {n} {size} -AssignDriveLetter | Format-Volume -FileSystem NTFS -Confirm:$false"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_program_ignores_system_root_env() {
        let bogus = r"C:\winrust-bogus-systemroot";
        // in a process of its own: other tests start programs, and those need the real folder
        if !crate::alone("disks::ops::tests::powershell_program_ignores_system_root_env", &[("SystemRoot", bogus)]) {
            return;
        }
        assert_eq!(std::env::var("SystemRoot").as_deref(), Ok(bogus));
        let p = powershell_program();
        assert!(!p.to_ascii_lowercase().starts_with(&bogus.to_ascii_lowercase()), "{p}");
        assert!(p.to_ascii_lowercase().ends_with(r"\system32\windowspowershell\v1.0\powershell.exe"), "{p}");
        assert!(std::path::Path::new(&p).is_file(), "{p}");
    }
}

