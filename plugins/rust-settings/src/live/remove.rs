//! Removing one of the user's own wallpaper videos from Videos\WinRust Wallpapers (#2062).
//! Never a Wallpaper Engine Workshop item or anything else outside that folder.

use super::engine::{engine_take_off, engine_where};
use super::{RUN, RUN_NAME, is_video, own_dir};
use crate::*;
use std::path::{Path, PathBuf};
use winrust_common::live_wallpaper::Live;

/// A path made comparable: `\` separators, no trailing one, lower case.
fn key(p: &Path) -> String {
    p.to_string_lossy().replace('/', r"\").trim_end_matches('\\').to_lowercase()
}

/// Whether `path` is a video of the user's own folder (a row that offers the delete button).
pub(crate) fn in_own(path: &str) -> bool {
    let p = Path::new(path);
    is_video(p) && own_dir().zip(p.parent()).is_some_and(|(d, par)| key(&d) == key(par))
}

/// The file behind `path` when it is one of the user's own videos: a video file whose folder is `dir` once resolved
/// (`..` and links do not escape it). None for anything else, including every Wallpaper Engine project.
pub(super) fn removable(dir: &Path, path: &Path) -> Option<PathBuf> {
    if !is_video(path) || !path.is_file() {
        return None;
    }
    let dir = std::fs::canonicalize(dir).ok()?;
    let file = std::fs::canonicalize(path).ok()?;
    file.parent().is_some_and(|f| key(f) == key(&dir)).then_some(file)
}

/// Whether our player's settings name `file` on any display.
fn named(live: &Live, file: &Path) -> bool {
    let k = key(file);
    [live.video.as_str()]
        .into_iter()
        .chain(live.per.iter().map(|(_, v)| v.as_str()))
        .any(|v| !v.is_empty() && key(Path::new(v)) == k)
}

/// Takes every reference to `file` out of our player's settings: every display showing it goes to what it shows
/// without its own choice (the desktop). True when one was there.
fn forget(live: &mut Live, file: &Path) -> bool {
    let k = key(file);
    let mut had = false;
    if !live.video.is_empty() && key(Path::new(&live.video)) == k {
        live.video.clear();
        had = true;
    }
    for (_, v) in live.per.iter_mut().filter(|(_, v)| !v.is_empty() && key(Path::new(v)) == k) {
        v.clear();
        had = true;
    }
    had
}

/// Whether `file` plays now: by Wallpaper Engine on some display, or by our player.
fn playing(live: &Live, file: &Path) -> bool {
    named(live, file) || super::engine().is_some_and(|exe| !engine_where(&exe, file).is_empty())
}

/// Stops `file` playing before it goes: out of our player's settings, and out of Wallpaper Engine's on every monitor it
/// shows it on.
fn stop(live: &mut Live, file: &Path) -> Result<(), String> {
    if forget(live, file) {
        live.save().map_err(|e| e.to_string())?;
        if !live.active() {
            sys::set_hkcu_string(RUN, RUN_NAME, ""); // nothing left to start at sign-in
        }
    }
    if let Some(exe) = super::engine() {
        let monitors = engine_where(&exe, file);
        if !monitors.is_empty() {
            engine_take_off(&exe, &monitors);
        }
    }
    Ok(())
}

/// Deletes one of the user's own videos. When it is playing, playback stops first (the player holds the file open, so
/// the delete is tried again while it lets go). Nothing else is ever touched.
pub(crate) fn remove_own(path: &Path) -> Result<(), String> {
    let dir = own_dir().ok_or_else(|| "Videos?".to_string())?;
    let file = match removable(&dir, path) {
        Some(f) => f,
        None if !path.exists() => return Ok(()), // already gone: the list just drops it
        None => return Err(t!("Это не ваше видео", "That is not one of your videos", ja: "自分の動画ではありません", pt: "Esse não é um dos seus vídeos", zh: "这不是你的视频", cs: "Toto není jedno z vašich videí", es: "Ese no es uno de tus vídeos", de: "Das ist keines Ihrer Videos", fr: "Ce n’est pas une de vos vidéos", tr: "Bu sizin videolarınızden değil", tw: "這不是您的影片", ko: "내 동영상이 아닙니다", uk: "Це не ваше відео").into()),
    };
    let mut live = Live::load();
    let was_playing = playing(&live, &file);
    if was_playing {
        stop(&mut live, &file)?;
    }
    let mut last = None;
    for attempt in 0..if was_playing { 40 } else { 6 } {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        match std::fs::remove_file(&file) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => last = Some(e),
        }
    }
    Err(last.map_or_else(|| "?".to_string(), |e| e.to_string()))
}

/// Whether the pointer (`x`, `y` device px) is on the delete button of row `row`: the right end of its row.
pub(crate) fn remove_hit(a: &App, cw: i32, row: usize, x: i32, y: i32) -> bool {
    let p = |v: i32| (v as f64 * (a.dpi as f64 / 96.0)) as i32;
    let (_, r) = crate::draw::col(cw, a.dpi);
    let top = p(ROWS_TOP + ROW_H * row as i32) - p(a.scroll);
    x >= r - p(48) && x < r - p(16) && y >= top && y < top + p(ROW_H)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(path: &str) -> Live {
        Live { video: path.into(), ..Live::default() }
    }

    #[test]
    fn only_videos_in_the_own_folder_are_removable() {
        let base = std::env::temp_dir().join(format!("winrust-remove-{}", std::process::id()));
        let own = base.join("WinRust Wallpapers");
        let other = base.join("workshop");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let video = own.join("Rain.mp4");
        std::fs::write(&video, b"x").unwrap();
        let outside = other.join("Other.mp4");
        std::fs::write(&outside, b"x").unwrap();
        let project = other.join("project.json");
        std::fs::write(&project, b"{}").unwrap();
        let note = own.join("note.txt");
        std::fs::write(&note, b"x").unwrap();
        assert!(removable(&own, &video).is_some());
        assert!(removable(&own, &outside).is_none(), "a video outside the folder");
        assert!(removable(&own, &other).is_none(), "a folder");
        assert!(removable(&own, &project).is_none(), "a Wallpaper Engine project");
        assert!(removable(&own, &note).is_none(), "not a video");
        assert!(removable(&own, &own.join("missing.mp4")).is_none(), "nothing there");
        assert!(removable(&own, &own.join("..").join("workshop").join("Other.mp4")).is_none(), ".. does not get in");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn workshop_items_and_videos_elsewhere_are_not_ours() {
        assert!(!in_own(r"C:\Games\Steam\steamapps\workshop\content\431960\1\project.json"));
        assert!(!in_own(r"C:\Games\Steam\steamapps\workshop\content\431960\1\rain.mp4"));
        assert!(!in_own("rain.mp4"));
    }

    #[test]
    fn a_removed_video_leaves_every_display_it_played_on() {
        let rain = Path::new(r"C:\Users\a\Videos\WinRust Wallpapers\Rain.mp4");
        let sea = Path::new(r"C:\Videos\Sea.mp4");
        let mut live = one(r"C:\Users\a\Videos\WinRust Wallpapers\Rain.mp4");
        live.set_video(Some(r"\\?\DISPLAY#A"), r"c:/users/a/videos/winrust wallpapers/Rain.mp4");
        live.set_video(Some(r"\\?\DISPLAY#B"), r"C:\Videos\Sea.mp4");
        assert!(named(&live, rain) && named(&live, sea));
        assert!(forget(&mut live, rain), "it was playing");
        assert!(!named(&live, rain), "the main choice and the display's own one are gone");
        assert_eq!(live.video_for(r"\\?\DISPLAY#B"), Some(r"C:\Videos\Sea.mp4"), "another display keeps its video");
        assert_eq!(live.video_for(r"\\?\DISPLAY#A"), None, "the display shows the desktop");
        assert!(!forget(&mut live, rain), "already gone");
    }

    #[test]
    fn the_delete_button_is_the_right_end_of_its_row() {
        let a = App { dpi: 96, ..App::default() };
        let (_, r) = crate::draw::col(940, 96);
        assert!(remove_hit(&a, 940, 0, r - 24, ROWS_TOP + 10));
        assert!(!remove_hit(&a, 940, 0, r - 60, ROWS_TOP + 10), "the row body is a play click");
        assert!(!remove_hit(&a, 940, 0, r - 8, ROWS_TOP + 10), "the margin");
        assert!(!remove_hit(&a, 940, 1, r - 24, ROWS_TOP + 10), "another row");
        assert!(remove_hit(&a, 940, 1, r - 24, ROWS_TOP + ROW_H + 10));
    }
}
