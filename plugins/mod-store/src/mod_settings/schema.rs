//! The settings of a script mod: what its head comments say about them and what its ini file holds.
//! - `// @setting key | label | kind | options`: kind is bool, int (`0..100`), enum (`a,b,c`), color or text
//! - `// @preset name | key=value,key=value`: several settings at once
//! - `// @swatch key | option | #RRGGBB,#RRGGBB`: the colours drawn next to an option of an enum
use crate::Rgb;
use winrust_common::mods::parts::parse_color;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    Bool,
    Enum(Vec<String>),
    Int(i64, i64),
    Color,
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub key: String,
    pub label: String,
    pub kind: Kind,
    pub value: String,
}

impl Row {
    pub fn on(&self) -> bool {
        self.value.eq_ignore_ascii_case("true")
    }
    /// The next (or the previous) option, the other state of a switch, the next step of a number.
    pub fn step(&mut self, back: bool) {
        match &self.kind {
            Kind::Bool => self.value = (!self.on()).to_string(),
            Kind::Enum(all) => {
                let i = all.iter().position(|o| *o == self.value).unwrap_or(0);
                self.value = all[(i + if back { all.len() - 1 } else { 1 }) % all.len()].clone();
            }
            Kind::Int(lo, hi) => {
                let by = if *hi >= 1000 { 10 } else if *hi <= 10 { 1 } else { 5 };
                let v = self.value.parse::<i64>().unwrap_or(*lo);
                self.value = if back { v.saturating_sub(by) } else { v.saturating_add(by) }.clamp(*lo, *hi).to_string();
            }
            Kind::Color | Kind::Text => {}
        }
    }
    /// A typed value as it may be saved: a number inside its range, no line breaks.
    pub fn tidy(&mut self) {
        self.value = self.value.replace(['\r', '\n'], " ").trim().to_string();
        if let Kind::Int(lo, hi) = self.kind {
            self.value = self.value.parse::<i64>().unwrap_or(lo).clamp(lo, hi).to_string();
        }
    }
    pub fn valid(&self) -> bool {
        self.kind != Kind::Color || self.value.trim().is_empty() || parse_color(&self.value).is_some()
    }
}

/// The fields of the `// @tag a | b | c` comments.
fn tagged<'a>(src: &'a str, tag: &'a str) -> impl Iterator<Item = Vec<&'a str>> {
    src.lines().filter_map(move |l| {
        let rest = l.trim().strip_prefix("//")?.trim_start().strip_prefix('@')?.strip_prefix(tag)?;
        rest.starts_with(char::is_whitespace).then(|| rest.split('|').map(str::trim).collect())
    })
}

fn list(s: &str) -> impl Iterator<Item = &str> {
    s.split(',').map(str::trim).filter(|x| !x.is_empty())
}

pub(super) fn rgb_of(s: &str) -> Option<Rgb> {
    parse_color(s).map(|c| ((c >> 16) as u8, (c >> 8) as u8, c as u8))
}

pub(super) type Presets = Vec<(String, Vec<(String, String)>)>;

pub(super) fn presets(src: &str) -> Presets {
    let pair = |s: &str| s.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string()));
    tagged(src, "preset").filter(|f| f.len() > 1 && !f[0].is_empty()).map(|f| (f[0].to_string(), list(f[1]).filter_map(pair).collect())).collect()
}

/// (setting, option, its colours)
pub(super) type Swatches = Vec<(String, String, Vec<Rgb>)>;

pub(super) fn swatches(src: &str) -> Swatches {
    tagged(src, "swatch").filter(|f| f.len() > 2).map(|f| (f[0].to_string(), f[1].to_string(), list(f[2]).filter_map(rgb_of).take(4).collect())).collect()
}

fn kind_of(name: &str, options: &str) -> Kind {
    match name.to_ascii_lowercase().as_str() {
        "bool" => Kind::Bool,
        "color" => Kind::Color,
        "enum" if list(options).next().is_some() => Kind::Enum(list(options).map(str::to_string).collect()),
        "int" => {
            let range = options.split_once("..").and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
            let (lo, hi) = range.filter(|(lo, hi)| lo <= hi).unwrap_or((0, 100));
            Kind::Int(lo, hi)
        }
        _ => Kind::Text,
    }
}

/// For a setting the mod says nothing about.
fn guess(value: &str) -> Kind {
    if ["true", "false"].iter().any(|b| value.eq_ignore_ascii_case(b)) {
        Kind::Bool
    } else if value.starts_with('#') && parse_color(value).is_some() {
        Kind::Color
    } else if value.parse::<i64>().is_ok_and(|n| (0..=10_000).contains(&n)) {
        Kind::Int(0, 10_000)
    } else {
        Kind::Text
    }
}

fn entry(line: &str) -> Option<(&str, &str)> {
    let l = line.trim_start_matches('\u{FEFF}').trim();
    if l.starts_with(['#', ';']) { None } else { l.split_once('=').map(|(k, v)| (k.trim(), v.trim())) }
}

/// The settings in the ini file: first the ones the mod describes, in its order, then the rest.
pub(super) fn rows(src: &str, ini: &str) -> Vec<Row> {
    let mut left: Vec<(&str, &str)> = ini.lines().filter_map(entry).collect();
    let mut out = vec![];
    for f in tagged(src, "setting") {
        let Some(i) = left.iter().position(|(k, _)| *k == f[0]) else { continue };
        let (key, value) = left.remove(i);
        let label = f.get(1).filter(|l| !l.is_empty()).map_or_else(|| key.replace('_', " "), |l| l.to_string());
        let kind = kind_of(f.get(2).unwrap_or(&""), f.get(3).unwrap_or(&""));
        out.push(Row { key: key.to_string(), label, kind, value: value.to_string() });
    }
    out.extend(left.into_iter().map(|(k, v)| Row { key: k.to_string(), label: k.replace('_', " "), kind: guess(v), value: v.to_string() }));
    out
}

/// The ini text with the new values: comments and lines of other kinds stay as they are.
pub(super) fn update(ini: &str, rows: &[Row]) -> String {
    let mut left: Vec<&Row> = rows.iter().collect();
    let mut out = String::new();
    for line in ini.split_inclusive('\n') {
        match entry(line).and_then(|(k, _)| left.iter().position(|r| r.key == k)) {
            Some(i) => {
                let r = left.remove(i);
                out.push_str(&format!("{} = {}\n", r.key, r.value));
            }
            None => out.push_str(line),
        }
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    left.iter().for_each(|r| out.push_str(&format!("{} = {}\n", r.key, r.value)));
    out
}

pub(super) fn apply_preset(rows: &mut [Row], values: &[(String, String)]) {
    for (k, v) in values {
        if let Some(r) = rows.iter_mut().find(|r| r.key == *k) {
            r.value = v.clone();
            r.tidy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "\
// name: Test
// @setting show   | Show it  | bool  |
// @setting look   | Look     | enum  | plain,bright
// @setting warn   | Warn at  | int   | 0..100
// @setting tint   |          | color |
// @setting absent | Not used | bool  |
// @settings nothing
// @preset Loud | show=true,look=bright,warn=500,unknown=1
// @swatch look | bright | #FF0000,nonsense,#00FF00
";
    const INI: &str = "\u{FEFF}# my comment\r\nbroken line\r\nshow = false\r\nlook = plain\r\nwarn = 85\r\ntint = #30D158\r\nextra = 12\r\n";

    #[test]
    fn rows_come_from_the_comments_and_the_ini() {
        let r = rows(SRC, INI);
        assert_eq!(r.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["show", "look", "warn", "tint", "extra"]);
        assert_eq!(r[1].kind, Kind::Enum(vec!["plain".into(), "bright".into()]));
        assert_eq!(r[2].kind, Kind::Int(0, 100));
        assert_eq!((r[3].label.as_str(), &r[3].kind), ("tint", &Kind::Color));
        assert_eq!(r[4].kind, Kind::Int(0, 10_000));
    }

    #[test]
    fn saving_keeps_everything_else_in_the_file() {
        let mut r = rows(SRC, INI);
        r[1].value = "bright".into();
        let s = update(INI, &r);
        assert!(s.starts_with("\u{FEFF}# my comment\r\nbroken line\r\n"));
        assert!(s.contains("look = bright\n") && s.contains("extra = 12\n"));
        assert_eq!(rows(SRC, &s), r);
        assert!(update("", &r).starts_with("show = false\n"));
    }

    #[test]
    fn presets_and_swatches() {
        let p = presets(SRC);
        assert_eq!(p[0].0, "Loud");
        let mut r = rows(SRC, INI);
        apply_preset(&mut r, &p[0].1);
        assert_eq!(r.iter().map(|r| r.value.as_str()).collect::<Vec<_>>(), ["true", "bright", "100", "#30D158", "12"]);
        assert_eq!(swatches(SRC), [("look".to_string(), "bright".to_string(), vec![(255, 0, 0), (0, 255, 0)])]);
    }

    #[test]
    fn values_step_and_stay_in_range() {
        let mut r = rows(SRC, INI);
        r[1].step(true);
        assert_eq!(r[1].value, "bright");
        for _ in 0..9 { r[2].step(false); }
        assert_eq!(r[2].value, "100");
        r[2].value = "abc".into();
        r[2].tidy();
        assert_eq!(r[2].value, "0");
        r[3].value = "#12".into();
        assert!(!r[3].valid());
    }

    #[test]
    fn the_mods_in_the_store_describe_their_settings() {
        let src = include_str!("../../../../mods/byteon-stats.rhai");
        let names: Vec<&str> = tagged(src, "setting").map(|f| f[0]).collect();
        assert!(!presets(src).is_empty() && !swatches(src).is_empty());
        for (preset, values) in presets(src) {
            for (k, _) in values {
                assert!(names.contains(&k.as_str()), "{preset} sets the unknown {k}");
            }
        }
    }
}
