//! Choose the shared pictures independently of the per-display picker and of Night Light.
use crate::*;
use std::{path::{Path, PathBuf}, sync::{OnceLock, mpsc}};
use winrust_common::{style::{self, windows_theme}, wallpaper::{self, theme::{Preferences, static_background}}};

#[derive(Clone, Copy)]
pub(crate) enum Action { Picture(bool), Follow, NightLight }

pub(crate) fn rows() -> Vec<Row> {
    use Op::ThemeWallpaper;
    vec![
        Row::Header(tr!("rust_settings.theme_pictures").into()),
        Row::Cycle(tr!("rust_settings.light").into(), || label(true), ThemeWallpaper(Action::Picture(true))),
        Row::Cycle(tr!("rust_settings.dark").into(), || label(false), ThemeWallpaper(Action::Picture(false))),
        hinted(Row::Switch(tr!("rust_settings.follow_app_theme").into(),
            || Preferences::load().ok().map(|p| p.enabled), ThemeWallpaper(Action::Follow)),
            tr!("rust_settings.follow_app_theme_hint")),
        hinted(Row::Switch(tr!("rust_settings.theme_by_night_light").into(),
            || Preferences::load().ok().map(|p| p.night_light), ThemeWallpaper(Action::NightLight)),
            tr!("rust_settings.theme_by_night_light_hint")),
    ]
}

fn label(light: bool) -> String {
    let prefs = Preferences::load().unwrap_or_default();
    prefs.picture(light).and_then(Path::file_name)
        .map_or_else(|| tr!("rust_settings.not_set").into(), |s| s.to_string_lossy().into_owned())
}

pub(crate) fn run(hwnd: HWND, action: Action) {
    let picture = if let Action::Picture(_) = action {
        let Some(file) = sys::pick_file(hwnd, &backdrop::image_filter()) else { return };
        Some(PathBuf::from(file))
    } else { None };
    // Keep clicks in order while GDI+ validates large pictures and Windows broadcasts a change.
    static QUEUE: OnceLock<mpsc::Sender<(Action, Option<PathBuf>)>> = OnceLock::new();
    let tx = QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for (action, picture) in rx {
                match update(action, picture) {
                    Ok(()) => ping_page(),
                    Err(e) => note(e),
                }
            }
        });
        tx
    });
    let _ = tx.send((action, picture));
}

fn check(picture: &Path) -> Result<(), String> {
    if !picture.is_file() || !wallpaper::readable(picture) {
        return Err(trf!("rust_settings.cannot_read_theme_picture", picture.display()));
    }
    Ok(())
}

/// If a theme change is pending, replacing the picture still on screen would
/// leave the desktop outside the new pair. Finish that transition here.
fn apply_after_pick(old: &Preferences, light: bool) -> Result<Option<bool>, String> {
    if !old.following() { return Ok(None); }
    let current = windows_theme::apps_light();
    if light == current { return Ok(Some(current)); }
    if let Some(target) = old.next(current) {
        check(target)?;
        return Ok(Some(current));
    }
    Ok(None)
}

fn update(action: Action, picture: Option<PathBuf>) -> Result<(), String> {
    let old = Preferences::load().map_err(|e| e.to_string())?;
    let mut next = old.clone();
    let apply = match action {
        Action::Picture(light) => {
            let Some(path) = picture else { return Ok(()) };
            check(&path)?;
            if light { next.light = Some(path); } else { next.dark = Some(path); }
            apply_after_pick(&old, light)?
        }
        Action::Follow => {
            next.enabled = !old.enabled;
            if next.enabled {
                let (Some(day), Some(night)) = (&next.light, &next.dark) else {
                    return Err(tr!("rust_settings.choose_both_pictures").into());
                };
                check(day)?;
                check(night)?;
                if !static_background() { return Err(tr!("rust_settings.static_picture_required").into()); }
            }
            next.enabled.then(windows_theme::apps_light)
        }
        Action::NightLight => {
            next.night_light = !old.night_light;
            None
        }
    };
    if (apply.is_some() || (next.night_light && !old.night_light)) && (style::high_contrast() || style::caelestia()) {
        return Err(tr!("rust_settings.theme_automation_paused").into());
    }
    next.save(&old).map_err(|e| e.to_string())?;
    if let Some(file) = apply.and_then(|light| next.picture(light)).and_then(Path::to_str)
        && !wallpaper::set(file) {
        old.save(&next).map_err(|e| e.to_string())?;
        return Err(super::refused());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_pickers_and_independent_switches_are_reachable() {
        let v = rows();
        assert!(matches!(&v[1], Row::Cycle(_, _, Op::ThemeWallpaper(Action::Picture(true)))));
        assert!(matches!(&v[2], Row::Cycle(_, _, Op::ThemeWallpaper(Action::Picture(false)))));
        assert!(matches!(&v[3], Row::Hint(r, _) if matches!(**r, Row::Switch(_, _, Op::ThemeWallpaper(Action::Follow)))));
        assert!(matches!(&v[4], Row::Hint(r, _) if matches!(**r, Row::Switch(_, _, Op::ThemeWallpaper(Action::NightLight)))));
    }
}
