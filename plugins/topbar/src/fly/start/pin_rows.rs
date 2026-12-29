//! Matching Start pins (`topbar-start.txt`, dock "Add to Start", dropped files) to the Start catalog's rows.

use super::*;

/// Resolved `(target, has_args)` of a pin path, read at most once per call: a `.lnk` through `read_link` — or, when it
/// has no file target and no arguments, through `lnk_aumid` as `shell:AppsFolder\<id>` (Store and web app pins carry
/// only their app id, `pins/store.rs` and `pin_key` read it the same way) — any other path is its own target without
/// arguments. Lower case; the single shortcut/pin target resolver (`resolved_pin_target` and the admin gate share it).
pub(in crate::fly) fn pin_target(path: &str) -> (String, bool) {
    let p = path.trim();
    if p.to_ascii_lowercase().ends_with(".lnk") {
        let mut has_args = false;
        let w = wide(p);
        let mut target = unsafe { crate::read_link(&w, Some(&mut has_args), None) }.to_lowercase();
        if target.is_empty() {
            if !has_args {
                let id = unsafe { crate::lnk_aumid(&w) }.to_lowercase();
                if !id.is_empty() {
                    return (format!(r"shell:appsfolder\{id}"), false);
                }
            }
            // no plain program target (or arguments without one): its identity is the shortcut's own path
            target = p.to_lowercase();
        }
        (target, has_args)
    } else {
        (p.to_lowercase(), false)
    }
}

/// Catalog row (an `admin_eligible` one) a pin belongs to: a row holding the pin's path in any letter case, else a row
/// holding `target` as a path when `target` is a `shell:` address (`shell:AppsFolder\<id>`), else — for `target` with no
/// arguments on either side — a row starting the same plain `.exe` (`program`). Pins with arguments match only by path.
pub(in crate::fly) fn catalog_row_for(apps: &[AppEntry], path: &str, target: &str, has_args: bool) -> Option<usize> {
    let folded = path.trim().to_lowercase();
    let target_is_path = target.starts_with("shell:");
    if let Some(i) = apps.iter().position(|a| a.admin_eligible() && (a.path_is(&folded) || (target_is_path && a.path_is(target)))) {
        return Some(i);
    }
    if has_args || target.is_empty() || target_is_path {
        return None;
    }
    apps.iter().position(|a| a.admin_eligible() && !a.program.is_empty() && a.program.eq_ignore_ascii_case(target))
}

pub(in crate::fly) fn pin_row_index_in(apps: &mut Vec<AppEntry>, w: &[u16], target: &str, has_args: bool, name: impl FnOnce() -> String) -> usize {
    let path = wstr(w);
    let folded = path.trim().to_lowercase();
    // Any row already holding this path (catalog, loose or an earlier pin_only row) is reused as it is.
    if let Some(i) = apps.iter().position(|a| a.path_is(&folded)) {
        return i;
    }
    if let Some(i) = catalog_row_for(apps, &path, target, has_args) {
        return i; // same app as a catalog entry: use that entry's own row (and path)
    }
    let mut app = AppEntry::new(name(), w.to_vec(), false);
    app.pin_only = true;
    apps.push(app);
    apps.len() - 1
}

/// Index of `w` (a pinned path) in `apps`: reuses the catalog row when the pin is that entry — by path in any case, by
/// `shell:AppsFolder\<id>` AUMID (Store/web pins with no arguments) or by plain `.exe` target when neither side has
/// arguments (bar shortcuts, `.exe` pins and drops of a cataloged app keep its row and its admin gate). Any other pin
/// gets a `pin_only` row, never admin-eligible. `name` is computed lazily, only when a row is added.
pub(in crate::fly) fn pin_row_index(apps: &mut Vec<AppEntry>, w: &[u16], name: impl FnOnce() -> String) -> usize {
    let path = wstr(w);
    let folded = path.trim().to_lowercase();
    if let Some(i) = apps.iter().position(|a| a.path_is(&folded)) {
        return i; // exact path already present: no shortcut read needed
    }
    let (target, has_args) = pin_target(&path);
    pin_row_index_in(apps, w, &target, has_args, name)
}
