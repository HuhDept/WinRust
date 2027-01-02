use crate::catalog_names;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const MODELS_JSON: &str = include_str!("../models.json");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelAsset {
    pub file_name: String,
    pub url: String,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageEntry {
    pub code: String,
    pub model_lang: String,
    pub name: String,
    pub pack_file: String,
    pub url: String,
    pub version: u32,
}

#[derive(Debug)]
pub struct Catalog {
    pub vad: ModelAsset,
    pub languages: Vec<LanguageEntry>,
}

#[derive(Deserialize)]
struct RawEntry {
    languages: Vec<String>,
    model: String,
    version: u32,
}

fn unpacked_name(url: &str) -> Result<String, String> {
    let base = url.rsplit('/').next().unwrap_or("");
    let stripped = base.strip_suffix(".gz").unwrap_or(base);
    if stripped.is_empty() || stripped.contains(['\\', '/', ':']) || stripped.starts_with('.') {
        return Err(format!("Invalid model URL filename: {url}"));
    }
    Ok(stripped.to_owned())
}

fn base_lang(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or(tag).to_ascii_lowercase()
}

pub fn parse_catalog(json: &str, runtime_version: u32) -> Result<Catalog, String> {
    let entries: Vec<RawEntry> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut vad: Option<ModelAsset> = None;
    let mut best: BTreeMap<String, (u32, usize, usize, Vec<String>, String, String)> = BTreeMap::new();

    for (idx, entry) in entries.into_iter().enumerate() {
        if entry.version > runtime_version {
            continue;
        }
        if entry.languages.iter().any(|l| l == "silero-vad") {
            let file_name = unpacked_name(&entry.model)?;
            if vad.as_ref().is_none_or(|v| entry.version > v.version) {
                vad = Some(ModelAsset { file_name, url: entry.model, version: entry.version });
            }
            continue;
        }
        if !entry.model.ends_with(".tzf.gz") {
            continue;
        }
        let pack_file = unpacked_name(&entry.model)?;
        let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for tag in entry.languages {
            grouped.entry(base_lang(&tag)).or_default().push(tag);
        }
        for (base, variants) in grouped {
            let replace = match best.get(&base) {
                None => true,
                Some((ver, count, prev_idx, _, _, _)) => {
                    (entry.version, variants.len(), usize::MAX - idx) > (*ver, *count, usize::MAX - *prev_idx)
                }
            };
            if replace {
                best.insert(base, (entry.version, variants.len(), idx, variants, pack_file.clone(), entry.model.clone()));
            }
        }
    }

    let vad = vad.ok_or_else(|| "Missing silero-vad entry in models.json".to_owned())?;
    let mut languages = Vec::new();
    for (base, (version, _, _, variants, pack_file, url)) in best {
        let split_variants = (base == "zh" && variants.iter().any(|v| v == "zh-Hans") && variants.iter().any(|v| v == "zh-Hant"))
            || (base == "no" && variants.iter().any(|v| v == "no-Bokmål") && variants.iter().any(|v| v == "no-Nynorsk"));
        if split_variants {
            for tag in variants {
                let name = catalog_names::display_name(&tag).to_owned();
                languages.push(LanguageEntry {
                    code: tag.clone(),
                    model_lang: tag,
                    name,
                    pack_file: pack_file.clone(),
                    url: url.clone(),
                    version,
                });
            }
        } else {
            let model_lang = variants.into_iter().next().unwrap_or_else(|| base.clone());
            let name = catalog_names::display_name(&base).to_owned();
            languages.push(LanguageEntry { code: base, model_lang, name, pack_file, url, version });
        }
    }
    languages.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.code.cmp(&b.code)));
    Ok(Catalog { vad, languages })
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| parse_catalog(MODELS_JSON, tinyasr::version()).expect("valid embedded TinyASR models.json"))
}

pub fn languages() -> &'static [LanguageEntry] { &catalog().languages }
pub fn vad() -> &'static ModelAsset { &catalog().vad }

pub fn find_language(code: &str) -> Option<&'static LanguageEntry> {
    let trimmed = code.trim();
    let alias = match trimmed {
        "zh" => "zh-Hans",
        "no" => "no-Bokmål",
        other => other,
    };
    languages().iter().find(|e| e.code.eq_ignore_ascii_case(alias))
}

pub fn root() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| t!("LOCALAPPDATA недоступна", "LOCALAPPDATA is unavailable", tw: "無法取得 LOCALAPPDATA", zh: "无法获取 LOCALAPPDATA").to_owned())?;
    Ok(PathBuf::from(base).join("WinRust").join("VoiceInput"))
}

pub fn models_dir(root: &Path) -> PathBuf { root.join("models") }
pub fn vad_path(root: &Path) -> PathBuf { models_dir(root).join(&vad().file_name) }
pub fn pack_path(root: &Path, entry: &LanguageEntry) -> PathBuf { models_dir(root).join(&entry.pack_file) }

fn non_empty_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

pub fn is_installed_in(root: &Path, entry: &LanguageEntry) -> bool {
    non_empty_file(&vad_path(root)) && non_empty_file(&pack_path(root, entry))
}

pub fn is_installed(entry: &LanguageEntry) -> bool {
    root().is_ok_and(|r| is_installed_in(&r, entry))
}

pub fn installed_languages_in(root: &Path) -> Vec<&'static LanguageEntry> {
    languages().iter().filter(|e| is_installed_in(root, e)).collect()
}

pub fn selection_in(root: &Path) -> Option<&'static LanguageEntry> {
    let text = fs::read_to_string(root.join("active.txt")).ok()?;
    let entry = find_language(&text)?;
    is_installed_in(root, entry).then_some(entry)
}

pub fn selection() -> Option<&'static LanguageEntry> {
    root().ok().and_then(|r| selection_in(&r))
}

fn write_atomic_text(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp, contents).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    Ok(())
}

pub fn select_in(root: &Path, code: &str) -> Result<&'static LanguageEntry, String> {
    let entry = find_language(code).ok_or_else(|| {
        t!("Неподдерживаемый язык", "Unsupported language", tw: "不支援的語言", zh: "不支持的语言").to_owned()
    })?;
    if !is_installed_in(root, entry) {
        return Err(t!("Модель не скачана", "Model has not been downloaded", tw: "模型尚未下載", zh: "尚未下载模型").to_owned());
    }
    write_atomic_text(&root.join("active.txt"), &format!("{}\n", entry.code))?;
    Ok(entry)
}

pub fn select(code: &str) -> Result<&'static LanguageEntry, String> {
    select_in(&root()?, code)
}

pub fn remove_in(root: &Path, code: &str) -> Result<(), String> {
    let entry = find_language(code).ok_or_else(|| {
        t!("Неподдерживаемый язык", "Unsupported language", tw: "不支援的語言", zh: "不支持的语言").to_owned()
    })?;
    let pack = pack_path(root, entry);
    if pack.exists() {
        fs::remove_file(&pack).map_err(|e| e.to_string())?;
    }
    let active_path = root.join("active.txt");
    let active_used_pack = fs::read_to_string(&active_path)
        .ok()
        .and_then(|s| find_language(&s))
        .is_some_and(|cur| cur.pack_file == entry.pack_file);
    let remaining = installed_languages_in(root);
    if active_used_pack {
        if let Some(next) = remaining.first() {
            write_atomic_text(&active_path, &format!("{}\n", next.code))?;
        } else {
            let _ = fs::remove_file(&active_path);
        }
    }
    if remaining.is_empty() {
        let _ = fs::remove_file(vad_path(root));
    }
    Ok(())
}

pub fn remove(code: &str) -> Result<(), String> {
    remove_in(&root()?, code)
}

pub fn suggested_default_language() -> &'static LanguageEntry {
    let code = catalog_names::default_code_for_ui_lang(crate::ui_language::lang());
    find_language(code).or_else(|| find_language("en")).expect("en in catalog")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("winrust-voice-cat-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn catalog_covers_75_languages_and_resolves_versions() {
        let cat = catalog();
        assert_eq!(cat.vad.file_name, "silero_vad.onnx");
        assert!(cat.vad.url.starts_with("https://huggingface.co/TelegramMessenger/TinyASR/"));
        assert_eq!(cat.languages.len(), 75);
        let mut codes = HashSet::new();
        for lang in &cat.languages {
            assert!(codes.insert(lang.code.as_str()), "duplicate code {}", lang.code);
            assert_ne!(lang.name, "Unknown", "missing display name for {}", lang.code);
            assert!(lang.pack_file.ends_with(".tzf"), "bad pack {}", lang.pack_file);
            assert!(lang.url.starts_with("https://huggingface.co/TelegramMessenger/TinyASR/"));
        }
        let en = find_language("en").unwrap();
        assert_eq!(en.pack_file, "en.tzf");
        assert_eq!(en.version, 11);
        assert_eq!(en.model_lang, "en-US");
        assert_eq!(find_language("ru").unwrap().pack_file, "en-ru-uk.tzf");
        assert_eq!(find_language("uk").unwrap().pack_file, "en-ru-uk.tzf");
        assert_eq!(find_language("zh-Hans").unwrap().pack_file, "zh.tzf");
        assert_eq!(find_language("zh-Hant").unwrap().pack_file, "zh.tzf");
    }

    #[test]
    fn version_resolution_ignores_entries_newer_than_runtime() {
        let json = r#"[
            {"languages": ["silero-vad"], "model": "https://example.com/silero_vad.onnx.gz", "version": 10},
            {"languages": ["en"], "model": "https://example.com/en-v10.tzf.gz", "version": 10},
            {"languages": ["en"], "model": "https://example.com/en-v99.tzf.gz", "version": 99}
        ]"#;
        let parsed = parse_catalog(json, 11).unwrap();
        assert_eq!(parsed.languages.len(), 1);
        assert_eq!(parsed.languages[0].pack_file, "en-v10.tzf");
    }

    #[test]
    fn selection_persistence_switching_and_removal_lifecycle() {
        let root = temp_root("lifecycle");
        let en = find_language("en").unwrap();
        let ru = find_language("ru").unwrap();
        assert!(!is_installed_in(&root, en));
        assert!(select_in(&root, "en").is_err());

        fs::create_dir_all(models_dir(&root)).unwrap();
        fs::write(vad_path(&root), b"vad").unwrap();
        fs::write(pack_path(&root, en), b"en-weights").unwrap();
        fs::write(pack_path(&root, ru), b"ru-weights").unwrap();

        assert!(is_installed_in(&root, en));
        assert!(is_installed_in(&root, ru));
        assert_eq!(select_in(&root, "en").unwrap().code, "en");
        assert_eq!(selection_in(&root).unwrap().code, "en");
        assert_eq!(select_in(&root, "ru").unwrap().code, "ru");
        assert_eq!(selection_in(&root).unwrap().code, "ru");

        remove_in(&root, "ru").unwrap();
        assert!(!is_installed_in(&root, ru));
        assert!(vad_path(&root).is_file(), "VAD stays while en is installed");
        assert_eq!(selection_in(&root).unwrap().code, "en");

        remove_in(&root, "en").unwrap();
        assert!(!is_installed_in(&root, en));
        assert!(!vad_path(&root).exists(), "VAD removed when no packs remain");
        assert!(selection_in(&root).is_none());
        let _ = fs::remove_dir_all(&root);
    }
}
