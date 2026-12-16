//! Localization for WinRust.
//!
//! Four-level fallback, resolved once at load and merged into one map (lookup is then a single
//! hash hit):
//!
//! 1. `%ProgramData%\WinRust\locales\<lang>.toml` — the user's or an admin's override;
//! 2. the base regional file (`pt-BR` → `pt.toml`);
//! 3. `en.toml` on disk;
//! 4. `en.toml` embedded at build time (`include_str!`);
//! 5. the key itself (keys are the English source strings, msgid style).
//!
//! The chosen language still lives in `%ProgramData%\WinRust\lang.txt`, the same file every
//! WinRust program reads, so old and new code follow one switch.
//!
//! Hard rules honoured here: **no byte slices of strings** (placeholder interpolation walks
//! chars), and language codes from the outside world pass [`sanitize_lang_code`] before they
//! reach the file system.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

/// `en.toml` baked into the binary: the last resort before the key itself.
pub const EMBEDDED_EN: &str = include_str!("../locales/en.toml");

/// Where every shared WinRust file lives (`%ProgramData%\WinRust`).
pub fn program_data_dir() -> Option<PathBuf> {
    std::env::var_os("ProgramData").map(|p| PathBuf::from(p).join("WinRust"))
}

/// The external locales directory (`%ProgramData%\WinRust\locales`).
pub fn program_data_locales_dir() -> Option<PathBuf> {
    program_data_dir().map(|p| p.join("locales"))
}

/// The language switch file, unchanged since v0.7: one language code per line's head.
pub fn language_file() -> Option<PathBuf> {
    program_data_dir().map(|p| p.join("lang.txt"))
}

/// Keep only safe language codes: 1..=16 chars of ASCII letters, digits, `-`, `_`.
/// `../` tricks, separators and everything longer never reach the file system.
pub fn sanitize_lang_code(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 16 {
        return None;
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// `pt-BR` -> `pt`, `zh_TW` -> `zh`; a plain code has no base.
pub fn base_language(lang: &str) -> Option<String> {
    let norm = lang.replace('_', "-");
    let (base, _rest) = norm.split_once('-')?;
    if base.is_empty() {
        None
    } else {
        Some(base.to_string())
    }
}

/// Parse a locale TOML into key -> value, skipping the `[meta]` table. Nested tables flatten
/// to dotted keys. Keys and values become `Box<str>`: one allocation each, no `String` slack
/// (the resident catalog is the point of the exercise).
pub fn locale_entries(text: &str) -> Result<HashMap<Box<str>, Box<str>>, String> {
    let value: toml::Value = text.parse().map_err(|e| format!("toml: {e}"))?;
    let mut out = HashMap::new();
    flatten(&value, &mut Vec::new(), &mut out);
    Ok(out)
}

fn flatten(value: &toml::Value, path: &mut Vec<Box<str>>, out: &mut HashMap<Box<str>, Box<str>>) {
    match value {
        toml::Value::Table(map) => {
            for (key, inner) in map {
                if path.is_empty() && key == "meta" {
                    continue; // descriptive, not translatable
                }
                if path.is_empty() && key == "strings" {
                    // the conventional root namespace: its keys are used bare
                    flatten(inner, path, out);
                    continue;
                }
                path.push(key.as_str().into());
                flatten(inner, path, out);
                path.pop();
            }
        }
        toml::Value::String(s) => {
            let key = path.join(".");
            out.insert(key.into_boxed_str(), Box::from(s.as_str()));
        }
        _ => {} // ints/bools in a locale file are authoring mistakes, not strings to show
    }
}

/// `{name}` placeholders of a string, in a set (the same placeholder twice is fine).
/// Char-walk: no byte slicing, astral characters inside names survive.
pub fn placeholders(s: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut name = String::new();
    let mut in_name = false;
    for c in s.chars() {
        if in_name {
            if c == '}' {
                if !name.is_empty() && !name.contains('{') {
                    out.insert(name.clone());
                }
                name.clear();
                in_name = false;
            } else {
                name.push(c);
            }
        } else if c == '{' {
            in_name = true;
            name.clear();
        }
    }
    out
}

/// One merged catalog: the requested language over its base over disk `en` over embedded `en`.
pub struct LocaleCatalog {
    lang: Box<str>,
    entries: HashMap<Box<str>, Box<str>>,
    sources: usize,
}

impl LocaleCatalog {
    /// Load from the standard `%ProgramData%\WinRust\locales` directory.
    pub fn load(lang: &str) -> LocaleCatalog {
        Self::load_from(program_data_locales_dir().as_deref(), lang)
    }

    /// Load with an explicit directory (tests use a temp one). The merge order IS the
    /// fallback order: later inserts win, so embedded en goes in first and `<lang>` last.
    pub fn load_from(dir: Option<&Path>, lang: &str) -> LocaleCatalog {
        let mut entries = locale_entries(EMBEDDED_EN).unwrap_or_default();
        let mut sources = 1usize;
        if let Some(dir) = dir {
            // weakest layer first: en (disk), then the base region, then <lang> itself
            for name in fallback_chain(lang).into_iter().rev() {
                let file = dir.join(format!("{name}.toml"));
                if let Ok(text) = std::fs::read_to_string(&file)
                    && let Ok(map) = locale_entries(&text)
                {
                    for (k, v) in map {
                        entries.insert(k, v);
                    }
                    sources += 1;
                }
            }
        }
        LocaleCatalog {
            lang: lang.into(),
            entries,
            sources,
        }
    }

    /// How many layers actually contributed (embedded en counts as one).
    pub fn sources(&self) -> usize {
        self.sources
    }
    pub fn lang(&self) -> &str {
        &self.lang
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(|b| &**b)
    }
    /// Number of keys the catalog carries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn fallback_chain(lang: &str) -> Vec<String> {
    let mut chain = vec![lang.to_string()];
    if let Some(base) = base_language(lang)
        && base != lang
    {
        chain.push(base);
    }
    chain.push("en".to_string());
    chain
}

static CATALOG: OnceLock<RwLock<Arc<LocaleCatalog>>> = OnceLock::new();

fn catalog_slot() -> &'static RwLock<Arc<LocaleCatalog>> {
    CATALOG.get_or_init(|| RwLock::new(Arc::new(LocaleCatalog::load(&detect_language()))))
}

/// The language to start with: `lang.txt` (the shared switch), else the OS UI language,
/// else English. A broken or hostile file falls back safely.
pub fn detect_language() -> String {
    if let Some(text) = language_file().and_then(|f| std::fs::read_to_string(f).ok())
        && let Some(code) = text.lines().next().and_then(sanitize_lang_code)
    {
        return code;
    }
    system_language()
}

#[cfg(windows)]
fn system_language() -> String {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    const BUF: usize = 85; // LOCALE_NAME_MAX_LENGTH
    unsafe {
        let mut buf = [0u16; BUF];
        let n = GetUserDefaultLocaleName(buf.as_mut_ptr(), BUF as i32);
        if n > 0 {
            let units = buf.get(..(n as usize).min(BUF - 1)).unwrap_or(&[]);
            let name = String::from_utf16_lossy(units);
            if let Some(code) = sanitize_lang_code(&name) {
                return code;
            }
        }
    }
    "en".to_string()
}

#[cfg(not(windows))]
fn system_language() -> String {
    std::env::var("LANG")
        .ok()
        .and_then(|l| sanitize_lang_code(l.split('.').next().unwrap_or("")))
        .unwrap_or_else(|| "en".to_string())
}

/// Translate `key` through the merged catalog; the key itself is the last fallback.
pub fn tr(key: &str) -> String {
    let catalog = catalog_slot().read().unwrap_or_else(|e| e.into_inner());
    catalog.get(key).unwrap_or(key).to_string()
}

/// Translate and interpolate `{placeholder}`s. Missing names stay literal; unknown keys fall
/// back like [`tr`]. Interpolation walks chars, never bytes.
pub fn tr_fmt(key: &str, args: &[(&str, &str)]) -> String {
    let text = tr(key);
    interpolate(&text, args)
}

/// `{name}` interpolation over chars; an unknown name stays literally `{name}`.
fn interpolate(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut name = String::new();
    let mut in_name = false;
    for c in text.chars() {
        if in_name {
            if c == '}' {
                let key = std::mem::take(&mut name);
                match args.iter().find(|(k, _)| *k == key).map(|(_, v)| *v) {
                    Some(v) => out.push_str(v),
                    None => {
                        out.push('{');
                        out.push_str(&key);
                        out.push('}');
                    }
                }
                in_name = false;
            } else {
                name.push(c);
            }
        } else if c == '{' {
            in_name = true;
            name.clear();
        } else {
            out.push(c);
        }
    }
    if in_name {
        // an unterminated `{tail` is text, not a placeholder
        out.push('{');
        out.push_str(&name);
    }
    out
}

/// Switch the process language (already-sanitized code gets re-loaded from disk). Returns
/// `false` when the code was rejected; the catalog stays as it was.
pub fn set_language(lang: &str) -> bool {
    let Some(code) = sanitize_lang_code(lang) else {
        return false;
    };
    let catalog = Arc::new(LocaleCatalog::load(&code));
    let slot = catalog_slot();
    let mut guard = slot.write().unwrap_or_else(|e| e.into_inner());
    *guard = catalog;
    true
}

/// Re-read `lang.txt` and the locale files (another WinRust program may have switched them).
pub fn reload_language() {
    let code = detect_language();
    let catalog = Arc::new(LocaleCatalog::load(&code));
    let slot = catalog_slot();
    let mut guard = slot.write().unwrap_or_else(|e| e.into_inner());
    *guard = catalog;
}

/// The language code currently serving `tr`.
pub fn current_language() -> String {
    catalog_slot()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .lang()
        .to_string()
}

/// Locale metadata from a parsed file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LocaleMeta {
    pub code: String,
    pub name: String,
    pub native: String,
}

fn locale_meta(text: &str, fallback_code: &str) -> Option<LocaleMeta> {
    let value: toml::Value = text.parse().ok()?;
    let meta = value.get("meta")?;
    Some(LocaleMeta {
        code: meta
            .get("code")?
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| fallback_code.to_string()),
        name: meta.get("name")?.as_str().map(str::to_string)?,
        native: meta.get("native")?.as_str().map(str::to_string)?,
    })
}

/// Every locale the installation can switch to: sanitized disk files plus the embedded one.
/// Names come from `[meta]`; hostile file names never reach this list.
pub fn discover_locales() -> Vec<LocaleMeta> {
    let mut out = Vec::new();
    if let Some(dir) = program_data_locales_dir() {
        let mut codes: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.path().extension()?.to_str().map(str::to_string))
            .zip(
                std::fs::read_dir(&dir)
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.ok()),
            )
            .filter_map(|(ext, e)| {
                if ext != "toml" {
                    return None;
                }
                let stem = e.path().file_stem()?.to_str()?.to_string();
                sanitize_lang_code(&stem)
            })
            .collect();
        codes.sort();
        codes.dedup();
        for code in codes {
            if let Ok(text) = std::fs::read_to_string(dir.join(format!("{code}.toml")))
                && let Some(meta) = locale_meta(&text, &code)
            {
                out.push(meta);
            }
        }
    }
    if !out.iter().any(|m| m.code == "en")
        && let Some(meta) = locale_meta(EMBEDDED_EN, "en")
    {
        out.push(meta);
    }
    out
}

/// Test support: the checked-in locales directory (integration tests parse it).
pub fn locales_dir_for_tests() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("locales")
}

/// Test support: the interpolator itself (the check round-trips through it).
pub fn interpolate_for_tests(text: &str, args: &[(&str, &str)]) -> String {
    interpolate(text, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, body: &str) {
        std::fs::write(dir.join(name), body).unwrap();
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-i18n-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn sanitize_rejects_paths_and_junk() {
        assert_eq!(sanitize_lang_code("ru"), Some("ru".to_string()));
        assert_eq!(sanitize_lang_code("pt-BR"), Some("pt-BR".to_string()));
        assert_eq!(sanitize_lang_code(" zh_TW "), Some("zh_TW".to_string()));
        assert_eq!(sanitize_lang_code("../etc"), None);
        assert_eq!(sanitize_lang_code("a/b"), None);
        assert_eq!(sanitize_lang_code("a\\b"), None);
        assert_eq!(sanitize_lang_code(""), None);
        assert_eq!(sanitize_lang_code("x".repeat(20).as_str()), None);
        assert_eq!(sanitize_lang_code("ru; rm -rf"), None);
    }

    #[test]
    fn base_language_strips_region() {
        assert_eq!(base_language("pt-BR").as_deref(), Some("pt"));
        assert_eq!(base_language("zh_TW").as_deref(), Some("zh"));
        assert_eq!(base_language("ru"), None);
        assert_eq!(base_language("-ru"), None);
    }

    #[test]
    fn four_level_fallback_in_order() {
        let dir = temp_dir("fallback");
        write(
            &dir,
            "en.toml",
            "[strings]\ngreet = \"Hello\"\nby = \"Bye\"\n",
        );
        write(&dir, "pt.toml", "[strings]\ngreet = \"Ola\"\n");
        write(&dir, "pt-BR.toml", "[strings]\ngreet = \"Oi\"\n");
        let cat = LocaleCatalog::load_from(Some(&dir), "pt-BR");
        assert_eq!(cat.get("greet"), Some("Oi")); // 1: <lang>
        assert_eq!(cat.get("by"), Some("Bye")); // 3: disk en
        assert_eq!(cat.sources(), 4);
        let cat = LocaleCatalog::load_from(Some(&dir), "pt");
        assert_eq!(cat.get("greet"), Some("Ola")); // 2: base
        let cat = LocaleCatalog::load_from(Some(&dir), "de");
        assert_eq!(cat.get("greet"), Some("Hello")); // 3: disk en
        assert_eq!(cat.get("missing-key"), None); // 5 happens in `tr`
        let cat = LocaleCatalog::load_from(Some(&dir), "../evil");
        assert_eq!(cat.get("greet"), Some("Hello")); // hostile code: en only
    }

    #[test]
    fn embedded_en_is_the_final_layer() {
        let cat = LocaleCatalog::load_from(None, "xx");
        assert_eq!(cat.get("Start"), Some("Start"));
        assert!(cat.len() > 100); // the extracted installer strings are baked in
        assert_eq!(cat.sources(), 1);
    }

    #[test]
    fn interpolation_walks_placeholders() {
        let out = interpolate(
            "Installing {name} ({step}/{total})",
            &[("name", "Notepad"), ("step", "2"), ("total", "5")],
        );
        assert_eq!(out, "Installing Notepad (2/5)");
        let out = interpolate("{missing} stays", &[("other", "x")]);
        assert_eq!(out, "{missing} stays");
        let out = interpolate("braces {alone and }end", &[]);
        assert_eq!(out, "braces {alone and }end");
    }

    #[test]
    fn placeholder_extraction() {
        let mut expected = BTreeSet::new();
        expected.insert("a".to_string());
        expected.insert("b".to_string());
        assert_eq!(placeholders("{a} and {b}"), expected);
        assert_eq!(placeholders("none"), BTreeSet::new());
        assert_eq!(placeholders("{unclosed"), BTreeSet::new());
        assert_eq!(placeholders("text } alone"), BTreeSet::new());
        let mut once = BTreeSet::new();
        once.insert("x".to_string());
        assert_eq!(placeholders("{x} {x}"), once); // deduped
    }

    #[test]
    fn flatten_dots_tables_and_skips_meta() {
        let map = locale_entries("[meta]\ncode = \"ru\"\n\n[installer]\nlabel = \"X\"\n\n[installer.deep]\ninner = \"Y\"\n").unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map.get("installer.label").map(|b| &**b), Some("X"));
        assert_eq!(map.get("installer.deep.inner").map(|b| &**b), Some("Y"));
    }

    #[test]
    fn set_language_rejects_junk_and_switches() {
        let before = current_language();
        assert!(!set_language("../evil"));
        assert_eq!(current_language(), before);
        assert!(set_language("de")); // embedded en serves every key anyway
        assert_eq!(current_language(), "de");
        assert_eq!(tr("Start"), "Start"); // fallback reaches the key (== English)
        reload_language(); // back to lang.txt/system
    }

    #[test]
    fn discover_locales_includes_embedded_en() {
        let found = discover_locales();
        assert!(
            found
                .iter()
                .any(|m| m.code == "en" && m.native == "English")
        );
    }
}
