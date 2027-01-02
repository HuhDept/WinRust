//! Confirmation dialogs before installing, removing, updating, or rolling back (always guards `purge`).
use super::*;

pub(crate) unsafe fn confirm_apply(hwnd: HWND) {
    let (rm, add) = diff();
    let purge = needs_purge_confirmation(add.iter().map(|&i| PLUGINS[i].name));
    if !purge && rm.is_empty() && add.iter().all(|&i| replaces_nothing(PLUGINS[i].name)) {
        let h = hwnd as isize;
        return start(hwnd, STARTING, move || apply(h));
    }
    let mut text = String::new();
    if !add.is_empty() {
        text.push_str(&trf!("installer.to_be_installed", names(&add)));
    }
    if !rm.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&trf!("installer.to_be_removed_the_stock_windows_parts_co", names(&rm)));
    }
    let topbar_after = PLUGINS.iter().position(|p| p.name == "topbar").is_some_and(|t| SELECTED[t].load(Relaxed));
    let mut big: Vec<usize> = add.iter().copied().filter(|&i| PLUGINS[i].name == RUST_EXPLORER || !PLUGINS[i].bulk).collect();
    big.sort_by_key(|&i| PLUGINS[i].name != "purge");
    for i in big {
        let warn = if PLUGINS[i].name == "wintools" {
            wt_warning(wt_selected(), PLUGINS[i].warn.get())
        } else if PLUGINS[i].name == RUST_EXPLORER && !rx_will_replace_shell(topbar_after) {
            rx_folder_only_warn().to_string()
        } else {
            PLUGINS[i].warn.get().to_string()
        };
        text.push_str(&format!("\n\n{}: {warn}", PLUGINS[i].title.get()));
        if let Some(note) = (PLUGINS[i].name == RUST_EXPLORER && rx_will_replace_shell(topbar_after)).then(rx_guests_note).flatten() {
            text.push_str(&format!("\n{note}"));
        }
        if PLUGINS[i].name == RUST_EXPLORER && skip_explorer_shell() {
            text.push_str(&format!("\n{}", rx_skip_explorer_warning()));
        }
    }
    if !add.is_empty() {
        text.push_str(tr!("installer.a_restore_point_is_made_if_system_protec"));
    }
    let (title, ok, danger) = if purge {
        (tr!("installer.remove_apps_for_good"), tr!("installer.remove_for_good"), true)
    } else if add.is_empty() {
        (tr!("installer.remove_the_selected"), tr!("installer.remove"), true)
    } else if rm.is_empty() {
        (tr!("installer.install_the_selected"), tr!("installer.install"), false)
    } else {
        (tr!("installer.apply_the_changes"), tr!("installer.apply"), false)
    };
    ask(hwnd, Dialog { title: title.into(), text, ok: ok.into(), danger, act: Act::InstallAll });
}

pub(crate) unsafe fn confirm_rollback(hwnd: HWND) {
    ask(hwnd, Dialog {
        title: tr!("installer.remove_winrust").into(),
        text: tr!("installer.all_components_will_be_removed_windows_s").into(),
        ok: tr!("installer.remove_all").into(),
        danger: true,
        act: Act::Rollback,
    });
}

pub(crate) unsafe fn confirm_update(hwnd: HWND) {
    ask(hwnd, Dialog {
        title: tr!("installer.update_the_selected").into(),
        text: trf!("installer.updated_from_this_installer_the_other_co", names(&picked())),
        ok: tr!("installer.update").into(),
        danger: false,
        act: Act::UpdatePicked,
    });
}
