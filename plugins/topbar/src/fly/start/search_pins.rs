//! The pins that the app list does not hold, added to it while the user searches.

use super::*;
use super::pins_io::{resolved_pin_target, same_start_app_by};

/// Pins from outside the catalog must still be searchable by the label shown on their tile.
pub(super) fn sync_search_pins(apps: &mut Vec<AppEntry>, pins: &[String]) -> bool {
    sync_search_pins_by(apps, pins, resolved_pin_target)
}

pub(super) fn sync_search_pins_by(apps: &mut Vec<AppEntry>, pins: &[String], resolve: impl Fn(&str) -> String) -> bool {
    // This runs while the user types, over every pin and every app: each shortcut is read once at most.
    let mut targets = std::collections::HashMap::<String, String>::new();
    let mut target = |p: &str| targets.entry(p.to_string()).or_insert_with(|| resolve(p)).clone();
    let folded: Vec<String> = pins.iter().map(|p| p.to_lowercase()).collect();
    let before = apps.len();
    let catalog: Vec<String> = apps.iter().filter(|a| !a.pin_search && !a.is_group).map(|a| a.path_str.clone()).collect();
    apps.retain(|a| !a.pin_search || (folded.iter().any(|p| a.path_is(p))
        && !catalog.iter().any(|p| same_start_app_by(p, &a.path_str, &mut target))));
    let mut changed = apps.len() != before;
    for (path, key) in pins.iter().zip(&folded) {
        // the pin's own entry first, over the whole list: most pins have one, and finding it reads nothing
        if apps.iter().any(|a| !a.is_group && a.path_is(key)) { continue; }
        if apps.iter().any(|a| !a.is_group && same_start_app_by(&a.path_str, path, &mut target)) { continue; }
        let name = crate::fly::app_name_for_path(apps, path);
        let mut app = AppEntry::new(name, wide(path), true); // not a new entry in All
        app.pin_search = true;
        apps.push(app);
        changed = true;
    }
    changed
}
