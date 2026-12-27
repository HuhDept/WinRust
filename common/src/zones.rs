//! Zones for dragging a window with Shift held: the grids of `%APPDATA%\topbar-zones.txt`. The bar reads it when a drag
//! starts, the settings app rewrites single lines of it. Which pixels a zone covers is the bar's own business.
use std::path::{Path, PathBuf};

pub const FILE: &str = "topbar-zones.txt";
/// Space around the zones the settings offer, in px at 100 %.
pub const GAPS: [i32; 8] = [0, 4, 8, 12, 16, 24, 32, 48];
const MAX_COLS: usize = 12;
const MAX_ROWS: usize = 6;
const MAX_GAP: i32 = 200;

pub const SEED: &str = "\u{FEFF}# WinRust: zones for dragging a window with Shift held. Read again at every drag.
#
# super-ultrawide: monitors at least 3 times as wide as high (32:9)
# ultrawide: at least 2.1 times (21:9)
# other: every other monitor
# The numbers are the widths of the columns, in proportion to each other; \"x 2\" after them: in two rows. off = no zones.
#   30 40 30     1 1 1     1 1 x 2     1 x 3
# gap: space around the zones, in pixels at 100 % scale
#
# Drop on the line between two zones to fill both.

super-ultrawide = 25 50 25
ultrawide = off
other = off
gap = 16
";

/// The kinds of monitors that have a layout of their own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    SuperUltrawide,
    Ultrawide,
    Other,
}

impl Class {
    pub const ALL: [Class; 3] = [Class::SuperUltrawide, Class::Ultrawide, Class::Other];

    pub fn of(width: i32, height: i32) -> Self {
        let (w, h) = (i64::from(width), i64::from(height));
        if w >= 3 * h {
            Class::SuperUltrawide
        } else if 10 * w >= 21 * h {
            Class::Ultrawide
        } else {
            Class::Other
        }
    }

    pub fn key(self) -> &'static str {
        ["super-ultrawide", "ultrawide", "other"][self as usize]
    }
}

/// Columns by their shares, the same in every row. No columns: no zones.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Grid {
    pub cols: Vec<f64>,
    pub rows: usize,
}

/// What the settings offer for every kind of monitor.
pub const PRESETS: [&str; 13] =
    ["off", "50 50", "60 40", "40 60", "70 30", "30 70", "1 1 1", "25 50 25", "30 40 30", "1 1 1 1", "1 1 x 2", "1 x 2", "1 x 3"];

impl Grid {
    /// "25 50 25", "25/50/25", "1 1 x 2"; `off` or nothing: no zones. None when it cannot be read.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().to_ascii_lowercase();
        if s.is_empty() || s == "off" {
            return Some(Self::default());
        }
        let (cols, rows) = match s.split_once('x') {
            Some((c, r)) => (c, r.trim().parse().ok()?),
            None => (s.as_str(), 1),
        };
        let cols: Vec<f64> = cols
            .split(|c: char| c.is_whitespace() || matches!(c, '/' | ',' | '%'))
            .filter(|p| !p.is_empty())
            .map(|p| p.parse::<f64>().ok().filter(|n| (0.1..=10_000.0).contains(n)))
            .collect::<Option<_>>()?;
        ((1..=MAX_COLS).contains(&cols.len()) && (1..=MAX_ROWS).contains(&rows)).then_some(Self { cols, rows })
    }

    pub fn is_off(&self) -> bool {
        self.cols.is_empty()
    }

    /// As it stands in the file.
    pub fn text(&self) -> String {
        if self.is_off() {
            return "off".into();
        }
        let cols = self.cols.iter().map(f64::to_string).collect::<Vec<_>>().join(" ");
        if self.rows > 1 { format!("{cols} x {}", self.rows) } else { cols }
    }

    fn percents(&self) -> Vec<f64> {
        let sum: f64 = self.cols.iter().sum();
        self.cols.iter().map(|c| c * 100.0 / sum).collect()
    }

    /// "25 / 50 / 25 %"; with rows also how many zones across and down: "50 / 50 % (2 × 2)".
    pub fn label(&self) -> String {
        let cols = self.percents().iter().map(|p| format!("{p:.0}")).collect::<Vec<_>>().join(" / ");
        if self.rows > 1 { format!("{cols} % ({} × {})", self.cols.len(), self.rows) } else { format!("{cols} %") }
    }

    /// The same places on the screen, whatever numbers they are written with.
    pub fn same(&self, o: &Self) -> bool {
        self.is_off() == o.is_off()
            && (self.is_off() || self.rows == o.rows)
            && self.cols.len() == o.cols.len()
            && self.percents().iter().zip(o.percents()).all(|(a, b)| (a - b).abs() < 0.05)
    }

    /// The width in percent one number can set: the left of two columns, the middle of three with equal sides.
    pub fn main(&self) -> Option<i32> {
        let p = self.percents();
        match p[..] {
            [left, _] => Some(left.round() as i32),
            [left, middle, right] if (left - right).abs() < 0.05 => Some(middle.round() as i32),
            _ => None,
        }
    }

    pub fn with_main(&self, percent: i32) -> Self {
        let p = f64::from(percent.clamp(5, 95));
        let cols = match self.cols.len() {
            2 => vec![p, 100.0 - p],
            3 => vec![(100.0 - p) / 2.0, p, (100.0 - p) / 2.0],
            _ => self.cols.clone(),
        };
        Self { cols, rows: self.rows }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Zones {
    grids: [Grid; 3],
    pub gap: i32,
}

impl Default for Zones {
    fn default() -> Self {
        Self { grids: [Grid { cols: vec![25.0, 50.0, 25.0], rows: 1 }, Grid::default(), Grid::default()], gap: 16 }
    }
}

impl Zones {
    /// A line that cannot be read leaves its default.
    pub fn parse(text: &str) -> Self {
        let mut z = Self::default();
        for line in text.trim_start_matches('\u{FEFF}').lines() {
            let Some((key, value)) = line.split('#').next().unwrap_or("").split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            if let Some(c) = Class::ALL.into_iter().find(|c| key.eq_ignore_ascii_case(c.key())) {
                if let Some(g) = Grid::parse(value) {
                    z.grids[c as usize] = g;
                }
            } else if key.eq_ignore_ascii_case("gap") {
                z.gap = value.parse().map_or(z.gap, |g: i32| g.clamp(0, MAX_GAP));
            }
        }
        z
    }

    pub fn grid(&self, c: Class) -> &Grid {
        &self.grids[c as usize]
    }

    /// The same with another layout for `c` and another gap.
    pub fn with(mut self, c: Class, g: Grid, gap: i32) -> Self {
        self.grids[c as usize] = g;
        self.gap = gap.clamp(0, MAX_GAP);
        self
    }

    pub fn is_off(&self) -> bool {
        self.grids.iter().all(Grid::is_off)
    }

    pub fn load() -> Self {
        path().and_then(|p| std::fs::read(p).ok()).map_or_else(Self::default, |b| Self::parse(&String::from_utf8_lossy(&b)))
    }
}

pub fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(FILE))
}

/// `text` with `key = value`: in the place of the old line, else at the end. Comments and the other lines stay.
fn with_line(text: &str, key: &str, value: &str) -> String {
    let is_it = |l: &str| l.trim_start_matches('\u{FEFF}').split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key));
    let line = format!("{key} = {value}");
    let mut found = false;
    let mut out = String::new();
    for l in text.lines() {
        out.push_str(if is_it(l) { &line } else { l });
        found |= is_it(l);
        out.push_str("\r\n");
    }
    if !found {
        out.push_str(&line);
        out.push_str("\r\n");
    }
    out
}

fn set(key: &str, value: &str) {
    if let Some(p) = path() {
        set_in(&p, key, value);
    }
}

fn set_in(p: &Path, key: &str, value: &str) {
    let text = match std::fs::read(p) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SEED.into(),
        Err(_) => return, // there is one, only not readable now: the user's layouts must not be written over
    };
    let _ = crate::style::write_atomic_bytes(p, with_line(&text, key, value).as_bytes());
}

pub fn set_grid(c: Class, g: &Grid) {
    set(c.key(), &g.text());
}

pub fn set_gap(px: i32) {
    set("gap", &px.clamp(0, MAX_GAP).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(s: &str) -> Grid {
        Grid::parse(s).unwrap()
    }

    #[test]
    fn monitors_are_told_apart_by_their_shape() {
        assert_eq!([(5120, 1440), (3840, 1080)].map(|(w, h)| Class::of(w, h)), [Class::SuperUltrawide; 2]);
        assert_eq!([(2560, 1080), (3440, 1440), (3840, 1600)].map(|(w, h)| Class::of(w, h)), [Class::Ultrawide; 3]);
        assert_eq!([(1920, 1080), (1920, 1200), (1080, 1920)].map(|(w, h)| Class::of(w, h)), [Class::Other; 3]);
    }

    #[test]
    fn the_file_is_read_forgivingly() {
        assert_eq!(Zones::parse(SEED), Zones::default());
        let z = Zones::parse("Super-Ultrawide = 1/2, 1 # mine\r\nultrawide=50 50\r\nother = 1 1 X 2\r\ngap=0\r\n");
        assert_eq!((z.grid(Class::SuperUltrawide), z.grid(Class::Ultrawide), z.grid(Class::Other)), (&g("1 2 1"), &g("50 50"), &g("1 1 x 2")));
        assert_eq!(z.gap, 0);
        for bad in ["25 a 25", "-5 50", "0 0", "nan 1", "1 1 x", "1 1 x 0", "1 1 x 99", "x 2"] {
            assert_eq!(Grid::parse(bad), None, "{bad}");
            assert_eq!(Zones::parse(&format!("super-ultrawide = {bad}")), Zones::default(), "{bad}");
        }
        assert_eq!(Grid::parse(&"1 ".repeat(MAX_COLS + 1)), None);
        assert_eq!((Zones::parse("gap = wide").gap, Zones::parse("gap = 9999").gap), (16, 200));
        assert!(Zones::parse("super-ultrawide = off").is_off() && !Zones::default().is_off());
    }

    #[test]
    fn every_preset_is_readable_different_and_survives_the_file() {
        let all = PRESETS.map(g);
        for (i, a) in all.iter().enumerate() {
            assert!(g(&a.text()).same(a));
            assert!(all[i + 1..].iter().all(|b| !a.same(b)), "{a:?}");
        }
        assert!(g("1 1").same(&g("50 50")) && g("1 2 1").same(&g("25 50 25")));
        assert_eq!([g("1 1 1").label(), g("25 50 25").label(), g("1 1 x 2").label()], ["33 / 33 / 33 %", "25 / 50 / 25 %", "50 / 50 % (2 × 2)"]);
    }

    #[test]
    fn one_number_sets_the_width_of_the_main_column() {
        assert_eq!([g("25 50 25").main(), g("60 40").main(), g("1 1 1 1").main(), g("20 50 30").main(), g("1").main(), g("off").main()], [Some(50), Some(60), None, None, None, None]);
        assert_eq!(g("25 50 25").with_main(45).text(), "27.5 45 27.5");
        assert_eq!(g("1 1 x 2").with_main(70).text(), "70 30 x 2");
    }

    #[test]
    fn a_choice_reaches_the_file_with_and_without_one() {
        let p = std::env::temp_dir().join(format!("winrust-zones-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let read = || Zones::parse(&std::fs::read_to_string(&p).unwrap());
        set_in(&p, "gap", "8"); // none yet: the defaults and their comments come with it
        assert_eq!(read(), Zones { gap: 8, ..Zones::default() });
        set_in(&p, "other", "60 40");
        set_in(&p, "other", "1 1 x 2");
        assert_eq!((read().grid(Class::Other), read().gap), (&g("1 1 x 2"), 8));
        assert_eq!(std::fs::read_to_string(&p).unwrap().matches("other = ").count(), 1);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn one_line_changes_and_the_rest_stays() {
        let t = with_line(SEED, "other", "60 40");
        assert!(t.starts_with('\u{FEFF}') && t.contains("# gap: space around") && t.contains("\r\nother = 60 40\r\n"));
        let z = Zones::parse(&t);
        assert_eq!((z.grid(Class::Other), z.grid(Class::SuperUltrawide), z.gap), (&g("60 40"), &g("25 50 25"), 16));
        // a file from before a key existed, and one that starts with the key
        assert_eq!(with_line("gap = 4", "ultrawide", "1 1"), "gap = 4\r\nultrawide = 1 1\r\n");
        assert_eq!(with_line("\u{FEFF}gap = 4\r\n", "gap", "8"), "gap = 8\r\n");
    }
}
