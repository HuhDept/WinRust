//! Instant rows of the search card, shown above the file results: a calculator, Windows tools and settings by name, the
//! commands of the user's mods, `kill <name>` for running programs. A row is one string
//! "\u{1}title\u{1}subtitle\u{1}glyph\u{1}action" so it travels in the same list as the file paths.
use winrust_common::{mods::{self, Mod}, tr, trf};

pub const TAG: char = '\u{1}';
/// The command of a script mod's hotkey or search command: "rhai:<script>:<h|c><index>" (rs-launcher calls the closure).
pub const SCRIPT: &str = "rhai:";

pub fn row(title: &str, sub: &str, glyph: &str, act: &str) -> String {
    // the fields come from mods too: a TAG inside one would shift the next into the action
    let clean = |s: &str| s.chars().filter(|&c| !c.is_control() || matches!(c, '\t' | '\n' | '\r')).collect::<String>();
    let (title, sub, glyph, act) = (clean(title), clean(sub), clean(glyph), clean(act));
    format!("{TAG}{title}{TAG}{sub}{TAG}{glyph}{TAG}{act}")
}

/// (title, subtitle, glyph, action) of an instant row; None for a file path.
pub fn split(r: &str) -> Option<(&str, &str, &str, &str)> {
    let mut it = r.strip_prefix(TAG)?.splitn(4, TAG);
    Some((it.next()?, it.next()?, it.next()?, it.next()?))
}

/// A pasted path is an instant answer of its own: the whole line when it names a file or folder that
/// exists, parsed the way the Run box parses a typed line (a quoted path, spaces, a bare drive). Returned
/// as a plain path, so the card gives it the file's icon and Enter opens it like any file result (a folder
/// in the file manager, a file with its default application). Only absolute paths become rows: relative
/// input never becomes a row, even when it exists relative to the process's current directory; the card
/// has no folder on screen (#5154). exists is injected: the query worker probes the disk, tests do not.
pub fn pasted_path(line: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    let line = line.trim();
    if !crate::run::has_path(line) {
        return None; // a bare name is a search, never a command
    }
    let (mut file, args) = crate::run::split_cmd(line, &exists);
    if !args.is_empty() {
        return None; // a command line with arguments is Run's job, not a pasted path
    }
    crate::run::drive_root(&mut file);
    if !std::path::Path::new(&file).is_absolute() || !exists(&file) {
        return None; // relative input never becomes a row; a missing path falls through
    }
    Some(file)
}

pub fn answers(q: &str, mods: &[Mod], procs: impl FnOnce() -> Vec<(u32, String)>) -> Vec<String> {
    answers_for_language(q, mods, procs, winrust_common::lang!())
}

fn answers_for_language(q: &str, mods: &[Mod], procs: impl FnOnce() -> Vec<(u32, String)>, lang: winrust_common::Lang) -> Vec<String> {
    let mut procs = Some(procs);
    let direct = answers_direct(q, mods, &mut procs, lang);
    if !direct.is_empty() {
        return direct;
    }
    let flipped = winrust_common::search::flip_layout(q);
    if flipped == q {
        return direct;
    }
    answers_direct(&flipped, mods, &mut procs, lang)
}

fn answers_direct<F: FnOnce() -> Vec<(u32, String)>>(q: &str, mods: &[Mod], procs: &mut Option<F>, lang: winrust_common::Lang) -> Vec<String> {
    let q = q.trim();
    // A pasted path is an answer of its own, above the file results: Enter opens it like any file row.
    // shortcut: an offline UNC exists() can stall this query worker until the SMB timeout (stale answers are dropped, threads are not cancelled), revisit only if a paste ever hangs.
    if let Some(p) = pasted_path(q, |p| std::path::Path::new(p).exists()) {
        return vec![p];
    }
    let ql = q.to_lowercase();
    let mut v = vec![];
    // the mod store: "mods", "мод", "store", "магазин"
    // the whole query: "report 2024" looks for a file
    if ["mod", "mods", "мод", "моды", "модов", "моди", "модів", "store", "магазин"].contains(&ql.as_str()) {
        store_rows(&mut v);
        return v;
    }
    if ["issue", "report", "баг", "ошибка", "проблема", "issue"].contains(&ql.as_str()) {
        v.push(row(tr!("rust_search.report_an_issue_2"), tr!("rust_search.opens_github_with_a_filled"), "\u{E90F}", "issue"));
        return v;
    }
    if ["app", "apps", "приложение", "приложения", "магазин приложений"].contains(&ql.as_str()) {
        v.push(row(tr!("rust_search.app_store"), tr!("rust_search.approved_winrust_projects"), "\u{E719}", "apps"));
        return v;
    }
    if let Some(x) = calc(q) {
        let s = if winrust_common::numbers::decimal_comma() { num(x).replace('.', ",") } else { num(x) }; // as it may be typed
        v.push(row(&format!("= {s}"), tr!("rust_search.calculator_copy_shift_copy_equation"), "\u{E8EF}", &format!("copy:{s}")));
    }
    if let Some(name) = ql.strip_prefix("kill ").map(str::trim).filter(|n| !n.is_empty()) {
        let mut p: Vec<(u32, String)> = procs.take().map(|f| f()).unwrap_or_default().into_iter().filter(|(pid, n)| *pid > 4 && n.to_lowercase().contains(name)).collect();
        p.sort_by_key(|a| a.1.to_lowercase());
        for (pid, n) in p.into_iter().take(6) {
            v.push(row(&trf!("rust_search.end", n = n), &format!("PID {pid}"), "\u{E711}", &format!("kill:{pid}")));
        }
        return v;
    }
    let query_len = ql.chars().count();
    // A whole tool name can be two Han characters (for example Terminal in Chinese).
    // Keep the three-character minimum for ordinary prefixes and mod commands.
    let short_ideographs = query_len == 2 && ql.chars().all(|c| matches!(c,
        '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{2ffff}' | '\u{30000}'..='\u{323af}'));
    if query_len < 3 && !short_ideographs {
        return v;
    }
    for m in mods.iter().filter(|_| query_len >= 3) {
        if let Mod::Command { name, cmd } = m {
            if name.to_lowercase().contains(&ql) {
                let shown = if cmd.starts_with(SCRIPT) { "" } else { cmd.as_str() }; // a script mod's command is its own name
                v.push(row(name, &trf!("rust_search.mod_2", shown = shown), "\u{EA86}", &format!("run:{cmd}")));
            }
        }
    }
    // wintools has its own Start Menu entry for these: keep Windows' row only when the command itself is typed
    let ours = !cfg!(test) && std::env::var_os("ProgramFiles").is_some_and(|p| std::path::Path::new(&p).join(r"wintools\wintools.exe").is_file());
    let replaced = |c: &str| ["notepad", "calc", "regedit", "devmgmt.msc", "diskmgmt.msc", "eventvwr.msc"].contains(&c);
    let description = |k: &(&'static str, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str)| {
        use winrust_common::Lang;
        winrust_common::tables::text(lang, k.2).unwrap_or(match lang {
            Lang::Ru => k.1,
            Lang::Ja => k.3,
            Lang::Pt => k.4,
            Lang::Zh => k.5,
            Lang::Es => k.6,
            _ => k.2,
        })
    };
    // These destinations are suggestions for Rust Search, not Run history presets.
    const SETTINGS: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
        ("ms-settings:regionlanguage", "Язык и регион", "Language and region", "言語と地域", "Idioma e região", "语言和区域", "Idioma y región"),
        ("ms-settings:dateandtime", "Дата и время, часовой пояс", "Date and time, time zone", "日付と時刻、タイム ゾーン", "Data e hora, fuso horário", "日期和时间、时区", "Fecha y hora, zona horaria"),
    ];
    // For a short localized Settings query, rank the Settings home above its individual pages and legacy applets.
    let settings_home = short_ideographs
        .then(|| crate::run::KNOWN.iter().find(|k| k.0 == "ms-settings:"))
        .flatten();
    let known = settings_home.into_iter()
        .chain(crate::run::KNOWN.iter().chain(SETTINGS).filter(|k| settings_home.is_none_or(|home| k.0 != home.0)))
        .filter(|k| !(ours && replaced(k.0) && !k.0.starts_with(&ql))).filter(|k| {
        let d = description(k).to_lowercase();
        d.contains(&ql)
            || (k.0 == "ms-settings:" && winrust_common::apps::is_native_settings_alias(&ql, lang))
            || (!short_ideographs && (k.2.to_lowercase().contains(&ql) || k.0.to_lowercase().starts_with(&ql)))
    });
    for k in known.take(3) {
        v.push(row(description(k), k.0, "\u{E756}", &format!("run:{}", k.0)));
    }
    v
}

/// A store action: (install?, checked by a moderator?, file) from "modadd:v:file" / "moddel:u:file" (the store window).
pub fn store_act(act: &str) -> Option<(bool, bool, &str)> {
    let (add, rest) = act.strip_prefix("modadd:").map(|r| (true, r)).or_else(|| act.strip_prefix("moddel:").map(|r| (false, r)))?;
    let (v, file) = rest.split_once(':')?;
    Some((add, v == "v", file))
}

/// "mods" in the search card: the store opens in its own window; the folder and the how-to are one Enter away too.
fn store_rows(v: &mut Vec<String>) {
    v.push(row(tr!("rust_search.open_the_mod_store"), tr!("rust_search.features_from_the_community_checked"), "\u{E719}", "store"));
    v.push(row(tr!("rust_search.mods_folder"), r"%APPDATA%\WinRust\mods", "\u{E838}", "mods"));
    v.push(row(tr!("rust_search.make_your_own_mod"), tr!("rust_search.the_format_and_how_to"), "\u{E70F}", &format!("run:{}", mods::HOWTO)));
}

/// Normalize calculator input without changing the original search query.
pub fn expression(s: &str) -> Option<(String, usize)> { expression_with(s, winrust_common::numbers::decimal_comma()) }

fn expression_with(s: &str, decimal_comma: bool) -> Option<(String, usize)> {
    let mut value = String::new();
    let mut missing = 0usize;
    for c in s.chars().filter(|c| !c.is_whitespace()) {
        let c = match c {
            '（' => '(', '）' => ')', '＋' => '+', '－' | '−' => '-', '＊' | '×' | 'x' => '*',
            '／' | '÷' => '/', '，' => ',', '。' | '．' => '.', '％' => '%', '＾' => '^',
            '０'..='９' => (b'0' + (c as u32 - '０' as u32) as u8) as char,
            c => c,
        };
        match c {
            '(' => missing += 1,
            ')' => missing = missing.checked_sub(1)?,
            '0'..='9' | '+' | '-' | '*' | '/' | '%' | '^' | '.' | ',' => {}
            _ => return None,
        }
        value.push(c);
    }
    value.extend(std::iter::repeat_n(')', missing));
    Some((winrust_common::numbers::points(&value, decimal_comma), missing))
}
/// The text as arithmetic (+ - * / % ^, parentheses, decimal point or comma), when it has at least one operator. `%` is the
/// remainder in 7%3 and percent in 200+10%; "100%" alone is a search.
pub fn calc(s: &str) -> Option<f64> { calc_with(s, winrust_common::numbers::decimal_comma()) }

fn calc_with(s: &str, decimal_comma: bool) -> Option<f64> {
    let t: Vec<char> = expression_with(s, decimal_comma)?.0.chars().collect();
    let ops = t[..t.len() - usize::from(t.last() == Some(&'%'))].iter().skip(1).any(|c| "+-*/%^".contains(*c));
    if !ops || !t.iter().any(char::is_ascii_digit) {
        return None;
    }
    let mut p = Parser { t: &t, i: 0 };
    let v = p.sum()?;
    (p.i == t.len() && v.is_finite()).then_some(v)
}

struct Parser<'a> {
    t: &'a [char],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.t.get(self.i).copied()
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(c @ ('+' | '-')) = self.peek() {
            self.i += 1;
            if let Some((p, n)) = winrust_common::numbers::percent_term(&self.t[self.i..]) {
                self.i += n;
                v += if c == '+' { v } else { -v } * p / 100.0;
                continue;
            }
            let r = self.product()?;
            v = if c == '+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        while let Some(c @ ('*' | '/' | '%')) = self.peek() {
            self.i += 1;
            let r = self.unary()?;
            v = match c { '*' => v * r, '/' => v / r, _ => v % r };
        }
        Some(v)
    }
    /// A sign is weaker than a power: -2^2 is -4, as in the Calculator.
    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            '-' => { self.i += 1; Some(-self.unary()?) }
            '+' => { self.i += 1; self.unary() }
            _ => self.power(),
        }
    }
    fn power(&mut self) -> Option<f64> {
        let mut b = self.atom()?;
        // a percent belongs to the number before it, not to the whole product: 10/50% is 20
        if self.peek() == Some('%') && matches!(self.t.get(self.i + 1), None | Some('+' | '-' | '*' | '/' | '^' | ')')) {
            self.i += 1;
            b /= 100.0;
        }
        if self.peek() == Some('^') {
            self.i += 1;
            return Some(b.powf(self.unary()?)); // right-associative
        }
        Some(b)
    }
    fn atom(&mut self) -> Option<f64> {
        match self.peek()? {
            '(' => {
                self.i += 1;
                let v = self.sum()?;
                (self.peek() == Some(')')).then(|| self.i += 1)?;
                Some(v)
            }
            _ => {
                let st = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                    self.i += 1;
                }
                self.t[st..self.i].iter().collect::<String>().parse().ok()
            }
        }
    }
}

/// 4 → "4", 0.1+0.2 → "0.3": at most 10 decimals, trailing zeros dropped. A small number keeps its digits, and one past what
/// f64 holds exactly is shown rounded, not with digits that are wrong.
fn num(x: f64) -> String {
    let a = x.abs();
    if a != 0.0 && (a < 1e-4 || a > 9_007_199_254_740_991.0) {
        let s = format!("{:e}", format!("{x:.14e}").parse().unwrap_or(x));
        return s.replace('e', "*10^");
    }
    let s = format!("{x:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates() {
        assert_eq!(calc("2+2*2"), Some(6.0));
        assert_eq!(calc("(1+2)^2^1"), Some(9.0));
        assert_eq!(calc("10 / 4"), Some(2.5));
        assert_eq!(calc("1,5*2"), Some(3.0));
        assert_eq!(calc("-3+1"), Some(-2.0));
        assert_eq!(calc("2024"), None, "a plain number is a search, not a sum");
        assert_eq!(calc("report-2024"), None);
        assert_eq!(calc("1/0"), None);
        assert_eq!(calc("(1+2"), Some(3.0));
        assert_eq!(calc("１００×２＋（１０＋１０"), Some(220.0));
        assert_eq!(calc("（8－２）÷1。５"), Some(4.0));
        assert_eq!(expression("1＋（（２"), Some(("1+((2))".into(), 2)));
        assert_eq!(calc("1+2)"), None);
        assert_eq!(calc("1+(2+"), None);
        assert_eq!(num(0.1 + 0.2), "0.3");
        assert_eq!(num(-0.0), "0");
        for (s, v) in [("1/100000000000", "1*10^-11"), ("0.1^11", "1*10^-11"), ("2^53+1", "9.00719925474099*10^15"), ("2^53-1", "9007199254740991"), ("1/3", "0.3333333333"),
            ("-2^2", "-4"), ("2^-1", "0.5"), ("2^3^2", "512"), ("(-2)^2", "4"), ("200+10%", "220"), ("200-10%-20", "160"), ("(100+5%)*2", "210"), ("50%*200", "100"), ("7%3", "1"),
            ("10/50%", "20"), ("100/100%", "100"), ("1/50%+1", "3"), ("200*10%", "20"), ("6/3%*2", "400"), ("4^50%", "2"), ("50%^2", "0.25"), ("10/(20+30)%", "20"), ("-5%*2", "-0.1"), ("1,234,567*1", "1234567")] {
            assert_eq!(calc(s).map(num).as_deref(), Some(v), "{s}");
        }
        assert_eq!(calc("100%"), None);
    }

    #[test]
    fn grouped_decimal_comma_input() {
        assert_eq!(calc_with("1.234,56+1", true).map(num).as_deref(), Some("1235.56"));
        assert_eq!(calc_with("1.234.567,5*2", true).map(num).as_deref(), Some("2469135"));
        assert!(calc_with("1.234,56+1", false).is_none());
        assert_eq!(calc_with("1.234+1", true).map(num).as_deref(), Some("2.234"));
        assert_eq!(calc_with("1,234.56+1.234,56", true).map(num).as_deref(), Some("2469.12"));
        for s in ["1.23,56+1", "1.234,5,6+1", "0.123,45+1", "1..234,56+1"] {
            assert!(calc_with(s, true).is_none(), "{s}");
        }
    }

    #[test]
    fn rows() {
        let r = answers("2+2", &[], Vec::new);
        assert_eq!(split(&r[0]).map(|x| x.3), Some("copy:4"));
        let k = answers("kill note", &[], || vec![(10, "notepad.exe".into()), (11, "chrome.exe".into())]);
        assert_eq!(k.len(), 1);
        assert_eq!(split(&k[0]).map(|x| x.3), Some("kill:10"));
        let m = answers("wifi", &[Mod::Command { name: "Restart Wi-Fi".into(), cmd: "x".into() }], Vec::new);
        assert!(m.is_empty(), "\"wifi\" is not in \"restart wi-fi\"");
        let m = answers("wi-fi", &[Mod::Command { name: "Restart Wi-Fi".into(), cmd: "x".into() }], Vec::new);
        assert_eq!(split(&m[0]).map(|x| x.3), Some("run:x"));
        assert!(answers("редактор реестра", &[], Vec::new).iter().any(|r| split(r).is_some_and(|x| x.3 == "run:regedit")));
        assert_eq!(split(r"C:\a.txt"), None);
    }

    #[test]
    fn a_mod_cannot_forge_the_action() {
        let r = row("Calc\u{1}x\u{1}y\u{1}run:evil", "s\u{1}", "g", "copy:a\nb\u{1}");
        assert_eq!(split(&r), Some(("Calcxyrun:evil", "s", "g", "copy:a\nb")));
    }

    #[test]
    fn two_ideograph_localized_tool_queries() {
        use winrust_common::Lang;
        let simplified = "\u{7ec8}\u{7aef}";
        let traditional = "\u{7d42}\u{7aef}";
        let actions = |q: &str, lang| {
            answers_for_language(q, &[], Vec::new, lang).into_iter()
                .filter_map(|r| split(&r).map(|(title, _, _, action)| (title.to_owned(), action.to_owned())))
                .collect::<Vec<_>>()
        };
        assert!(actions(simplified, Lang::Zh).contains(&(format!("Windows {simplified}"), "run:wt".into())));
        assert!(actions(traditional, Lang::ZhTw).contains(&(format!("Windows {traditional}\u{6a5f}"), "run:wt".into())));
        let assert_top = |q: &str, lang, title: &str, action: &str| {
            assert_eq!(actions(q, lang).first(), Some(&(title.to_owned(), action.to_owned())), "query {q:?}");
        };
        assert_top("设置", Lang::Zh, "Windows 设置", "run:ms-settings:");
        assert_top("系统设置", Lang::Zh, "Windows 设置", "run:ms-settings:");
        assert_top("設定", Lang::ZhTw, "Windows 設定", "run:ms-settings:");
        assert!(actions("系統設定", Lang::ZhTw).contains(&("Windows 設定".to_owned(), "run:ms-settings:".to_owned())), "query \"系統設定\"");
        assert_top("system settings", Lang::En, "Windows Settings", "run:ms-settings:");
        assert_top("语言", Lang::Zh, "语言和区域", "run:ms-settings:regionlanguage");
        assert_top("語言", Lang::ZhTw, "語言與地區", "run:ms-settings:regionlanguage");
        assert_top("时区", Lang::Zh, "日期和时间、时区", "run:ms-settings:dateandtime");
        assert_top("時區", Lang::ZhTw, "日期與時間、時區", "run:ms-settings:dateandtime");
        assert_top("服务", Lang::Zh, "服务", "run:services.msc");
        assert_top("言語", Lang::Ja, "言語と地域", "run:ms-settings:regionlanguage");
        assert_top("電卓", Lang::Ja, "電卓", "run:calc");
        assert_top("time zone", Lang::En, "Date and time, time zone", "run:ms-settings:dateandtime");
        assert!(actions(simplified, Lang::En).is_empty(), "match labels in the active locale only");
        assert!(actions("系统设置", Lang::En).is_empty(), "reject non-active-locale Settings alias");
        assert!(actions("系", Lang::Zh).is_empty(), "reject single-ideograph Settings fragment");
        assert!(actions("시각", Lang::En).is_empty(), "this is not a general short-query expansion");
        assert!(actions("Ter", Lang::Zh).iter().any(|(_, action)| action == "run:wt"));
        assert!(actions("te", Lang::En).is_empty(), "do not expand short Latin queries");
        assert!(actions("\u{7ec8}", Lang::Zh).is_empty(), "ignore one-character prefixes");
        assert!(actions("\u{7ec8}a", Lang::Zh).is_empty(), "do not expand mixed short queries");
        let cmd = Mod::Command { name: simplified.into(), cmd: "sample-mod".into() };
        assert!(!answers_for_language(simplified, &[cmd], Vec::new, Lang::Zh).iter()
            .any(|r| split(r).is_some_and(|(_, _, _, action)| action == "run:sample-mod")));
    }

    #[test]
    fn store() {
        let acts = |q: &str| answers(q, &[], Vec::new).iter().filter_map(|r| split(r).map(|x| x.3.to_string())).collect::<Vec<_>>();
        assert_eq!(acts("mods")[0], "store");
        assert_eq!(acts("магазин")[0], "store");
        assert!(!acts("modem").contains(&"store".to_string()), "only the whole word opens the store");
        assert!(!acts("store hours").contains(&"store".to_string()), "a longer query looks for a file");
        assert_ne!(acts("report 2024"), acts("report"));
        assert_eq!(store_act("moddel:v:a.rhai"), Some((false, true, "a.rhai")));
        assert_eq!(store_act("run:x"), None);
    }

    #[test]
    fn wrong_layout_matches_store_kill_and_tools() {
        let acts = |q: &str| answers_for_language(q, &[], || vec![(42, "firefox.exe".into())], winrust_common::Lang::En)
            .into_iter()
            .filter_map(|r| split(&r).map(|x| x.3.to_string()))
            .collect::<Vec<_>>();
        assert_eq!(acts("ьщвы").first().map(String::as_str), Some("store"));
        assert_eq!(acts("лшдд ашкуа"), vec!["kill:42".to_string()]);
        assert!(acts("сфдс").contains(&"run:calc".to_string()));
    }

    #[test]
    fn a_pasted_path_is_an_instant_row() {
        // The card offers a pasted path that exists as a plain row of its own, above the file results:
        // Enter opens it like any file result (a folder in the file manager, a file with its default app).
        for q in [env!("CARGO_MANIFEST_DIR").to_string(), format!(r"{}\Cargo.toml", env!("CARGO_MANIFEST_DIR"))] {
            let rows = answers(&q, &[], Vec::new);
            assert_eq!(rows.first().map(String::as_str), Some(q.as_str()), "a pasted existing path must be the top row, got {rows:?}");
            assert!(rows.iter().all(|r| split(r).is_none()), "the row is a plain path, not a quick action");
        }
    }

    #[test]
    fn pasted_paths_are_parsed_the_run_way() {
        let exists = |p: &str| [r"C:\Users\ame", r"C:\App\x.exe", r"C:\Program Files\App\x.exe", r"\\server\share"].contains(&p);
        // a directory, a file, a UNC share: taken whole
        assert_eq!(pasted_path(r"C:\Users\ame", exists), Some(r"C:\Users\ame".into()));
        assert_eq!(pasted_path(r"C:\App\x.exe", exists), Some(r"C:\App\x.exe".into()));
        assert_eq!(pasted_path(r"\\server\share", exists), Some(r"\\server\share".into()));
        assert_eq!(pasted_path("C:/Windows", |p| p == "C:/Windows"), Some("C:/Windows".into()), "forward slashes are accepted too");
        // spaces do not split a pasted path, quoted or not (Explorer's Copy as path quotes it)
        assert_eq!(pasted_path(r"C:\Program Files\App\x.exe", exists), Some(r"C:\Program Files\App\x.exe".into()));
        assert_eq!(pasted_path(r#""C:\Program Files\App\x.exe""#, exists), Some(r"C:\Program Files\App\x.exe".into()));
        // a bare drive opens its root, as in the Run box
        assert_eq!(pasted_path("C:", |p| p == r"C:\"), Some(r"C:\".into()), "exists is checked on the normalized root that gets opened");
        // a path that is not there falls through to the ordinary search
        assert_eq!(pasted_path(r"C:\Users\ame\Missing", exists), None);
        // a command line with arguments is not a pasted path: the search card must not run it
        assert_eq!(pasted_path(r"C:\App\x.exe -y", exists), None);
        assert_eq!(pasted_path(r#""C:\App\x.exe" -y"#, exists), None);
    }

    #[test]
    fn relative_paths_and_ordinary_text_stay_a_search() {
        // Relative input never becomes a row, even when something of that name exists relative to the
        // process's current directory: the card has no folder on screen to resolve it against.
        for line in [r"sub\dir", r"..\Windows", r"\Windows", r"C:relative", r".\file.txt"] {
            assert_eq!(pasted_path(line, |_| true), None, "{line}");
        }
        // Ordinary search text is never a path, even when a file of that name exists.
        for line in ["notepad", "report 2024", "2+2", "kill note"] {
            assert_eq!(pasted_path(line, |_| true), None, "{line}");
        }
        // Schemes and URLs are not absolute paths either.
        for line in ["ms-settings:display", "shell:downloads", "12:30", "https://example.com"] {
            assert_eq!(pasted_path(line, |_| true), None, "{line}");
        }
    }
}
