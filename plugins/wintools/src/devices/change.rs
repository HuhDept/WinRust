//! Everything that changes a device: enable and disable, Windows' own driver update, rollback and removal, the rescan.
use super::{
    SET,
    guard::{Guard, PROTECTED, removal},
    list::load,
    selected_dev,
};
use crate::gui::*;
use std::{cell::Cell, ptr::null};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use winrust_common::{tr, trf};

thread_local!(static BUSY: Cell<bool> = const { Cell::new(false) });

/// While it lives the list is not read again by itself: the device in hand belongs to the set that `load` replaces.
struct Busy;

impl Busy {
    fn new() -> Self {
        BUSY.set(true);
        Busy
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.set(false);
    }
}

pub(super) fn busy() -> bool {
    BUSY.get()
}

pub(super) fn change(h: HWND, enable: bool) {
    let _busy = Busy::new();
    let Some(d) = selected_dev() else { return };
    if !enable {
        if PROTECTED.contains(&d.class.to_lowercase().as_str()) {
            return info(h, tr!("wintools.windows_needs_this_device_it_cannot_be_d"));
        }
        if !confirm(h, &trf!("wintools.disable", d.name)) {
            return;
        }
    }
    let mut p: SP_PROPCHANGE_PARAMS = unsafe { std::mem::zeroed() };
    p.ClassInstallHeader = SP_CLASSINSTALL_HEADER { cbSize: size_of::<SP_CLASSINSTALL_HEADER>() as u32, InstallFunction: DIF_PROPERTYCHANGE };
    p.StateChange = if enable { DICS_ENABLE } else { DICS_DISABLE };
    p.Scope = DICS_FLAG_GLOBAL;
    let ok = unsafe {
        SetupDiSetClassInstallParamsW(SET.get(), &d.data, &p.ClassInstallHeader, size_of::<SP_PROPCHANGE_PARAMS>() as u32) != 0 && SetupDiCallClassInstaller(DIF_PROPERTYCHANGE, SET.get(), &d.data) != 0
    };
    if ok {
        load();
    } else {
        let code = std::io::Error::last_os_error();
        info(h, &format!("{code}\n\n{}", tr!("wintools.administrator_rights_are_needed_see_the")));
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Driver {
    Update,
    Rollback,
    Uninstall,
}

/// Windows' own driver calls (newdev.dll), so its wizard, checks and restore points apply.
pub(super) fn driver(h: HWND, what: Driver) {
    let _busy = Busy::new();
    let Some(d) = selected_dev() else { return };
    let guard = if what == Driver::Uninstall { removal(&d.class, d.absent) } else { Guard::Free };
    if guard == Guard::Refuse {
        return info(h, tr!("wintools.windows_needs_this_device_it_cannot_be_r"));
    }
    let ask = match what {
        Driver::Update => None,
        Driver::Rollback => Some(trf!("wintools.roll_back_to_its_previous_driver", d.name)),
        Driver::Uninstall => Some(trf!("wintools.remove_the_device", d.name)),
    };
    if ask.is_some_and(|q| !confirm(h, &q)) {
        return;
    }
    if guard == Guard::Warn && !confirm(h, &trf!("wintools.is_a_graphics_card_the_screen_may_go_bla", d.name)) {
        return;
    }
    let mut reboot = 0;
    let ok = unsafe {
        match what {
            Driver::Update => DiShowUpdateDevice(h, SET.get(), &d.data, 0, &mut reboot),
            Driver::Rollback => DiRollbackDriver(SET.get(), &d.data, h, 0, &mut reboot),
            Driver::Uninstall => DiUninstallDevice(h, SET.get(), &d.data, 0, &mut reboot),
        }
    } != 0;
    if !ok {
        let code = std::io::Error::last_os_error();
        // the wizard reports "cancelled" when it is just closed
        if code.raw_os_error() != Some(ERROR_CANCELLED as i32) {
            info(h, &format!("{code}\n\n{}", tr!("wintools.administrator_rights_are_needed_see_the")));
        }
        return;
    }
    if reboot != 0 {
        info(h, tr!("wintools.the_change_takes_effect_after_a_restart"));
    }
    load();
}

pub(super) fn rescan() {
    let mut root = 0;
    unsafe {
        if CM_Locate_DevNodeW(&mut root, null(), 0) == 0 {
            CM_Reenumerate_DevNode(root, CM_REENUMERATE_SYNCHRONOUS);
        }
    }
    load();
}

#[cfg(test)]
mod tests {
    use super::{Guard, removal};

    #[test]
    fn a_graphics_card_goes_after_a_warning_the_rest_of_the_system_stays() {
        assert_eq!(removal("Display", false), Guard::Warn);
        for class in ["USB", "System", "DiskDrive", "Keyboard", "Mouse", "HIDClass", "Processor"] {
            assert_eq!(removal(class, false), Guard::Refuse, "{class}");
            assert_eq!(removal(class, true), Guard::Free, "{class}");
        }
        assert_eq!(removal("Display", true), Guard::Free);
        assert_eq!(removal("Bluetooth", false), Guard::Free);
    }
}
