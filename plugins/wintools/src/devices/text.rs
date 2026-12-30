//! The words of the window: commands, states, and what to do about a problem.
use super::Dev;
use winrust_common::{tr, trf};

/// The label of a command, the same in the menu, in the right-click menu and on a button.
pub(super) fn label(cmd: usize) -> &'static str {
    match cmd {
        1 => tr!("wintools.enable"),
        2 => tr!("wintools.disable_2"),
        6 => tr!("wintools.update_driver"),
        7 => tr!("wintools.roll_back_driver"),
        8 => tr!("wintools.uninstall_device"),
        10 => tr!("wintools.properties"),
        3 => tr!("wintools.scan_for_hardware_changes"),
        4 => tr!("wintools.refresh_f5"),
        5 => tr!("wintools.restart_as_administrator"),
        9 => tr!("wintools.show_or_hide_absent_devices"),
        11 => tr!("wintools.copy_details"),
        _ => "",
    }
}

fn problem_text(code: u32) -> String {
    match code {
        0 => tr!("wintools.working_properly").into(),
        22 => tr!("wintools.disabled_code_22").into(),
        28 => tr!("wintools.no_driver_code_28").into(),
        c => trf!("wintools.problem_code", c = c),
    }
}

/// One line on how the device is.
pub(super) fn state(d: &Dev) -> String {
    if d.absent { tr!("wintools.not_connected_2").into() } else { problem_text(d.problem) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Advice {
    Absent,
    Enable,
    Driver,
    Restart,
    Reconnect,
    Untrusted,
    Look,
}

/// The first thing to try, by Windows' problem code; none for a device that works.
pub(super) fn advice(absent: bool, problem: u32) -> Option<Advice> {
    Some(match (absent, problem) {
        (true, _) => Advice::Absent,
        (_, 0) => return None,
        (_, 22) => Advice::Enable,
        (_, 1 | 18 | 28 | 31 | 37 | 39 | 40) => Advice::Driver,
        (_, 14 | 21 | 38 | 54) => Advice::Restart,
        (_, 10 | 24 | 43 | 45 | 47) => Advice::Reconnect,
        (_, 48 | 52) => Advice::Untrusted,
        _ => Advice::Look,
    })
}

pub(super) fn advice_text(a: Advice) -> &'static str {
    match a {
        Advice::Absent => tr!("wintools.this_is_left_from_an_earlier_connection"),
        Advice::Enable => tr!("wintools.press_enable_to_make_the_device_work_aga"),
        Advice::Driver => tr!("wintools.update_the_driver_if_windows_finds_none"),
        Advice::Restart => tr!("wintools.restart_the_computer_to_finish_setting_u"),
        Advice::Reconnect => tr!("wintools.unplug_the_device_and_plug_it_in_again_o"),
        Advice::Untrusted => tr!("wintools.windows_does_not_let_this_driver_in_inst"),
        Advice::Look => tr!("wintools.open_properties_windows_explains_the_cau"),
    }
}

pub(super) fn search() -> &'static str {
    tr!("wintools.search_name_manufacturer_id")
}

pub(super) fn problems() -> &'static str {
    tr!("wintools.with_problems")
}

pub(super) fn absent() -> &'static str {
    tr!("wintools.not_connected_3")
}

pub(super) fn show_absent() -> &'static str {
    tr!("wintools.show_disconnected")
}

pub(super) fn working() -> &'static str {
    tr!("wintools.working")
}

pub(super) fn disabled() -> &'static str {
    tr!("wintools.disabled")
}

pub(super) fn all_well() -> &'static str {
    tr!("wintools.everything_works_properly")
}

pub(super) fn some_bad() -> &'static str {
    tr!("wintools.some_devices_have_problems")
}

pub(super) fn pick() -> &'static str {
    tr!("wintools.pick_a_device_on_the_left_to_see_its_sta")
}

pub(super) fn nothing() -> &'static str {
    tr!("wintools.nothing_found")
}

pub(super) fn need_admin() -> &'static str {
    tr!("wintools.changing_devices_needs_administrator_rig")
}

pub(super) fn needed() -> &'static str {
    tr!("wintools.windows_needs_this_device_so_it_cannot_b")
}

pub(super) fn maker() -> &'static str {
    tr!("wintools.manufacturer")
}

pub(super) fn driver() -> &'static str {
    tr!("wintools.driver")
}

pub(super) fn class() -> &'static str {
    tr!("wintools.class")
}

pub(super) fn status() -> &'static str {
    tr!("wintools.status")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_comes_with_the_first_thing_to_try() {
        assert_eq!(advice(false, 0), None);
        assert_eq!(advice(true, 0), Some(Advice::Absent));
        assert_eq!(advice(false, 22), Some(Advice::Enable));
        assert_eq!(advice(false, 28), Some(Advice::Driver));
        assert_eq!(advice(false, 43), Some(Advice::Reconnect));
        assert_eq!(advice(false, 9999), Some(Advice::Look));
    }

    #[test]
    fn every_command_of_the_menus_has_a_label() {
        for cmd in 1..=11 {
            assert!(!label(cmd).is_empty(), "{cmd}");
        }
    }
}
