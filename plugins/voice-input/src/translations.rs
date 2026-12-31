use winrust_common::Lang;

#[path = "translations_data.rs"]
mod data;

const LANGS: &[Lang] = &[
    Lang::Ja, Lang::Pt, Lang::Zh, Lang::Cs, Lang::Es, Lang::De,
    Lang::Fr, Lang::Tr, Lang::Ko, Lang::Uk, Lang::Ar, Lang::Pl,
];

pub fn lookup(lang: Lang, key: &str) -> Option<&'static str> {
    let index = LANGS.iter().position(|l| *l == lang)?;
    data::ROWS.iter().find(|(en, _)| *en == key).map(|(_, values)| values[index])
}

// The plugin may override WinRust's global language. Keep this dispatch shared
// by t! and tf! so both use the same catalog and Chinese variants.
pub fn select(lang: Lang, ru: &'static str, en: &'static str, tw: &'static str, zh: Option<&'static str>) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
        Lang::ZhTw => tw,
        Lang::Zh => zh.or_else(|| lookup(lang, en)).unwrap_or(en),
        _ => lookup(lang, en).unwrap_or(en),
    }
}

pub fn interpolate(template: &str, values: &[String]) -> String {
    let mut parts = template.split("{}");
    let mut result = parts.next().unwrap_or_default().to_owned();
    for (value, part) in values.iter().zip(parts.by_ref()) {
        result.push_str(value);
        result.push_str(part);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_ui_message_has_a_translation() {
        fn visit(dir: &std::path::Path) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(&path);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && path.file_name().unwrap() != "translations_data.rs"
                {
                    let source = std::fs::read_to_string(&path).unwrap();
                    for marker in ["t!(", "tf!("] {
                        for (offset, _) in source.match_indices(marker) {
                            let rest = source[offset + marker.len()..].trim_start();
                            if !rest.starts_with('"') { continue; }
                            let mut first = serde_json::Deserializer::from_str(rest).into_iter::<String>();
                            if first.next().is_none_or(|v| v.is_err()) { continue; }
                            let Some(rest) = rest[first.byte_offset()..].trim_start().strip_prefix(',') else { continue };
                            let mut second = serde_json::Deserializer::from_str(rest.trim_start()).into_iter::<String>();
                            let Some(Ok(key)) = second.next() else { continue };
                            for lang in LANGS {
                                assert!(lookup(*lang, &key).is_some(), "{path:?}: {lang:?}: {key}");
                            }
                        }
                    }
                }
            }
        }
        visit(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    }

    #[test]
    fn selection_uses_the_plugin_catalog_and_distinguishes_chinese_variants() {
        let key = "Interface language";
        assert_eq!(select(Lang::Ru, "ru", key, "tw", None), "ru");
        assert_eq!(select(Lang::En, "ru", key, "tw", None), key);
        assert_eq!(select(Lang::ZhTw, "ru", key, "tw", None), "tw");
        assert_eq!(select(Lang::Zh, "ru", key, "tw", Some("zh")), "zh");
        for &lang in LANGS {
            assert_eq!(select(lang, "ru", key, "tw", None), lookup(lang, key).unwrap());
        }
    }

    #[test]
    fn translations_cover_every_language_and_format_argument() {
        let mut keys = std::collections::HashSet::new();
        for (key, values) in data::ROWS {
            assert!(keys.insert(*key), "duplicate: {key}");
            let count = key.matches("{}").count();
            for (lang, value) in LANGS.iter().zip(values) {
                assert!(!value.is_empty(), "{lang:?}: {key}");
                assert_eq!(value.matches("{}").count(), count, "{lang:?}: {key}");
                assert_eq!(lookup(*lang, key), Some(*value));
                let args = vec!["VALUE".to_owned(); count];
                assert_eq!(interpolate(value, &args).matches("VALUE").count(), count);
            }
        }
        assert_eq!(lookup(Lang::Zh, "Interface language"), Some("界面语言"));
        assert_ne!(lookup(Lang::Zh, "Interface language"), Some("介面語言"));
    }
}
