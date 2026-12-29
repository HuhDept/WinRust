use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use winrust_common::Lang;

// Zero follows WinRust. The remaining entries use WinRust's language names.
static CHOICE: AtomicU8 = AtomicU8::new(0);
const LANGUAGES: &[(Lang, &str)] = &[
    (Lang::En, "en"), (Lang::Ru, "ru"), (Lang::Ja, "ja"), (Lang::Pt, "pt"),
    (Lang::Zh, "zh"), (Lang::Cs, "cs"), (Lang::Es, "es"), (Lang::De, "de"),
    (Lang::Fr, "fr"), (Lang::Tr, "tr"), (Lang::ZhTw, "zh-TW"), (Lang::Ko, "ko"),
    (Lang::Uk, "uk"), (Lang::Ar, "ar"), (Lang::Pl, "pl"),
];

fn path() -> Result<std::path::PathBuf, String> {
    Ok(crate::catalog::root()?.join("ui-language.txt"))
}

fn parse(text: &str) -> u8 {
    let code = text.trim();
    if code == "en-US" { return 1; }
    LANGUAGES.iter().position(|(_, c)| *c == code).map_or(0, |i| i as u8 + 1)
}

pub fn load() {
    let value = path().ok().and_then(|p| std::fs::read_to_string(p).ok());
    CHOICE.store(value.as_deref().map_or(0, parse), Relaxed);
}

pub fn choice() -> usize { CHOICE.load(Relaxed) as usize }

pub fn labels() -> impl Iterator<Item = &'static str> {
    std::iter::once("WinRust").chain(LANGUAGES.iter().map(|(lang, _)| lang.name()))
}

pub fn save(index: usize) -> Result<(), String> {
    let code = if index == 0 { "auto" } else {
        LANGUAGES.get(index - 1).ok_or("Invalid language")?.1
    };
    let path = path()?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(path, code).map_err(|e| e.to_string())?;
    CHOICE.store(index as u8, Relaxed);
    Ok(())
}

pub fn lang() -> Lang {
    if let Some((lang, _)) = choice().checked_sub(1).and_then(|i| LANGUAGES.get(i)) {
        return *lang;
    }
    if cfg!(test) { Lang::Ru } else { winrust_common::lang() }
}

macro_rules! t {
    ($ru:literal, $en:literal, tw: $tw:literal $(, zh: $zh:literal)? $(,)?) => {{
        match crate::ui_language::lang() {
            winrust_common::Lang::Ru => $ru,
            winrust_common::Lang::ZhTw => $tw,
            winrust_common::Lang::En => $en,
            $(winrust_common::Lang::Zh => $zh,)?
            lang => crate::translations::lookup(lang, $en).unwrap_or($en),
        }
    }};
}

macro_rules! tf {
    ($ru:literal, $en:literal, tw: $tw:literal, zh: $zh:literal $(, $arg:expr)* $(,)?) => {{
        let template = t!($ru, $en, tw: $tw, zh: $zh);
        crate::translations::interpolate(template, &[$(format!("{}", $arg)),*])
    }};
    ($ru:literal, $en:literal, tw: $tw:literal $(, $arg:expr)* $(,)?) => {{
        let template = t!($ru, $en, tw: $tw);
        crate::translations::interpolate(template, &[$(format!("{}", $arg)),*])
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_supported_choices() {
        assert_eq!(parse("ru\n"), 2);
        assert_eq!(parse("en-US"), 1);
        assert_eq!(parse("unknown"), 0);
        for (i, (_, code)) in LANGUAGES.iter().enumerate() {
            assert_eq!(parse(code) as usize, i + 1);
        }
        assert_eq!(labels().count(), 16);
    }
}
