//! Shortcuts keeps its navigation ID for search and deep links. Its editor owns the UI.
use super::*;
use winrust_common::shortcuts as sc;

/// Cache only searchable labels. Typing never probes installed tools or reads bindings.
pub(crate) fn index() -> Vec<Row> {
    let mut rows = Vec::new();
    for tool in sc::TOOLS.into_iter().filter(|t| t.is_installed()) {
        rows.push(Row::Header(tool.name().into()));
        for action in sc::ALL.iter().filter(|a| a.tool() == tool) {
            // The external Settings index exports commands, never arbitrary info rows.
            rows.push(Row::Item(action.label().into(), String::new(), Cmd::OpenShortcuts(Some(tool.id()))));
        }
    }
    rows
}

/// A tool header is itself a result. An action carries its tool in the section.
pub(crate) fn target(section: &str, name: &str) -> Option<&'static str> {
    let title = if section.is_empty() { name } else { section };
    sc::TOOLS.into_iter().find(|tool| tool.name() == title).map(|tool| tool.id())
}

pub(crate) fn open(tool: Option<&str>) {
    if sc::open_tool(tool) { return; }
    let attached = MAIN.load(std::sync::atomic::Ordering::Relaxed) != 0;
    let message = if sc::tool_exe().is_some() {
        trf!("rust_settings.could_not_open", "WinRust Shortcuts")
    } else if sc::open_file_in_notepad() {
        if !attached { return; }
        tr!("rust_settings.rust_shortcuts_is_not_installed_opened_s").into()
    } else {
        tr!("rust_settings.install_rust_shortcuts_from_the_winrust").into()
    };
    if attached {
        note(message);
    } else {
        confirm::notice("WinRust Shortcuts", &message);
    }
}

#[test]
fn shortcut_results_resolve_their_tool_but_the_sidebar_opens_the_editor() {
    assert_eq!(target("", ""), None);
    for tool in sc::TOOLS {
        assert_eq!(target("", tool.name()), Some(tool.id()));
        assert_eq!(target(tool.name(), "action"), Some(tool.id()));
    }
}
