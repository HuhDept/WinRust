//! The launcher as a command bar, step 2: a calculator and unit conversion. "12*37", "(4+5)/3", "2^10",
//! "15% of 80", "5 km in miles", "100 f to c", "2 gb in mb". The answer is the first row; Enter copies it. A query
//! that starts with `=` asks for the calculator only (and shows a plain number too). Pure and tested.

/// An answer: the row's text, and what Enter copies.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub label: String,
    pub copy: String,
}

/// The answer to `query`, if it is a sum or a conversion.
pub fn answer(query: &str) -> Option<Answer> {
    let q = query.trim();
    let (q, forced) = match q.strip_prefix('=') {
        Some(rest) => (rest.trim(), true),
        None => (q, false),
    };
    if q.is_empty() {
        return None;
    }
    if let Some(a) = convert(q) {
        return Some(a);
    }
    if let Some(a) = percent_of(q) {
        return Some(a);
    }
    let mut p = Parser { s: q.as_bytes(), i: 0, ops: 0 };
    let v = p.expr()?;
    p.space();
    if p.i != p.s.len() || !v.is_finite() || (p.ops == 0 && !forced) {
        return None;
    }
    let n = number(v);
    Some(Answer { label: format!("= {n}"), copy: n })
}

/// "15% of 80", "15 % of 80".
fn percent_of(q: &str) -> Option<Answer> {
    let lower = q.to_lowercase();
    let (pct, of) = lower.split_once(" of ")?;
    let pct: f64 = parse_num(pct.trim().strip_suffix('%')?.trim())?;
    let of: f64 = parse_num(of.trim())?;
    let n = number(pct / 100.0 * of);
    Some(Answer { label: format!("= {n}"), copy: n })
}

fn parse_num(s: &str) -> Option<f64> {
    s.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A number as it is shown and copied: at most 10 decimals, no trailing zeros, no "-0".
pub fn number(v: f64) -> String {
    if v.abs() >= 1e15 {
        return format!("{v:e}");
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// A small expression parser: + - * / ^ %, parentheses, unary minus; `x` and `×` multiply, `÷` divides.
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    /// How many operators were read: a lone number is no sum.
    ops: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }

    /// The next operator, as one of + - * / ^ (multi-byte × and ÷ included).
    fn peek_op(&mut self) -> Option<(u8, usize)> {
        self.space();
        let rest = &self.s[self.i..];
        match rest.first()? {
            c @ (b'+' | b'-' | b'*' | b'/' | b'^') => Some((*c, 1)),
            b'x' | b'X' => Some((b'*', 1)),
            _ if rest.starts_with("×".as_bytes()) => Some((b'*', "×".len())),
            _ if rest.starts_with("÷".as_bytes()) => Some((b'/', "÷".len())),
            _ => None,
        }
    }

    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        while let Some((op @ (b'+' | b'-'), n)) = self.peek_op() {
            self.i += n;
            self.ops += 1;
            let r = self.term()?;
            v = if op == b'+' { v + r } else { v - r };
        }
        Some(v)
    }

    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        while let Some((op @ (b'*' | b'/'), n)) = self.peek_op() {
            self.i += n;
            self.ops += 1;
            let r = self.power()?;
            v = if op == b'*' { v * r } else { v / r };
        }
        Some(v)
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if let Some((b'^', n)) = self.peek_op() {
            self.i += n;
            self.ops += 1;
            let e = self.power()?; // right to left: 2^3^2 = 2^9
            return Some(base.powf(e));
        }
        Some(base)
    }

    fn unary(&mut self) -> Option<f64> {
        if let Some((b'-', n)) = self.peek_op() {
            self.i += n;
            return Some(-self.unary()?);
        }
        if let Some((b'+', n)) = self.peek_op() {
            self.i += n;
            return self.unary();
        }
        let mut v = self.atom()?;
        // "15%" is 0.15
        self.space();
        if self.s.get(self.i) == Some(&b'%') {
            self.i += 1;
            self.ops += 1;
            v /= 100.0;
        }
        Some(v)
    }

    fn atom(&mut self) -> Option<f64> {
        self.space();
        if self.s.get(self.i) == Some(&b'(') {
            self.i += 1;
            let v = self.expr()?;
            self.space();
            if self.s.get(self.i) != Some(&b')') {
                return None;
            }
            self.i += 1;
            return Some(v);
        }
        let start = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.' || *c == b',') {
            self.i += 1;
        }
        if self.i == start {
            return None;
        }
        parse_num(std::str::from_utf8(&self.s[start..self.i]).ok()?)
    }
}

/// What a unit measures; units convert only within one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dim {
    Length,
    Mass,
    Temperature,
    Data,
    Time,
    Volume,
    Speed,
}

/// A unit: the names it is typed as, what it measures, and its size in the dimension's base unit (temperatures
/// convert by formula).
struct Unit {
    names: &'static [&'static str],
    short: &'static str,
    dim: Dim,
    factor: f64,
}

const UNITS: &[Unit] = &[
    Unit { names: &["mm", "millimeter", "millimeters", "millimetre", "millimetres"], short: "mm", dim: Dim::Length, factor: 0.001 },
    Unit { names: &["cm", "centimeter", "centimeters", "centimetre", "centimetres"], short: "cm", dim: Dim::Length, factor: 0.01 },
    Unit { names: &["m", "meter", "meters", "metre", "metres"], short: "m", dim: Dim::Length, factor: 1.0 },
    Unit { names: &["km", "kilometer", "kilometers", "kilometre", "kilometres"], short: "km", dim: Dim::Length, factor: 1000.0 },
    Unit { names: &["in", "inch", "inches", "\""], short: "in", dim: Dim::Length, factor: 0.0254 },
    Unit { names: &["ft", "foot", "feet", "'"], short: "ft", dim: Dim::Length, factor: 0.3048 },
    Unit { names: &["yd", "yard", "yards"], short: "yd", dim: Dim::Length, factor: 0.9144 },
    Unit { names: &["mi", "mile", "miles"], short: "mi", dim: Dim::Length, factor: 1609.344 },
    Unit { names: &["mg", "milligram", "milligrams"], short: "mg", dim: Dim::Mass, factor: 0.001 },
    Unit { names: &["g", "gram", "grams"], short: "g", dim: Dim::Mass, factor: 1.0 },
    Unit { names: &["kg", "kilo", "kilos", "kilogram", "kilograms"], short: "kg", dim: Dim::Mass, factor: 1000.0 },
    Unit { names: &["t", "tonne", "tonnes", "ton", "tons"], short: "t", dim: Dim::Mass, factor: 1_000_000.0 },
    Unit { names: &["oz", "ounce", "ounces"], short: "oz", dim: Dim::Mass, factor: 28.349523125 },
    Unit { names: &["lb", "lbs", "pound", "pounds"], short: "lb", dim: Dim::Mass, factor: 453.59237 },
    Unit { names: &["st", "stone", "stones"], short: "st", dim: Dim::Mass, factor: 6350.29318 },
    Unit { names: &["c", "°c", "celsius"], short: "°C", dim: Dim::Temperature, factor: 0.0 },
    Unit { names: &["f", "°f", "fahrenheit"], short: "°F", dim: Dim::Temperature, factor: 0.0 },
    Unit { names: &["k", "kelvin"], short: "K", dim: Dim::Temperature, factor: 0.0 },
    // Sizes the way Windows shows them: a kilobyte is 1024 bytes.
    Unit { names: &["b", "byte", "bytes"], short: "B", dim: Dim::Data, factor: 1.0 },
    Unit { names: &["kb", "kib", "kilobyte", "kilobytes"], short: "KB", dim: Dim::Data, factor: 1024.0 },
    Unit { names: &["mb", "mib", "megabyte", "megabytes"], short: "MB", dim: Dim::Data, factor: 1_048_576.0 },
    Unit { names: &["gb", "gib", "gigabyte", "gigabytes"], short: "GB", dim: Dim::Data, factor: 1_073_741_824.0 },
    Unit { names: &["tb", "tib", "terabyte", "terabytes"], short: "TB", dim: Dim::Data, factor: 1_099_511_627_776.0 },
    Unit { names: &["ms", "millisecond", "milliseconds"], short: "ms", dim: Dim::Time, factor: 0.001 },
    Unit { names: &["s", "sec", "secs", "second", "seconds"], short: "s", dim: Dim::Time, factor: 1.0 },
    Unit { names: &["min", "mins", "minute", "minutes"], short: "min", dim: Dim::Time, factor: 60.0 },
    Unit { names: &["h", "hr", "hrs", "hour", "hours"], short: "h", dim: Dim::Time, factor: 3600.0 },
    Unit { names: &["d", "day", "days"], short: "d", dim: Dim::Time, factor: 86400.0 },
    Unit { names: &["wk", "week", "weeks"], short: "wk", dim: Dim::Time, factor: 604_800.0 },
    Unit { names: &["ml", "milliliter", "milliliters", "millilitre", "millilitres"], short: "ml", dim: Dim::Volume, factor: 0.001 },
    Unit { names: &["l", "liter", "liters", "litre", "litres"], short: "l", dim: Dim::Volume, factor: 1.0 },
    Unit { names: &["gal", "gallon", "gallons"], short: "gal", dim: Dim::Volume, factor: 3.785411784 },
    Unit { names: &["floz", "fl oz"], short: "fl oz", dim: Dim::Volume, factor: 0.0295735295625 },
    Unit { names: &["cup", "cups"], short: "cup", dim: Dim::Volume, factor: 0.2365882365 },
    Unit { names: &["kmh", "km/h", "kph"], short: "km/h", dim: Dim::Speed, factor: 1.0 / 3.6 },
    Unit { names: &["mph"], short: "mph", dim: Dim::Speed, factor: 0.44704 },
    Unit { names: &["m/s", "mps"], short: "m/s", dim: Dim::Speed, factor: 1.0 },
    Unit { names: &["kn", "knot", "knots"], short: "kn", dim: Dim::Speed, factor: 0.514444 },
];

fn unit(name: &str) -> Option<&'static Unit> {
    let n = name.trim().to_lowercase();
    UNITS.iter().find(|u| u.names.contains(&n.as_str()))
}

/// Celsius from a temperature in `u`, and back.
fn to_celsius(v: f64, u: &Unit) -> f64 {
    match u.short {
        "°F" => (v - 32.0) * 5.0 / 9.0,
        "K" => v - 273.15,
        _ => v,
    }
}

fn from_celsius(c: f64, u: &Unit) -> f64 {
    match u.short {
        "°F" => c * 9.0 / 5.0 + 32.0,
        "K" => c + 273.15,
        _ => c,
    }
}

/// "5 km in miles", "5km to mi", "100 f in c".
fn convert(q: &str) -> Option<Answer> {
    let lower = q.to_lowercase();
    let (from, to) = lower.split_once(" in ").or_else(|| lower.split_once(" to "))?;
    let from = from.trim();
    // The number, then the unit, with or without a space between.
    let split = from.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',' || c == '-'))?;
    let v = parse_num(from[..split].trim())?;
    let (a, b) = (unit(&from[split..])?, unit(to)?);
    if a.dim != b.dim {
        return None;
    }
    let out = if a.dim == Dim::Temperature { from_celsius(to_celsius(v, a), b) } else { v * a.factor / b.factor };
    let n = number(round_sig(out, 6));
    Some(Answer { label: format!("{} {} = {n} {}", number(v), a.short, b.short), copy: n })
}

/// `v` rounded to `digits` significant digits (conversions are no more exact than that).
fn round_sig(v: f64, digits: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let scale = 10f64.powi(digits - 1 - v.abs().log10().floor() as i32);
    (v * scale).round() / scale
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(q: &str) -> Option<String> {
        answer(q).map(|a| a.copy)
    }

    #[test]
    fn sums() {
        assert_eq!(copy("12*37").as_deref(), Some("444"));
        assert_eq!(copy("(4+5)/3").as_deref(), Some("3"));
        assert_eq!(copy("2^10").as_deref(), Some("1024"));
        assert_eq!(copy("2^3^2").as_deref(), Some("512"));
        assert_eq!(copy("-3 + 5 x 2").as_deref(), Some("7"));
        assert_eq!(copy("1/3").as_deref(), Some("0.3333333333"));
        assert_eq!(copy("0.1+0.2").as_deref(), Some("0.3"));
        assert_eq!(copy("1,5*2").as_deref(), Some("3"));
        assert_eq!(copy("6 ÷ 4").as_deref(), Some("1.5"));
        assert_eq!(answer("12*37").unwrap().label, "= 444");
    }

    #[test]
    fn percentages() {
        assert_eq!(copy("15% of 80").as_deref(), Some("12"));
        assert_eq!(copy("200 * 15%").as_deref(), Some("30"));
    }

    #[test]
    fn not_sums() {
        for q in ["", "42", "edge", "vol 30", "1/0", "(1+2", "2 +", "notepad++", "x"] {
            assert_eq!(answer(q), None, "{q:?}");
        }
        assert_eq!(copy("=42").as_deref(), Some("42"));
    }

    #[test]
    fn conversions() {
        let a = answer("5 km in miles").unwrap();
        assert_eq!((a.label.as_str(), a.copy.as_str()), ("5 km = 3.10686 mi", "3.10686"));
        assert_eq!(copy("70 kg to lb").as_deref(), Some("154.324"));
        assert_eq!(copy("100 f in c").as_deref(), Some("37.7778"));
        assert_eq!(copy("0 c to k").as_deref(), Some("273.15"));
        assert_eq!(copy("2 gb in mb").as_deref(), Some("2048"));
        assert_eq!(copy("90min in h").as_deref(), Some("1.5"));
        assert_eq!(copy("100 kmh to mph").as_deref(), Some("62.1371"));
        assert_eq!(answer("5 km in kg"), None);
        assert_eq!(answer("5 parsecs in km"), None);
    }
}
