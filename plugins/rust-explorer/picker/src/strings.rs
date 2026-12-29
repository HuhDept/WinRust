//! Texts of the window that more than one part uses, or that are long.
use winrust_common::tr;

pub(crate) fn accept(folders: bool) -> &'static str {
    if folders { tr!("rust_explorer.select_folder") }
    else { tr!("rust_explorer.open_2") }
}

pub(crate) fn cancel() -> &'static str {
    tr!("rust_explorer.cancel_4")
}

pub(crate) fn native() -> &'static str {
    tr!("rust_explorer.windows_dialog")
}

pub(crate) fn new_folder() -> &'static str {
    tr!("rust_explorer.new_folder")
}

pub(crate) fn this_pc() -> &'static str {
    tr!("rust_explorer.this_pc")
}

pub(crate) fn home() -> &'static str {
    tr!("rust_explorer.home_2")
}

pub(crate) fn back() -> &'static str {
    tr!("rust_explorer.back_2")
}

pub(crate) fn forward() -> &'static str {
    tr!("rust_explorer.forward")
}

pub(crate) fn up() -> &'static str {
    tr!("rust_explorer.up")
}

pub(crate) fn refresh() -> &'static str {
    tr!("rust_explorer.refresh_2")
}

/// The field filters the open folder, it does not look below it.
pub(crate) fn search() -> &'static str {
    tr!("rust_explorer.search_in_this_folder")
}

pub(crate) fn address() -> &'static str {
    tr!("rust_explorer.picker_address")
}

/// The name of the left pane, for screen readers.
pub(crate) fn places() -> &'static str {
    tr!("rust_explorer.picker_places")
}

/// The name of the list, for screen readers.
pub(crate) fn items() -> &'static str {
    tr!("rust_explorer.items")
}

pub(crate) fn name_label(folders: bool) -> &'static str {
    if folders { tr!("rust_explorer.picker_folder") }
    else { tr!("rust_explorer.picker_file_name") }
}

pub(crate) fn file_type() -> &'static str {
    tr!("rust_explorer.picker_file_type")
}

pub(crate) fn hidden_files() -> &'static str {
    tr!("rust_explorer.picker_show_hidden_files")
}

pub(crate) fn loading() -> &'static str {
    tr!("rust_explorer.loading_3")
}

pub(crate) fn unavailable() -> &'static str {
    tr!("rust_explorer.file_or_folder_unavailable")
}
