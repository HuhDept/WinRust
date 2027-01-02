//! Translations of the static text tables, backed by `locales/tables/*.toml` (ADR-0002).
use crate::Lang;

/// The current language's text for the table entry `en`, or `or` (the table's own column) without one.
pub fn extra(en: &str, or: &'static str) -> &'static str {
    text(crate::lang!(), en).unwrap_or(or)
}

/// Look up `en` in the table catalog, falling back to `ru` (when Russian) or `en`.
pub fn pick_ru(ru: &'static str, en: &'static str) -> &'static str {
    let l = crate::lang!();
    text(l, en).unwrap_or(if l == Lang::Ru { ru } else { en })
}

/// Look up `en` in the table catalog, falling back to the inline `(ru, en, ja, pt, zh)` columns.
pub fn pick(
    ru: &'static str,
    en: &'static str,
    ja: &'static str,
    pt: &'static str,
    zh: &'static str,
) -> &'static str {
    let l = crate::lang!();
    text(l, en).unwrap_or(match l {
        Lang::Ru => ru,
        Lang::Ja => ja,
        Lang::Pt => pt,
        Lang::Zh => zh,
        _ => en,
    })
}

/// Look up `en` in the table catalog, falling back to the inline `(ru, en, ja, pt, zh, es)` columns.
pub fn pick_es(
    ru: &'static str,
    en: &'static str,
    ja: &'static str,
    pt: &'static str,
    zh: &'static str,
    es: &'static str,
) -> &'static str {
    let l = crate::lang!();
    text(l, en).unwrap_or(match l {
        Lang::Ru => ru,
        Lang::Ja => ja,
        Lang::Pt => pt,
        Lang::Zh => zh,
        Lang::Es => es,
        _ => en,
    })
}

/// Localize a WinRust Start menu shortcut without changing its path or pin identity.
pub fn start_name(stem: &str) -> &str {
    // zh-TW, ko, ar and ca ship localized Start menu shortcut labels for WinRust tools.
    if stem.starts_with("WinRust ") && matches!(crate::lang!(), Lang::ZhTw | Lang::Ko | Lang::Ar | Lang::Ca) {
        return text(crate::lang!(), stem).unwrap_or(stem);
    }
    stem
}

pub fn text(l: Lang, en: &str) -> Option<&'static str> {
    crate::locales::lookup_table(l, en)
}
