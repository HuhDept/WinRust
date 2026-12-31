//! What only Windows itself can shrink: the component store and the hibernation file.
use super::*;
use winrust_common::launch::system_program;

/// What cleaning the item would give back at `p`.
pub(super) fn measure(how: How, p: &Path) -> u64 {
    match how {
        How::Hibernation => size_of(p) / 2, // a full file is 40% of the RAM, a reduced one 20%
        How::Components => 0, // only DISM knows, and asking it takes minutes
        _ => size_of(p),
    }
}

pub(super) fn free_space(drive: char) -> u64 {
    let root: Vec<u16> = format!("{drive}:\\\0").encode_utf16().collect();
    let mut free = 0;
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(root.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    free
}

pub(super) fn system_tool(name: &str, args: &[&str]) -> bool {
    std::process::Command::new(system_program(name)).args(args).status().is_ok_and(|s| s.success())
}

/// NtfsDisableLastAccessUpdate: the low bit is "off", the others say who decided it. Unset = Windows' default, on.
pub(super) fn records_access(value: Option<u32>) -> bool { value.is_none_or(|v| v & 1 == 0) }

/// What only Windows itself can shrink, on the drive it runs from.
pub(super) fn system_items(drive: char) -> Vec<Item> {
    let Some(win) = env::var_os("SystemRoot").map(PathBuf::from).filter(|w| on_drive(w, drive)) else { return vec![] };
    let mut v = vec![Item { risk: Risk::Ask, how: How::Components, label: tr!("rs_du.old_versions_of_windows_components").into(),
        note: tr!("rs_du.left_behind_by_updates_you"), paths: vec![win.join("WinSxS")], bytes: 0, min_age: Duration::ZERO }];
    if winrust_common::power::can_hibernate() {
        v.push(Item { risk: Risk::Ask, how: How::Hibernation, label: tr!("rs_du.hibernation_file_halve_it").into(),
            note: tr!("rs_du.fast_startup_stays_hibernation_goes"), paths: vec![PathBuf::from(format!("{drive}:\\hiberfil.sys"))], bytes: 0, min_age: Duration::ZERO });
    }
    v
}
