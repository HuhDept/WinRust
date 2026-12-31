//! Follow the app theme from the desktop only. A slow picture or a hung window receiving
//! WM_SETTINGCHANGE must never block the desktop or start overlapping switches.
use std::{
    path::{Path, PathBuf},
    sync::{OnceLock, mpsc::{SyncSender, sync_channel}},
    time::{Duration, Instant},
};
use winrust_common::{night_light, style::{self, windows_theme}, wallpaper::{self, theme::Preferences}};

pub(super) fn poll() {
    static WAKE: OnceLock<SyncSender<()>> = OnceLock::new();
    let tx = WAKE.get_or_init(|| {
        let (tx, rx) = sync_channel(1);
        std::thread::spawn(move || {
            let mut state = Follow::default();
            while rx.recv().is_ok() { state.tick(); }
        });
        tx
    });
    let _ = tx.try_send(());
}

#[derive(Default)]
struct Follow {
    night: Option<bool>,
    failed: Option<(PathBuf, Instant)>,
}

fn blocked() -> bool {
    // Caelestia derives the theme from the picture. Feeding the theme back into it can oscillate.
    style::high_contrast() || style::caelestia()
}

impl Follow {
    fn tick(&mut self) {
        let Ok(prefs) = Preferences::load() else { return };
        if (!prefs.enabled && !prefs.night_light) || blocked() {
            *self = Self::default();
            return;
        }
        if prefs.night_light {
            self.sync_night(night_light::on(), |light| match windows_theme::set_light(light) {
                Ok(changed) => {
                    if changed { windows_theme::broadcast(); }
                    true
                }
                Err(_) => false,
            });
        } else {
            self.night = None;
        }
        if !prefs.enabled { return; }
        let Some(target) = prefs.next(windows_theme::apps_light()) else {
            self.failed = None;
            return;
        };
        self.attempt(target, Instant::now(), || {
            if !target.is_file() || !wallpaper::readable(target) { return false; }
            // A large file can take seconds. Recheck the choice, theme and current desktop before committing.
            if blocked() || Preferences::load().ok().as_ref().and_then(|p| p.next(windows_theme::apps_light())) != Some(target) {
                return true;
            }
            target.to_str().is_some_and(wallpaper::set)
        });
    }

    /// Apply on entry and at a transition. Manual colour choices stand until the next transition.
    fn sync_night(&mut self, on: Option<bool>, set_light: impl FnOnce(bool) -> bool) {
        if let Some(on) = on && self.night != Some(on) && set_light(!on) {
            self.night = Some(on);
        }
    }

    /// Do not keep decoding a broken file every two seconds. A different choice is immediate.
    fn attempt(&mut self, target: &Path, now: Instant, apply: impl FnOnce() -> bool) {
        if self.failed.as_ref().is_some_and(|(p, retry)| p == target && now < *retry) { return; }
        self.failed = (!apply()).then(|| (target.to_owned(), now + Duration::from_secs(60)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_light_applies_on_entry_and_transitions_and_retries_a_failed_change() {
        let mut state = Follow::default();
        let mut lights = Vec::new();
        for (night, success) in [(None, true), (Some(false), true), (Some(false), true), (Some(true), false),
                                 (Some(true), true), (None, true), (Some(true), true), (Some(false), true)] {
            state.sync_night(night, |light| { lights.push(light); success });
        }
        assert_eq!(lights, [true, false, false, true]);
    }

    #[test]
    fn a_missing_or_broken_picture_backs_off_but_does_not_block_a_new_choice() {
        let mut state = Follow::default();
        let now = Instant::now();
        let p = Path::new("a.png");
        state.attempt(p, now, || false);
        state.attempt(p, now + Duration::from_secs(2), || panic!());
        state.attempt(p, now + Duration::from_secs(60), || true);
        assert!(state.failed.is_none());
        state.attempt(p, now, || false);
        state.attempt(Path::new("b.png"), now, || true);
        assert!(state.failed.is_none());
    }
}
