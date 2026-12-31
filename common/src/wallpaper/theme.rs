//! Per-user static pictures for the two Windows app modes. Only the WinRust desktop follows them.
use std::{io, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub light: Option<PathBuf>,
    pub dark: Option<PathBuf>,
    pub enabled: bool,
    /// Independently switch Windows and apps when Night Light changes.
    pub night_light: bool,
}

fn file() -> io::Result<PathBuf> {
    let root = std::env::var_os("APPDATA").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(root).join(r"WinRust\wallpaper-theme.txt"))
}

fn valid(s: &str) -> bool {
    !s.contains(['\0', '\r', '\n']) && Path::new(s).is_absolute() && Path::new(s).file_name().is_some()
}

impl Preferences {
    pub fn load() -> io::Result<Self> {
        Self::read(&file()?)
    }

    fn read(path: &Path) -> io::Result<Self> {
        let text = crate::style::read_or_missing(path)?;
        let mut result = Self::default();
        let (mut enabled, mut night) = (None, None);
        for line in text.trim_start_matches('\u{feff}').lines().filter(|s| !s.is_empty()) {
            match line.split_once('=') {
                Some(("light", s)) if result.light.is_none() && valid(s) => result.light = Some(s.into()),
                Some(("dark", s)) if result.dark.is_none() && valid(s) => result.dark = Some(s.into()),
                Some(("enabled", v @ ("0" | "1"))) if enabled.is_none() => enabled = Some(v == "1"),
                Some(("night_light", v @ ("0" | "1"))) if night.is_none() => night = Some(v == "1"),
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
        result.enabled = enabled.unwrap_or(false);
        result.night_light = night.unwrap_or(false);
        Ok(result)
    }

    /// A picture may have taken a while to decode. Do not overwrite edits made during that time.
    pub fn save(&self, previous: &Self) -> io::Result<()> {
        self.save_at(&file()?, previous)
    }

    fn save_at(&self, path: &Path, previous: &Self) -> io::Result<()> {
        if Self::read(path)? != *previous { return Err(io::ErrorKind::WouldBlock.into()); }
        let mut text = format!("enabled={}\nnight_light={}\n", self.enabled as u8, self.night_light as u8);
        for (name, picture) in [("light", &self.light), ("dark", &self.dark)] {
            if let Some(p) = picture {
                let s = p.to_str().filter(|s| valid(s)).ok_or(io::ErrorKind::InvalidInput)?;
                text.push_str(&format!("{name}={s}\n"));
            }
        }
        crate::style::write_atomic_bytes(path, text.as_bytes())
    }

    pub fn picture(&self, light: bool) -> Option<&Path> {
        if light { self.light.as_deref() } else { self.dark.as_deref() }
    }

    /// A third picture is a manual override. Compare Windows' chosen path even if the old file
    /// was moved, rather than the fallback TranscodedWallpaper the desktop may now be painting.
    fn target(&self, light: bool, current: &str) -> Option<&Path> {
        let (from, to) = (self.picture(!light)?, self.picture(light)?);
        (self.enabled && from.to_str()?.eq_ignore_ascii_case(current)
            && !to.to_str()?.eq_ignore_ascii_case(current)).then_some(to)
    }

    pub fn next(&self, light: bool) -> Option<&Path> {
        if !self.enabled { return None; }
        let target = self.target(light, &super::value()?)?;
        static_background().then_some(target)
    }

    /// Whether a change to the current slot should be applied immediately in Settings.
    pub fn following(&self) -> bool {
        self.enabled && super::value().is_some_and(|s| {
            [&self.light, &self.dark].into_iter().flatten().any(|p| p.to_string_lossy().eq_ignore_ascii_case(&s))
        }) && static_background()
    }
}

/// Neither switch out of solid colour, slideshow or Spotlight nor displace a video.
/// Static per-monitor overrides continue to take precedence over the shared picture.
pub fn static_background() -> bool {
    matches!(crate::reg::get_dword(super::BACKGROUND, "BackgroundType"), None | Some(0))
        && !crate::live_wallpaper::Live::load().active()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> Preferences {
        Preferences {
            light: Some(r"C:\照片\晴 = 天.png".into()), dark: Some(r"D:\Night.jpg".into()),
            enabled: true, night_light: false,
        }
    }

    #[test]
    fn switches_in_both_directions_without_overriding_a_manual_choice() {
        let mut p = pair();
        assert_eq!(p.target(true, r"d:\NIGHT.jpg"), p.light.as_deref());
        assert_eq!(p.target(false, r"C:\照片\晴 = 天.png"), p.dark.as_deref());
        for light in [true, false] {
            assert_eq!(p.target(light, r"C:\other.jpg"), None);
            assert_eq!(p.target(light, p.picture(light).unwrap().to_str().unwrap()), None);
        }
        p.enabled = false;
        assert_eq!(p.target(true, r"D:\Night.jpg"), None);
        p.enabled = true;
        p.light = None;
        assert_eq!(p.target(true, r"D:\Night.jpg"), None);
        p.light = Some(r"d:\night.JPG".into());
        assert_eq!(p.target(true, r"D:\Night.jpg"), None);
    }

    #[test]
    fn round_trip_and_refuse_stale_or_damaged_settings() {
        let dir = std::env::temp_dir().join(format!("wr-theme-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir(&dir).unwrap();
        let f = dir.join("theme.txt");
        let off = Preferences::read(&f).unwrap();
        assert_eq!(off, Preferences::default());
        let p = pair();
        p.save_at(&f, &off).unwrap();
        assert_eq!(Preferences::read(&f).unwrap(), p);
        let next = Preferences { enabled: false, night_light: true, ..p.clone() };
        next.save_at(&f, &p).unwrap();
        assert!(p.save_at(&f, &p).is_err());
        assert_eq!(Preferences::read(&f).unwrap(), next);
        let bad = Preferences { light: Some("C:\\pic\nnight_light=1".into()), ..p.clone() };
        assert!(bad.save_at(&f, &next).is_err());
        assert_eq!(Preferences::read(&f).unwrap(), next);
        for bytes in [b"dark=relative.jpg".as_slice(), b"light=\xff", b"enabled=1\nenabled=0", b"night_light=yes", b"other=1"] {
            std::fs::write(&f, bytes).unwrap();
            assert!(p.save_at(&f, &off).is_err());
            assert_eq!(std::fs::read(&f).unwrap(), bytes);
        }
        std::fs::remove_file(&f).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
