//! Every `locales/*.toml` must parse, carry a sane `[meta]`, use only keys that exist in
//! `en.toml`, and repeat `en.toml`'s `{placeholder}` sets exactly — otherwise a translated
//! sentence would render `{step}` literally in production.

use std::collections::BTreeMap;
use std::path::PathBuf;

use winrust_i18n::{locale_entries, locales_dir_for_tests, placeholders, sanitize_lang_code};

fn locales_dir() -> PathBuf {
    locales_dir_for_tests()
}

#[test]
fn every_locale_matches_en_placeholders() {
    let dir = locales_dir();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("locales dir exists")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();

    assert!(
        files.len() >= 10,
        "expected the extracted locale set, got {files:?}"
    );

    let en_path = dir.join("en.toml");
    let en_text = std::fs::read_to_string(&en_path).expect("en.toml");
    let en = locale_entries(&en_text).expect("en.toml parses");
    assert!(
        en.len() >= 100,
        "en.toml carries the installer strings, got {}",
        en.len()
    );
    let en_meta = en_text.parse::<toml::Value>().expect("en.toml is toml");
    let meta = en_meta.get("meta").expect("en.toml has [meta]");
    assert_eq!(meta.get("code").and_then(|c| c.as_str()), Some("en"));
    assert!(
        meta.get("name")
            .and_then(|n| n.as_str())
            .is_some_and(|n| !n.is_empty())
    );
    assert!(
        meta.get("native")
            .and_then(|n| n.as_str())
            .is_some_and(|n| !n.is_empty())
    );

    let mut problems: Vec<String> = Vec::new();
    for path in &files {
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        if sanitize_lang_code(&stem).is_none() {
            problems.push(format!(
                "{stem}.toml: file name is not a safe language code"
            ));
            continue;
        }
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                problems.push(format!("{stem}.toml: unreadable: {e}"));
                continue;
            }
        };
        let toml_value = match text.parse::<toml::Value>() {
            Ok(v) => v,
            Err(e) => {
                problems.push(format!("{stem}.toml: does not parse: {e}"));
                continue;
            }
        };
        let meta = toml_value.get("meta");
        let meta = match meta {
            Some(m) => m,
            None => {
                problems.push(format!("{stem}.toml: no [meta] section"));
                continue;
            }
        };
        for field in ["code", "name", "native"] {
            if meta
                .get(field)
                .and_then(|v| v.as_str())
                .is_none_or(str::is_empty)
            {
                problems.push(format!("{stem}.toml: [meta].{field} missing or empty"));
            }
        }
        if meta.get("code").and_then(|c| c.as_str()) != Some(stem.as_str()) {
            problems.push(format!("{stem}.toml: [meta].code != file name"));
        }

        let entries = match locale_entries(&text) {
            Ok(e) => e,
            Err(e) => {
                problems.push(format!("{stem}.toml: entries: {e}"));
                continue;
            }
        };
        for (key, value) in entries.iter() {
            let Some(en_value) = en.get(key) else {
                problems.push(format!("{stem}.toml: key {key:?} is not in en.toml"));
                continue;
            };
            let want = placeholders(en_value);
            let got = placeholders(value);
            if want != got {
                problems.push(format!(
                    "{stem}.toml: {key:?} placeholders {got:?} != en {want:?}"
                ));
            }
        }
        // every en key missing here is fine (the fallback serves it), but report the coverage
        let covered = en.keys().filter(|k| entries.contains_key(*k)).count();
        println!(
            "{stem}.toml: {} keys, coverage {}/{}",
            entries.len(),
            covered,
            en.len()
        );
    }

    if !problems.is_empty() {
        panic!("locale check failed:\n{}", problems.join("\n"));
    }
}

/// en.toml must not carry duplicate keys under different tables (they would silently merge).
#[test]
fn en_keys_are_unique_across_tables() {
    let text = std::fs::read_to_string(locales_dir().join("en.toml")).unwrap();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(key) = line
            .strip_prefix('"')
            .and_then(|rest| rest.split("\" = \"").next())
        {
            *seen.entry(key.to_string()).or_default() += 1;
        }
    }
    let dupes: Vec<String> = seen
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(k, n)| format!("{k} x{n}"))
        .collect();
    assert!(dupes.is_empty(), "duplicate keys in en.toml: {dupes:?}");
}

/// The placeholder helper agrees with the catalog's own interpolation (round trip).
#[test]
fn placeholders_round_trip_through_interpolation() {
    let text = std::fs::read_to_string(locales_dir().join("en.toml")).unwrap();
    let entries = locale_entries(&text).unwrap();
    let mut checked = 0usize;
    for (key, value) in &entries {
        let names: Vec<String> = placeholders(value).into_iter().collect();
        if names.is_empty() {
            continue;
        }
        let args: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "<x>")).collect();
        let rendered = winrust_i18n::interpolate_for_tests(value, &args);
        assert!(
            !rendered.contains('{'),
            "key {key:?} still has braces after interpolation: {rendered}"
        );
        checked += 1;
    }
    // the helper itself must interpolate, even when today's strings carry no placeholders
    assert_eq!(
        winrust_i18n::interpolate_for_tests("{a}/{b}", &[("a", "1"), ("b", "2")]),
        "1/2"
    );
    println!("placeholder-carrying strings checked: {checked}");
}
