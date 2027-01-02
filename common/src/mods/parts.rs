//! A mod widget drawn by the bar: the parts a `widget` block may return (`#{ draw: [...] }`) and their line in
//! widgets.txt. The bar draws them in its theme's colours — or in an explicit per-part `#RRGGBB` / named colour so
//! gauges and labels can shift colour according to live load.
//!
//! A drawn widget's line starts with `\u{1}`, its parts separated by `\u{1F}`: `t<text>`, `g<v,v,..>`, `m<v>`, `r<v>`,
//! `b<v>` or `b<v>+` (charging), `i<name>`. Optional colour-state tokens (`cRRGGBB` to set colour for following parts,
//! `c-` to reset to theme ink) are emitted as separate `\u{1F}` tokens so older readers that do not understand `c`
//! skip only the colour token and still paint every shape and text cleanly.

/// The mark that starts a drawn widget's line.
pub const MARK: char = '\u{1}';
const SEP: char = '\u{1F}';
/// At most this many parts in one widget.
pub const MAX_PARTS: usize = 8;
/// At most this many values in a graph.
pub const MAX_GRAPH: usize = 12;

/// The small icons a widget may show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon { Sun, Moon, Cloud, Partly, Rain, Snow, Fog, Storm, Up, Down, Dot, Clock }

const ICONS: [(Icon, &str); 12] = [
    (Icon::Sun, "sun"), (Icon::Moon, "moon"), (Icon::Cloud, "cloud"), (Icon::Partly, "partly"), (Icon::Rain, "rain"), (Icon::Snow, "snow"),
    (Icon::Fog, "fog"), (Icon::Storm, "storm"), (Icon::Up, "up"), (Icon::Down, "down"), (Icon::Dot, "dot"), (Icon::Clock, "clock"),
];

impl Icon {
    pub fn from_name(s: &str) -> Option<Icon> {
        ICONS.iter().find(|(_, n)| n.eq_ignore_ascii_case(s.trim())).map(|&(i, _)| i)
    }
    pub fn name(self) -> &'static str {
        ICONS.iter().find(|(i, _)| *i == self).map_or("", |&(_, n)| n)
    }
}

/// One piece of a drawn widget. Percentages are 0..=100.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Text(String),
    /// bars, oldest first, like the bar's own processor graph
    Graph(Vec<u8>),
    /// a level along a short track
    Meter(u8),
    /// progress round a ring
    Ring(u8),
    /// a battery with its charge; true = charging (a bolt)
    Battery(u8, bool),
    Icon(Icon),
}

/// Target surfaces where a mod widget should appear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    #[default]
    All,
    Bar,
    Mini,
    Open,
    BarMini,
    BarOpen,
    Island,
}

impl Placement {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "bar" | "taskbar" => Self::Bar,
            "mini" | "idle" => Self::Mini,
            "open" | "expanded" => Self::Open,
            "bar+mini" | "bar_mini" | "bmini" => Self::BarMini,
            "bar+open" | "bar_open" | "bopen" => Self::BarOpen,
            "island" => Self::Island,
            _ => Self::All,
        }
    }
    pub fn token(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Bar => Some("pbar"),
            Self::Mini => Some("pmini"),
            Self::Open => Some("popen"),
            Self::BarMini => Some("pbmini"),
            Self::BarOpen => Some("pbopen"),
            Self::Island => Some("pisland"),
        }
    }
    pub fn on_bar(self) -> bool {
        matches!(self, Self::All | Self::Bar | Self::BarMini | Self::BarOpen)
    }
    pub fn on_mini(self) -> bool {
        matches!(self, Self::All | Self::Mini | Self::BarMini | Self::Island)
    }
    pub fn on_open(self) -> bool {
        matches!(self, Self::All | Self::Open | Self::BarOpen | Self::Island)
    }
}

/// A part paired with an optional RGB colour (`0x00RRGGBB`). `None` uses the bar's theme ink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Styled {
    pub part: Part,
    pub color: Option<u32>,
}

impl Styled {
    pub fn plain(part: Part) -> Self {
        Self { part, color: None }
    }
    pub fn colored(part: Part, color: Option<u32>) -> Self {
        Self { part, color: color.map(|c| c & 0x00FF_FFFF) }
    }
}

/// Parses `#RRGGBB`, `#RGB`, or a small set of standard colour names into `0x00RRGGBB`.
pub fn parse_color(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 {
            return u32::from_str_radix(hex, 16).ok().map(|v| v & 0x00FF_FFFF);
        }
        if hex.len() == 3 {
            let b = hex.as_bytes();
            let d = |c: u8| -> Option<u32> { (c as char).to_digit(16).map(|n| n * 17) };
            return Some((d(b[0])? << 16) | (d(b[1])? << 8) | d(b[2])?);
        }
        return None;
    }
    match s.to_ascii_lowercase().as_str() {
        "green" | "ok" | "good" | "low" => Some(0x30D158),
        "yellow" | "mid" => Some(0xFFD60A),
        "amber" | "orange" | "warn" | "high" => Some(0xFF9F0A),
        "red" | "crit" | "critical" | "error" => Some(0xFF453A),
        "cyan" | "cool" | "net" => Some(0x38BDF8),
        "blue" => Some(0x0A84FF),
        "purple" | "violet" => Some(0xBF5AF2),
        "magenta" | "pink" => Some(0xFF375F),
        "white" => Some(0xFFFFFF),
        "gray" | "grey" | "dim" => Some(0x9898A0),
        _ => None,
    }
}

fn pct(v: f64) -> u8 {
    if v.is_nan() { 0 } else { v.round().clamp(0.0, 100.0) as u8 }
}

impl Part {
    /// A graph from any numbers, clamped to 0..=100, the newest `MAX_GRAPH` kept.
    pub fn graph(values: impl IntoIterator<Item = f64>) -> Part {
        let v: Vec<u8> = values.into_iter().map(pct).collect();
        Part::Graph(v[v.len().saturating_sub(MAX_GRAPH)..].to_vec())
    }
    pub fn meter(v: f64) -> Part { Part::Meter(pct(v)) }
    pub fn ring(v: f64) -> Part { Part::Ring(pct(v)) }
    pub fn battery(v: f64, charging: bool) -> Part { Part::Battery(pct(v), charging) }
}

/// Text without the characters the line format uses, on one line.
fn clean(s: &str) -> String {
    s.chars().map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c }).filter(|&c| c != MARK && c != SEP && !c.is_control()).collect()
}

/// Styled parts as one widgets.txt line, kept to `MAX_PARTS` and `max_text`.
/// Colour changes are emitted as standalone `cRRGGBB` / `c-` tokens so older decoders ignore them and still draw
/// every part in theme ink.
pub fn encode_styled(parts: &[Styled], max_text: usize) -> String {
    encode_styled_placed(parts, max_text, Placement::All)
}

/// Like [`encode_styled`], also emitting an optional `p<target>` placement token (ignored by older readers).
pub fn encode_styled_placed(parts: &[Styled], max_text: usize, place: Placement) -> String {
    let mut left = max_text;
    let mut count = 0usize;
    let mut cur_color: Option<u32> = None;
    let mut out: Vec<String> = Vec::new();
    if let Some(tok) = place.token() {
        out.push(tok.to_string());
    }
    for item in parts {
        if count == MAX_PARTS {
            break;
        }
        let body = match &item.part {
            Part::Text(t) => {
                let t: String = clean(t).chars().take(left).collect();
                left -= t.chars().count();
                if t.trim().is_empty() { continue }
                format!("t{t}")
            }
            Part::Graph(v) if v.is_empty() => continue,
            Part::Graph(v) => format!("g{}", v.iter().take(MAX_GRAPH).map(|x| x.min(&100).to_string()).collect::<Vec<_>>().join(",")),
            Part::Meter(v) => format!("m{}", v.min(&100)),
            Part::Ring(v) => format!("r{}", v.min(&100)),
            Part::Battery(v, c) => format!("b{}{}", v.min(&100), if *c { "+" } else { "" }),
            Part::Icon(i) => format!("i{}", i.name()),
        };
        let want = item.color.map(|c| c & 0x00FF_FFFF);
        if want != cur_color {
            match want {
                Some(rgb) => out.push(format!("c{rgb:06X}")),
                None => out.push("c-".to_string()),
            }
            cur_color = want;
        }
        out.push(body);
        count += 1;
    }
    if count == 0 { String::new() } else { format!("{MARK}{}", out.join(&SEP.to_string())) }
}

/// The parts as one widgets.txt line, kept to the limits: `MAX_PARTS` parts, `max_text` characters of text in all,
/// empty texts and graphs left out. An empty string when nothing is left to draw.
pub fn encode(parts: &[Part], max_text: usize) -> String {
    let styled: Vec<Styled> = parts.iter().cloned().map(Styled::plain).collect();
    encode_styled(&styled, max_text)
}

/// Reads the optional target placement token (`pbar`, `pmini`, `popen`, ...) from a widgets.txt line.
pub fn decode_placement(line: &str) -> Placement {
    let Some(body) = line.strip_prefix(MARK) else { return Placement::All };
    for raw in body.split(SEP) {
        if let Some(rest) = raw.strip_prefix('p') {
            return Placement::parse(rest);
        }
    }
    Placement::All
}

/// Decodes a drawn widget's line into styled parts; `None` for a plain text line. Unknown or broken parts are skipped.
pub fn decode_styled(line: &str) -> Option<Vec<Styled>> {
    let body = line.strip_prefix(MARK)?;
    let num = |s: &str| s.trim().parse::<f64>().ok();
    let mut cur_color: Option<u32> = None;
    let mut out = Vec::new();
    for raw in body.split(SEP) {
        if out.len() == MAX_PARTS {
            break;
        }
        if raw.starts_with('p') {
            continue;
        }
        if let Some(rest) = raw.strip_prefix('c') {
            if rest == "-" {
                cur_color = None;
                continue;
            }
            if rest.len() == 6 && rest.is_char_boundary(6) {
                if let Ok(rgb) = u32::from_str_radix(rest, 16) {
                    cur_color = Some(rgb & 0x00FF_FFFF);
                }
                continue;
            }
            // Unknown or malformed `c...` token: skip safely without disturbing previous colour.
            continue;
        }
        let mut ch = raw.chars();
        let Some(kind) = ch.next() else { continue };
        let rest = ch.as_str();
        let part = match kind {
            't' if !rest.is_empty() => Some(Part::Text(rest.to_string())),
            'g' => Some(Part::graph(rest.split(',').filter_map(num))).filter(|g| *g != Part::Graph(vec![])),
            'm' => num(rest).map(Part::meter),
            'r' => num(rest).map(Part::ring),
            'b' => num(rest.trim_end_matches('+')).map(|v| Part::battery(v, rest.ends_with('+'))),
            'i' => Icon::from_name(rest).map(Part::Icon),
            _ => None,
        };
        if let Some(part) = part {
            out.push(Styled { part, color: cur_color });
        }
    }
    Some(out)
}

/// The parts of a drawn widget's line; None for a plain text line. Unknown or broken parts are skipped.
pub fn decode(line: &str) -> Option<Vec<Part>> {
    decode_styled(line).map(|v| v.into_iter().map(|s| s.part).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_go_through_a_line_and_back() {
        let parts = vec![Part::Graph(vec![0, 50, 100]), Part::Text("34%".into()), Part::Meter(47), Part::Ring(60), Part::Battery(72, true), Part::Battery(9, false), Part::Icon(Icon::Cloud)];
        let line = encode(&parts, 40);
        assert!(line.starts_with(MARK) && !line.contains('\n'));
        assert_eq!(decode(&line), Some(parts));
    }

    #[test]
    fn styled_parts_preserve_colors_and_remain_readable_by_legacy_decoders() {
        let styled = vec![
            Styled::colored(Part::Graph(vec![10, 80]), Some(0x30D158)),
            Styled::colored(Part::Text("CPU 80%".into()), Some(0xFF9F0A)),
            Styled::plain(Part::Ring(42)),
            Styled::colored(Part::Icon(Icon::Down), Some(0x38BDF8)),
        ];
        let line = encode_styled(&styled, 40);
        // Legacy decoder skips `c...` tokens and still sees every part intact:
        assert!(line.contains(&format!("{SEP}g10,80{SEP}")));
        assert!(line.contains(&format!("{SEP}tCPU 80%{SEP}")));
        assert_eq!(decode_styled(&line), Some(styled));
        assert_eq!(decode(&line), Some(vec![Part::Graph(vec![10, 80]), Part::Text("CPU 80%".into()), Part::Ring(42), Part::Icon(Icon::Down)]));
    }

    #[test]
    fn color_parser_accepts_hex_and_names() {
        assert_eq!(parse_color("#30D158"), Some(0x30D158));
        assert_eq!(parse_color(" #0f8 "), Some(0x00FF88));
        assert_eq!(parse_color("red"), Some(0xFF453A));
        assert_eq!(parse_color("green"), Some(0x30D158));
        assert_eq!(parse_color("yellow"), Some(0xFFD60A));
        assert_eq!(parse_color("not-a-color"), None);
        assert_eq!(parse_color("#12345"), None);
    }

    #[test]
    fn a_plain_line_is_not_drawn() {
        assert_eq!(decode("CPU 34%"), None);
        assert_eq!(decode_styled("CPU 34%"), None);
    }

    #[test]
    fn limits_hold() {
        let long = Part::Text("x".repeat(30));
        let line = encode(&[long.clone(), long.clone(), Part::Meter(5)], 40);
        let back = decode(&line).unwrap();
        let text: usize = back.iter().map(|p| if let Part::Text(t) = p { t.chars().count() } else { 0 }).sum();
        assert_eq!(text, 40);
        assert_eq!(back.last(), Some(&Part::Meter(5)));
        assert_eq!(encode(&[Part::Text("  ".into()), Part::Graph(vec![])], 40), ""); // nothing to draw: an empty line
        let many = vec![Part::Icon(Icon::Dot); 20];
        assert_eq!(decode(&encode(&many, 40)).unwrap().len(), MAX_PARTS);
        assert_eq!(Part::graph((0..30).map(|v| v as f64)), Part::Graph((18..30).collect()));
    }

    #[test]
    fn values_are_clamped_and_text_cleaned() {
        assert_eq!(Part::meter(140.0), Part::Meter(100));
        assert_eq!(Part::ring(-3.0), Part::Ring(0));
        assert_eq!(Part::battery(f64::NAN, false), Part::Battery(0, false));
        let line = encode(&[Part::Text("a\nb\u{1}\u{1F}c".into())], 40);
        assert_eq!(decode(&line), Some(vec![Part::Text("a bc".into())]));
    }

    #[test]
    fn broken_parts_are_skipped() {
        let line = format!("{MARK}m{SEP}x1{SEP}cZZZ{SEP}iunknown{SEP}g{SEP}r55{SEP}cFF00AA{SEP}b80+");
        assert_eq!(decode_styled(&line), Some(vec![Styled::plain(Part::Ring(55)), Styled::colored(Part::Battery(80, true), Some(0xFF00AA))]));
        assert_eq!(Icon::from_name(" Partly "), Some(Icon::Partly));
    }

    #[test]
    fn unicode_control_chars_and_malformed_color_tokens_never_panic() {
        let weird_inputs = [
            format!("{MARK}c12345{SEP}c{SEP}c---{SEP}tПривет🚀\u{0}\u{7}OK{SEP}c00FF00{SEP}t↓12.4M"),
            format!("{MARK}c日本語{SEP}cABCDEF{SEP}m50{SEP}c-{SEP}r75"),
            format!("{MARK}{SEP}{SEP}c1234567{SEP}t✓"),
        ];
        for raw in &weird_inputs {
            let decoded = decode_styled(raw).expect("marked line decodes");
            let re = encode_styled(&decoded, 40);
            let clean = decode_styled(&re).expect("re-encoded line decodes");
            assert_eq!(clean.len(), decoded.len());
            assert_eq!(encode_styled(&clean, 40), re, "re-encoding must be idempotent and strip control chars");
        }
    }

    #[test]
    fn placement_tokens_round_trip_and_filter_cleanly() {
        let styled = vec![Styled::colored(Part::Text("GPU 40%".into()), Some(0x30D158))];
        for (p, b, m, o) in [
            (Placement::All, true, true, true),
            (Placement::Bar, true, false, false),
            (Placement::Mini, false, true, false),
            (Placement::Open, false, false, true),
            (Placement::BarMini, true, true, false),
            (Placement::BarOpen, true, false, true),
            (Placement::Island, false, true, true),
        ] {
            let line = encode_styled_placed(&styled, 40, p);
            assert_eq!(decode_placement(&line), p);
            assert_eq!((p.on_bar(), p.on_mini(), p.on_open()), (b, m, o));
            assert_eq!(decode_styled(&line), Some(styled.clone()));
        }
    }
}
