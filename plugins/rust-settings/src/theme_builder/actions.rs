//! Theme Builder actions: open/close, Apply, Save to `themes.txt`, Share / Import `WINRUST-LOOK-1:`, Restore / Cancel.

use super::{STATE, ThemeDraft, rows, with_draft, with_draft_mut};
use crate::*;
use winrust_common::style as st;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Saved, Style, Opacity, Corners, Aurora, IconVar, ExplorerLook, Tools,
    Side, BarSize, IconSize, AlignLeft, StartLeft, Floating, FlatBar,
}

impl Field {
    pub(crate) fn is_switch(self) -> bool {
        matches!(self, Self::Aurora | Self::AlignLeft | Self::StartLeft | Self::Floating | Self::FlatBar)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action { Open, ResetColors, PickFont, ResetFont, Apply, Save, Share, Import, Restore, Cancel }

/// Closes the builder and discards any unapplied draft without writing anything to disk.
pub(crate) fn close() {
    STATE.with_borrow_mut(|s| *s = None);
}

fn replace_personal_rows(new_rows: Vec<Row>) {
    APP.with_borrow_mut(|a| {
        if let Some(p) = a.pages.get_mut(PERSONAL_PAGE) {
            p.rows = new_rows;
        }
        (a.scroll, a.hover, a.keyed, a.pick, a.armed) = (0, None, None, None, None);
    });
    stale();
}

/// Applies `t` to the system. Respects `atmos::current().is_some()` (never writes `atmosphere.txt`
/// and does not overwrite custom colours or Aurora while an Atmosphere preset is active).
unsafe fn apply_theme(hwnd: HWND, t: &st::Theme) -> std::io::Result<()> {
    let locked = st::atmos::current().is_some();
    t.try_apply(true, locked)?;
    if !locked && let Some(a) = t.extra.aurora {
        glass::set_aurora_enabled(a)?;
    }
    if let Some(flat) = t.extra.flat_bar {
        topbar_opts::write_opt("topbar-flat.txt", u32::from(flat), 0);
    }
    st::broadcast();
    unsafe {
        frame(hwnd);
        refresh_fonts();
    }
    Ok(())
}

fn note_write_err(e: std::io::Error) {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        look::write_denied_note();
    } else {
        note(e.to_string());
    }
}

pub(crate) fn toggle(f: Field) {
    if f == Field::Aurora && st::atmos::current().is_some() {
        note(look::colors::original_hint().into());
        return;
    }
    with_draft_mut(|d| match f {
        Field::Aurora => d.draft.extra.aurora = Some(!d.draft.extra.aurora.unwrap_or(true)),
        Field::AlignLeft => d.draft.extra.align_left = Some(!d.draft.extra.align_left.unwrap_or(false)),
        Field::StartLeft => d.draft.extra.start_left = Some(!d.draft.extra.start_left.unwrap_or(false)),
        Field::Floating => d.draft.extra.floating = Some(!d.draft.extra.floating.unwrap_or(false)),
        Field::FlatBar => d.draft.extra.flat_bar = Some(!d.draft.extra.flat_bar.unwrap_or(false)),
        _ => {}
    });
    stale();
}

pub(crate) unsafe fn pick_color(hwnd: HWND, x: i32, left: i32, right: i32) {
    let Some(i) = look::column(x, left, right, look::SWATCHES) else { return };
    if look::colors_locked() {
        return;
    }
    let Some(cur) = with_draft(|d| d.shown_colors()[i]) else { return };
    if let Some(c) = sys::pick_color(hwnd, cur) {
        with_draft_mut(|d| { d.set_color(i, Some(c), false); });
        stale();
    }
}

pub(crate) unsafe fn run(hwnd: HWND, action: Action) {
    match action {
        Action::Open => {
            STATE.with_borrow_mut(|s| *s = Some(ThemeDraft::from_current()));
            replace_personal_rows(rows::rows());
        }
        Action::ResetColors => {
            if !look::colors_locked() {
                with_draft_mut(|d| { d.reset_colors(false); });
                stale();
            }
        }
        Action::PickFont => {
            let cur = with_draft(|d| d.draft.extra.font.clone())
                .flatten()
                .filter(|f| !f.is_empty())
                .unwrap_or_else(|| st::ui_face().into());
            if let Some(name) = unsafe { input::pick_ui_font(hwnd, &cur) } {
                with_draft_mut(|d| d.draft.extra.font = Some(name));
                replace_personal_rows(rows::rows());
            }
        }
        Action::ResetFont => {
            with_draft_mut(|d| d.draft.extra.font = Some(String::new()));
            replace_personal_rows(rows::rows());
        }
        Action::Apply => {
            if let Some((t, warn_layout)) = with_draft(|d| (d.draft.clone(), d.needs_layout_confirm())) {
                if warn_layout && !input::once_more("tb_apply_layout") {
                    note(tr!("rust_settings.tb_apply_layout_warn").into());
                } else {
                    match unsafe { apply_theme(hwnd, &t) } {
                        Ok(()) => {
                            with_draft_mut(|d| {
                                d.applied = true;
                                d.imported_layout = false;
                            });
                            note(tr!("rust_settings.tb_applied").into());
                        }
                        Err(e) => note_write_err(e),
                    }
                }
            }
        }
        Action::Save => {
            let prefill = with_draft(|d| d.draft.name.clone()).unwrap_or_default();
            unsafe { open_prompt(hwnd, Prompt::ThemeName(prefill)) };
        }
        Action::Share => {
            if let Some(code) = with_draft(|d| {
                let mut t = d.draft.clone();
                if t.name.trim().is_empty() {
                    t.name = t.style.title().to_string();
                }
                t.share_code()
            }) {
                let ok = input::copy_text(hwnd, &code);
                note(if ok {
                    tr!("rust_settings.tb_code_copied")
                } else {
                    tr!("rust_settings.tb_code_copy_failed")
                }.into());
            }
        }
        Action::Import => unsafe { open_prompt(hwnd, Prompt::ThemeImport) },
        Action::Restore => {
            if let Some((reapply, orig)) = with_draft_mut(|d| (d.restore(), d.original.clone())) {
                let res = if reapply { unsafe { apply_theme(hwnd, &orig) } } else { Ok(()) };
                replace_personal_rows(rows::rows());
                match res {
                    Ok(()) => note(tr!("rust_settings.tb_restored").into()),
                    Err(e) => note_write_err(e),
                }
            }
        }
        Action::Cancel => {
            close();
            replace_personal_rows(crate::personal_page_rows());
        }
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// Picks the first free theme name matching `topbar`'s `unique_look_name` rule (case-insensitive):
/// `"Name"` if unused, otherwise `"Name (2)"`, `"Name (3)"`, ...
pub(crate) fn unique_theme_name(list: &[st::Theme], base: &str) -> String {
    let taken = |n: &str| list.iter().any(|t| t.name.to_lowercase() == n.to_lowercase());
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{base} ({i})")).find(|n| !taken(n)).unwrap_or_else(|| base.to_string())
}

pub(crate) fn submit_save(raw: &str) -> Result<String, String> {
    let name: String = raw.replace(['\t', '\r', '\n'], " ").trim().to_string();
    if name.is_empty() {
        return Err(tr!("rust_settings.tb_enter_name").into());
    }
    let mut list = st::themes();
    let final_name = unique_theme_name(&list, &name);
    let Some(t) = with_draft_mut(|d| {
        d.draft.name = final_name.clone();
        d.draft.clone()
    }) else {
        return Err(tr!("rust_settings.tb_closed").into());
    };
    list.push(t);
    st::try_save_themes(&list).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            tr!("rust_settings.tb_write_denied").into()
        } else {
            e.to_string()
        }
    })?;
    Ok(trf!("rust_settings.tb_saved", final_name))
}

pub(crate) fn submit_import(code: &str) -> Result<String, String> {
    let Some(parsed) = st::Theme::from_share_code(code) else {
        return Err(tr!("rust_settings.tb_invalid_code").into());
    };
    let has_layout = parsed.extra.has_layout_changes();
    let Some(dropped_font) = with_draft_mut(|d| d.load_imported(parsed, st::font_family_installed)) else {
        return Err(tr!("rust_settings.tb_closed").into());
    };
    stale();
    Ok(match (dropped_font, has_layout) {
        (true, true) => tr!("rust_settings.tb_loaded_no_font_layout"),
        (true, false) => tr!("rust_settings.tb_loaded_no_font"),
        (false, true) => tr!("rust_settings.tb_loaded_layout"),
        (false, false) => tr!("rust_settings.tb_loaded"),
    }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_theme_name_preserves_existing_looks_case_insensitively() {
        let mk = |name: &str| st::Theme { name: name.into(), ..st::Theme::default() };
        let list = vec![mk("Night"), mk("night (2)")];
        assert_eq!(unique_theme_name(&list, "Day"), "Day");
        assert_eq!(unique_theme_name(&list, "NIGHT"), "NIGHT (3)");
        assert_eq!(unique_theme_name(&[mk("Night")], "night"), "night (2)");
    }
}
