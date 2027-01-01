//! Folder Details preferences. Never save automatic hiding or widths forced by a narrow window.
use super::*;

const KEYS: [&str; 5] = ["name", "date", "type", "size", "availability"];
pub(super) const FLOOR: i32 = 48;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Preferences {
    hidden: [bool; 5],
    // Logical pixels; zero means automatic. Name only has its own width in fitted mode.
    widths: [i32; 5],
}

impl Preferences {
    fn parse(text: &str) -> Self {
        let mut p = Self::default();
        for line in text.lines() {
            let mut fields = line.split_whitespace();
            let Some(key) = fields.next() else { continue };
            let Some(k) = KEYS.iter().position(|&name| name == key) else { continue };
            if let Some(width) = fields.next().and_then(|s| s.parse::<i32>().ok()) {
                let floor = if k == 0 { 200 } else { FLOOR };
                if width == 0 || (floor..=8192).contains(&width) {
                    p.widths[k] = width;
                    p.hidden[k] = k != 0 && fields.next() == Some("hidden");
                }
            }
        }
        p
    }

    fn text(self) -> String {
        use std::fmt::Write;
        let mut text = String::new();
        for (k, key) in KEYS.iter().enumerate() {
            let flag = if self.hidden[k] { " hidden" } else { "" };
            let _ = writeln!(text, "{key} {}{flag}", self.widths[k]);
        }
        text
    }

    pub(super) fn fitted_name(self) -> i32 { sc(self.widths[0]) }
    pub(super) fn automatic(self, k: usize) -> bool { !self.hidden[k] && self.widths[k] == 0 }

    /// Override measured widths only for columns the user has adjusted. A dormant cloud column stays dormant.
    pub(super) fn apply(self, want: &mut [i32; 4], min: &mut [i32; 4]) {
        for i in 0..4 {
            if self.hidden[i + 1] || min[i] == 0 {
                want[i] = 0;
                min[i] = 0;
            } else if self.widths[i + 1] != 0 {
                want[i] = sc(self.widths[i + 1]);
                min[i] = want[i].min(min[i].max(sc(FLOOR)));
            }
        }
    }

    fn remember(&mut self, from: [i32; 5], to: [i32; 5], fitted: bool) {
        for k in usize::from(!fitted)..5 {
            if from[k] > 0 && to[k] > 0 && from[k] != to[k] {
                self.widths[k] = ((to[k] as f32 / scale()).round() as i32).clamp(if k == 0 { 200 } else { FLOOR }, 8192);
            }
        }
    }
}

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("APPDATA")?).join("rust-explorer").join("details-columns.txt"))
}

fn load() -> Preferences {
    path().and_then(|file| fs::read_to_string(file).ok()).map_or_else(Preferences::default, |s| Preferences::parse(&s))
}

thread_local! {
    static PREFS: Cell<Preferences> = Cell::new(if cfg!(test) { Preferences::default() } else { load() });
}

pub(super) fn current() -> Preferences { PREFS.get() }

fn change(edit: impl FnOnce(&mut Preferences)) {
    // Another window may have changed an unrelated column since this one opened.
    let mut p = load();
    edit(&mut p);
    PREFS.set(p);
    if let Some(file) = path() { let _ = winrust_common::user_fs::write_atomic(file, p.text()); }
}

pub(in crate::ui) fn remember_drag(from: [i32; 5], to: [i32; 5], fitted: bool) {
    change(|p| p.remember(from, to, fitted));
}

pub(super) fn hidden(k: usize) -> bool { current().hidden[k] }
pub(super) fn toggle_column(k: usize) { change(|p| p.hidden[k] = !p.hidden[k]); }
pub(super) fn reset_columns() { change(|p| *p = Preferences::default()); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_columns_keep_their_preferred_width_across_dpi_changes() {
        set_dpi(144);
        let mut p = Preferences::default();
        p.remember([420, 240, 120, 100, 0], [540, 120, 120, 100, 0], false);
        p.hidden[1] = true;
        p.hidden[4] = true;
        let mut restored = Preferences::parse(&p.text());
        set_dpi(96);
        let mut want = [160, 80, 65, 210];
        let mut min = want;
        restored.apply(&mut want, &mut min);
        assert_eq!(want, [0, 80, 65, 0]);
        assert_eq!(min, want);
        assert_eq!(restored.fitted_name(), 0);
        restored.hidden[1] = false;
        let mut min = [160, 80, 65, 210];
        restored.apply(&mut want, &mut min);
        assert_eq!(want[0], 80);
    }

    #[test]
    fn stale_cloud_width_and_invalid_settings_cannot_hide_name_or_revive_availability() {
        let p = Preferences::parse("name 0 hidden\nsize -30\ntype 2147483647\navailability 180\ndate 0 hidden\n");
        let mut want = [150, 100, 70, 180];
        let mut min = [150, 100, 70, 0];
        p.apply(&mut want, &mut min);
        assert_eq!(want, [0, 100, 70, 0]);
        assert!(p.automatic(0));
    }
}
