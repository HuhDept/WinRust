//! Short labels shared by the mixer tabs and endpoint rows.

pub(in crate::fly) fn apps() -> &'static str {
    tr!("topbar.apps")
}

pub(in crate::fly) fn output() -> &'static str {
    tr!("topbar.output")
}

pub(in crate::fly) fn input() -> &'static str {
    tr!("topbar.input")
}

pub(in crate::fly) fn follow() -> &'static str {
    tr!("topbar.system_default")
}

pub(in crate::fly) fn default() -> &'static str {
    tr!("topbar.default")
}

pub(in crate::fly) fn make_default() -> &'static str {
    tr!("topbar.set_default")
}

pub(in crate::fly) fn enable() -> &'static str {
    tr!("topbar.enable")
}

pub(in crate::fly) fn disable() -> &'static str {
    tr!("topbar.disable")
}

pub(in crate::fly) fn confirm() -> &'static str {
    tr!("topbar.disable_2")
}

pub(in crate::fly) fn disabled() -> &'static str {
    tr!("topbar.disabled")
}

pub(in crate::fly) fn unplugged() -> &'static str {
    tr!("topbar.unplugged")
}

pub(in crate::fly) fn missing() -> &'static str {
    tr!("topbar.unavailable")
}

pub(in crate::fly) fn empty() -> &'static str {
    tr!("topbar.no_devices_found")
}

pub(in crate::fly) fn error() -> &'static str {
    tr!("topbar.check_the_device_or_app")
}

pub(in crate::fly) fn hide() -> &'static str {
    tr!("topbar.hide")
}

pub(in crate::fly) fn show() -> &'static str {
    tr!("topbar.show")
}

pub(in crate::fly) fn hidden() -> &'static str {
    tr!("topbar.mixer_hidden_from_the_list")
}

pub(super) fn show_hidden(n: usize) -> String {
    trf!("topbar.mixer_show_hidden_devices", n = n)
}

pub(super) fn leave_hidden_out() -> &'static str {
    tr!("topbar.mixer_leave_hidden_devices_out")
}

pub(super) fn all_outputs() -> &'static str {
    tr!("topbar.mixer_all_outputs")
}

pub(super) fn all_inputs() -> &'static str {
    tr!("topbar.mixer_all_inputs")
}

pub(super) fn rename() -> &'static str {
    tr!("topbar.rename")
}

pub(super) fn properties() -> &'static str {
    tr!("topbar.properties")
}

pub(super) fn rename_failed() -> &'static str {
    tr!("topbar.couldn_t_rename_the_device_open_its_wind")
}

pub(in crate::fly) fn selected() -> &'static str {
    tr!("topbar.selected")
}
