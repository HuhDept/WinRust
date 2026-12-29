//! rust-explorer: the question before files go to the Recycle Bin (#1931). The switch is Windows' own "Display delete
//! confirmation dialog" (Properties of the Recycle Bin), so Explorer and this window always agree; Windows has it off.

use super::*;

const NO_CONFIRM: i32 = 0x4; // SHELLSTATE.fNoConfirmRecycle, the 3rd flag

fn explorer_policy(name: &str) -> bool {
    ["HKCU", "HKLM"].iter().any(|root| winrust_common::reg::get_dword(&format!(r"{root}\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer"), name) == Some(1))
}

/// The policy "Display confirmation dialog when deleting files" (user or machine) asks whatever the user picked.
fn forced() -> bool { explorer_policy("ConfirmFileDelete") }

pub(super) fn on() -> bool {
    let mut f: SHELLFLAGSTATE = unsafe { std::mem::zeroed() };
    unsafe { SHGetSettings(&mut f, SSF_NOCONFIRMRECYCLE) };
    f._bitfield & NO_CONFIRM == 0 || forced()
}

/// The menu switch: changes Windows' own setting, nothing else in it.
pub(super) fn flip() {
    let mut s: SHELLSTATEA = unsafe { std::mem::zeroed() };
    s._bitfield1 = if on() { NO_CONFIRM } else { 0 };
    unsafe { SHGetSetSettings(&mut s, SSF_NOCONFIRMRECYCLE, 1) };
}

pub(super) fn label() -> &'static str {
    tr!("rust_explorer.ask_before_moving_to_the_recycle_bin")
}

fn question(paths: &[PathBuf]) -> String {
    if let [p] = paths {
        let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        return trf!("rust_explorer.are_you_sure_you_want_to_move_to_the_rec", name);
    }
    trf!("rust_explorer.are_you_sure_you_want_to_move_these_item", paths.len())
}

fn delete_title() -> &'static str {
    tr!("rust_explorer.delete_file")
}

fn permanent_question(paths: &[PathBuf]) -> String {
    if let [p] = paths {
        let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        return trf!("rust_explorer.are_you_sure_you_want_to_permanently_del", name);
    }
    trf!("rust_explorer.are_you_sure_you_want_to_permanently_del_2", paths.len())
}

/// Asks once for the whole selection when the switch is on. None = the user said no; Some(true) = asked and agreed, so
/// the shell need not ask again for each file; Some(false) = nothing was asked. Not while ST is borrowed.
pub(super) fn confirm(h: HWND, paths: &[PathBuf]) -> Option<bool> {
    if !on() { return Some(false); }
    let yes = unsafe { MessageBoxW(h, w(&question(paths)).as_ptr(), w(delete_title()).as_ptr(), winrust_common::message_flags() | MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) } == IDYES;
    yes.then_some(true)
}

/// Marker file for opting out of Windows Explorer's default-Yes button on Shift+Delete (#4160).
fn permanent_default_no_marker() -> PathBuf {
    mixed_marker().with_file_name("permanent-delete-default-no")
}

/// Marker files for the two opt-in deletion switches (#4257); absent means off.
pub(crate) const SHIFT_SKIP_CONFIRM_FILE: &str = "shift-delete-no-confirm";
pub(crate) const DELETE_PERMANENTLY_FILE: &str = "delete-permanently";

fn permanent_default_yes_at(marker: &Path) -> bool {
    !marker.exists()
}

/// True when the Shift+Delete confirmation dialog defaults to Yes (matching Windows Explorer).
pub(super) fn permanent_default_yes() -> bool {
    permanent_default_yes_at(&permanent_default_no_marker())
}

/// Flips the default button of the Shift+Delete confirmation dialog between Yes and No (#4160).
pub(super) fn flip_permanent_default() {
    flip_marker(&permanent_default_no_marker());
}

/// Pure routing decision for a Delete command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route { Recycle, Permanent }

/// Pure confirmation decision for a permanent deletion: whether to ask, and the default button (#4160).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Confirm { pub(crate) ask: bool, pub(crate) default_yes: bool }

/// Pure: ordinary Delete recycles unless the opt-in switch is on; Shift+Delete and portable/MTP are always permanent.
pub(crate) fn route(shift: bool, delete_permanently: bool, portable: bool) -> Route {
    if shift || delete_permanently || portable { Route::Permanent } else { Route::Recycle }
}

/// Pure: portable/MTP always confirms; only Shift+Delete can skip confirmation when opted in.
pub(crate) fn permanent_confirm(shift: bool, portable: bool, skip_confirm: bool, default_yes: bool) -> Confirm {
    Confirm { ask: portable || !(shift && skip_confirm), default_yes }
}

/// On when the user opted into "Shift+Delete skips confirmation" (off by default).
pub(super) fn shift_delete_skip_confirm() -> bool { mixed_marker().with_file_name(SHIFT_SKIP_CONFIRM_FILE).exists() }

/// On when the user opted into "Delete permanently deletes" (off by default).
pub(super) fn delete_permanently_default() -> bool { mixed_marker().with_file_name(DELETE_PERMANENTLY_FILE).exists() }

pub(super) fn permanent_default_label() -> &'static str {
    tr!("rust_explorer.default_shift_delete_to_yes")
}

fn permanent_flags(default_yes: bool) -> MESSAGEBOX_STYLE {
    let base = MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND;
    if default_yes { base } else { base | MB_DEFBUTTON2 }
}

fn is_unc_path(p: &Path) -> bool {
    let s = p.to_string_lossy();
    let Some(rest) = s.strip_prefix(r"\\").or_else(|| s.strip_prefix("//")) else { return false; };
    if let Some(after) = rest.strip_prefix(r"?\").or_else(|| rest.strip_prefix("?/")) {
        let bytes = after.as_bytes();
        return bytes.len() >= 4 && bytes[..3].eq_ignore_ascii_case(b"UNC") && matches!(bytes[3], b'\\' | b'/');
    }
    !rest.is_empty() && !rest.starts_with(['.', '?', '\\', '/'])
}

fn drive_type_bypasses_bin(drive_type: u32) -> bool {
    matches!(drive_type, 2 | 4 | 5 | 6) // DRIVE_REMOVABLE, DRIVE_REMOTE, DRIVE_CDROM, DRIVE_RAMDISK
}

fn volume_guid(volume_name: &str) -> Option<&str> {
    let start = volume_name.find('{')?;
    let end = volume_name[start..].find('}')? + start;
    (end > start + 1).then_some(&volume_name[start..=end])
}

fn volume_bypasses_bin(dir: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW};
    let dir_w = w(&dir.to_string_lossy());
    let mut vol = vec![0u16; dir_w.len().max(260) + 2];
    if unsafe { GetVolumePathNameW(dir_w.as_ptr(), vol.as_mut_ptr(), vol.len() as u32) } == 0 {
        return false;
    }
    let drive_type = unsafe { GetDriveTypeW(vol.as_ptr()) };
    if drive_type_bypasses_bin(drive_type) { return true; }
    if drive_type != 3 { return false; } // DRIVE_FIXED
    let mut name = [0u16; 64];
    if unsafe { GetVolumeNameForVolumeMountPointW(vol.as_ptr(), name.as_mut_ptr(), name.len() as u32) } == 0 {
        return false;
    }
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let text = String::from_utf16_lossy(&name[..len]);
    let Some(guid) = volume_guid(&text) else { return false; };
    winrust_common::reg::get_dword(&format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}"), "NukeOnDelete") == Some(1)
}

/// True when every path in `paths` will bypass the Recycle Bin (policy, portable/MTP, UNC/network, removable media,
/// or a fixed volume with NukeOnDelete), so callers can show one combined permanent-delete confirmation up front.
pub(super) fn permanently_deletes(paths: &[PathBuf]) -> bool {
    if paths.is_empty() { return false; }
    if explorer_policy("NoRecycleFiles") { return true; }
    let mut cache = std::collections::HashMap::<&Path, bool>::new();
    paths.iter().all(|p| {
        if sh::is_portable(p) || is_unc_path(p) { return true; }
        let dir = p.parent().unwrap_or(p.as_path());
        *cache.entry(dir).or_insert_with(|| volume_bypasses_bin(dir))
    })
}

/// Asks before a permanent deletion according to the pure `permanent_confirm` rule.
pub(super) fn confirm_permanent(h: HWND, paths: &[PathBuf], shift: bool) -> bool {
    let c = permanent_confirm(shift, paths.iter().any(sh::is_portable), shift_delete_skip_confirm(), permanent_default_yes());
    if !c.ask { return true; }
    let flags = permanent_flags(c.default_yes);
    unsafe { MessageBoxW(h, w(&permanent_question(paths)).as_ptr(), w(delete_title()).as_ptr(), winrust_common::message_flags() | flags) == IDYES }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_names_one_file_and_counts_several() {
        let v = [PathBuf::from(r"C:\d\a.txt"), PathBuf::from(r"C:\d\b.txt")];
        assert_eq!(question(&v[..1]), "Переместить «a.txt» в корзину?");
        assert_eq!(question(&v), "Переместить эти элементы (2) в корзину?");
        assert_eq!(permanent_question(&v[..1]), "Вы действительно хотите безвозвратно удалить «a.txt»?");
        assert_eq!(permanent_question(&v), "Вы действительно хотите безвозвратно удалить эти элементы (2)?");
    }

    #[test]
    fn permanent_flags_match_default_button_choice() {
        let yes = permanent_flags(true);
        let no = permanent_flags(false);
        assert_eq!(yes & MB_DEFBUTTON2, 0, "default-Yes must not set MB_DEFBUTTON2");
        assert_eq!(no & MB_DEFBUTTON2, MB_DEFBUTTON2, "default-No must set MB_DEFBUTTON2");
        for flags in [yes, no] {
            assert_eq!(flags & MB_YESNO, MB_YESNO);
            assert_eq!(flags & MB_ICONWARNING, MB_ICONWARNING);
            assert_eq!(flags & MB_SETFOREGROUND, MB_SETFOREGROUND);
        }
    }

    #[test]
    fn permanent_default_marker_flips_between_yes_and_no() {
        let dir = env::temp_dir().join(format!("rx-shift-del-default-{}", std::process::id()));
        let marker = dir.join("permanent-delete-default-no");
        let _ = fs::remove_dir_all(&dir);
        assert!(permanent_default_yes_at(&marker), "absent marker defaults to Yes");
        flip_marker(&marker);
        assert!(!permanent_default_yes_at(&marker), "present marker switches default to No");
        flip_marker(&marker);
        assert!(permanent_default_yes_at(&marker), "second flip restores default Yes");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unc_drive_type_and_volume_guid_helpers_classify_recycle_bin_bypass() {
        assert!(is_unc_path(Path::new(r"\\server\share\file.txt")));
        assert!(is_unc_path(Path::new(r"//server/share/file.txt")));
        assert!(is_unc_path(Path::new(r"\\?\UNC\server\share\file.txt")));
        assert!(is_unc_path(Path::new(r"\\?\unc\server\share")));
        assert!(!is_unc_path(Path::new(r"C:\Users\file.txt")));
        assert!(!is_unc_path(Path::new(r"\\?\C:\Users\file.txt")));
        assert!(!is_unc_path(Path::new(r"\\.\C:\Users\file.txt")));
        assert!(!is_unc_path(Path::new(r"\\?\é")));

        assert!(drive_type_bypasses_bin(2)); // DRIVE_REMOVABLE
        assert!(!drive_type_bypasses_bin(3)); // DRIVE_FIXED
        assert!(drive_type_bypasses_bin(4)); // DRIVE_REMOTE
        assert!(drive_type_bypasses_bin(5)); // DRIVE_CDROM
        assert!(drive_type_bypasses_bin(6)); // DRIVE_RAMDISK
        assert!(!drive_type_bypasses_bin(0)); // DRIVE_UNKNOWN
        assert!(!drive_type_bypasses_bin(1)); // DRIVE_NO_ROOT_DIR

        assert_eq!(volume_guid(r"\\?\Volume{12345678-1234-1234-1234-1234567890ab}\"), Some("{12345678-1234-1234-1234-1234567890ab}"));
        assert_eq!(volume_guid(r"\\?\Volume{}\"), None);
        assert_eq!(volume_guid("no-guid"), None);
    }

    #[test]
    fn deletion_routing_and_confirmation_matrix() {
        // Ordinary Delete: recycle by default, permanent with the opt-in switch or for portable/MTP items.
        assert_eq!(route(false, false, false), Route::Recycle);
        assert_eq!(route(false, true, false), Route::Permanent);
        assert_eq!(route(false, false, true), Route::Permanent);
        assert_eq!(route(false, true, true), Route::Permanent);
        // Shift+Delete is always permanent, whatever the switches or item kind.
        for &perm in &[false, true] {
            for &portable in &[false, true] {
                assert_eq!(route(true, perm, portable), Route::Permanent);
            }
        }
        // Default button follows #4160 for both ordinary Delete-permanent and Shift+Delete.
        for &dy in &[false, true] {
            assert_eq!(permanent_confirm(false, false, false, dy), Confirm { ask: true, default_yes: dy });
            assert_eq!(permanent_flags(dy) & MB_DEFBUTTON2, u32::from(!dy) * MB_DEFBUTTON2);
            assert_eq!(permanent_confirm(true, false, false, dy), Confirm { ask: true, default_yes: dy });
            // Skip-confirm applies only to Shift+Delete on local items, never to ordinary Delete or portable/MTP.
            assert_eq!(permanent_confirm(false, false, true, dy), Confirm { ask: true, default_yes: dy });
            assert_eq!(permanent_confirm(true, false, true, dy), Confirm { ask: false, default_yes: dy });
            for &shift in &[false, true] {
                assert_eq!(permanent_confirm(shift, true, true, dy), Confirm { ask: true, default_yes: dy });
                assert_eq!(permanent_confirm(shift, true, false, dy), Confirm { ask: true, default_yes: dy });
            }
        }
    }

    #[test]
    fn delete_switches_default_off_and_flip() {
        let dir = env::temp_dir().join(format!("rx-del-switches-{}", std::process::id()));
        let skip = dir.join(SHIFT_SKIP_CONFIRM_FILE);
        let perm = dir.join(DELETE_PERMANENTLY_FILE);
        let _ = fs::remove_dir_all(&dir);
        assert!(!skip.exists() && !perm.exists());
        flip_marker(&skip);
        flip_marker(&perm);
        assert!(skip.exists() && perm.exists());
        flip_marker(&skip);
        flip_marker(&perm);
        assert!(!skip.exists() && !perm.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
