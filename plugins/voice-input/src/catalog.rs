use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub struct Member {
    pub path: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

#[derive(Clone, Copy)]
pub struct File {
    pub name: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
    pub members: &'static [Member],
}

pub struct Model {
    pub engine: Engine,
    pub id: &'static str,
    pub file: File,
    pub languages: &'static str,
    pub mirror: &'static str,
    pub license: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine { Vosk, Whisper }

impl Model {
    pub fn runtime(&self) -> File {
        match self.engine { Engine::Vosk => RUNTIME, Engine::Whisper => whisper_catalog::RUNTIME }
    }

    pub fn supports(&self, language: &str) -> bool {
        match self.engine {
            Engine::Vosk => language == self.languages,
            Engine::Whisper => WHISPER_LANGUAGES.contains(&language),
        }
    }

    pub fn engine_name(&self) -> &'static str {
        match self.engine { Engine::Vosk => "Vosk", Engine::Whisper => "Whisper" }
    }
}

pub const WHISPER_LANGUAGES: &[&str] = &[
    "auto", "ru", "en", "uk", "de", "es", "fr", "it", "pt", "zh", "ja", "ko", "pl", "cs", "tr", "nl", "hi", "fa", "ca", "vi",
];

#[path = "whisper_catalog.rs"]
pub mod whisper_catalog;

#[path = "catalog_data.rs"]
mod data;
pub use data::{MODELS, RUNTIME};

pub fn root() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or(t!("LOCALAPPDATA is unavailable", "LOCALAPPDATA is unavailable", tw: "無法取得 LOCALAPPDATA 環境變數", zh: "无法获取 LOCALAPPDATA"))?;
    Ok(PathBuf::from(base).join("WinRust").join("VoiceInput"))
}

pub fn package_path(file: File) -> Result<PathBuf, String> {
    Ok(root()?.join("packages").join(file.name))
}

pub fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

pub fn language_name(code: &str) -> &str {
    match code {
        "auto" => t!("Автоопределение", "Auto detect", tw: "自動偵測", zh: "自动检测"),
        "en" => t!("Английский (США)", "English (US)", tw: "英文（美國）", zh: "英语（美国）"),
        "ru" => t!("Русский", "Russian", tw: "俄文", zh: "俄语"),
        "ca" => t!("Каталанский", "Catalan", tw: "加泰隆尼亞文", zh: "加泰罗尼亚语"),
        "zh" => t!("Китайский", "Chinese", tw: "中文", zh: "中文"),
        "de" => t!("Немецкий", "German", tw: "德文", zh: "德语"),
        "eo" => t!("Эсперанто", "Esperanto", tw: "世界語", zh: "世界语"),
        "es" => t!("Испанский", "Spanish", tw: "西班牙文", zh: "西班牙语"),
        "fa" => t!("Персидский", "Persian", tw: "波斯文", zh: "波斯语"),
        "fr" => t!("Французский", "French", tw: "法文", zh: "法语"),
        "hi" => t!("Хинди", "Hindi", tw: "印地文", zh: "印地语"),
        "it" => t!("Итальянский", "Italian", tw: "義大利文", zh: "意大利语"),
        "ja" => t!("Японский", "Japanese", tw: "日文", zh: "日语"),
        "nl" => t!("Нидерландский", "Dutch", tw: "荷蘭文", zh: "荷兰语"),
        "pt" => t!("Португальский", "Portuguese", tw: "葡萄牙文", zh: "葡萄牙语"),
        "tr" => t!("Турецкий", "Turkish", tw: "土耳其文", zh: "土耳其语"),
        "uz" => t!("Узбекский", "Uzbek", tw: "烏茲別克文", zh: "乌兹别克语"),
        "vi" => t!("Вьетнамский", "Vietnamese", tw: "越南文", zh: "越南语"),
        "ko" => t!("Корейский", "Korean", tw: "韓文", zh: "韩语"),
        "uk" => t!("Украинский", "Ukrainian", tw: "烏克蘭文", zh: "乌克兰语"),
        "pl" => t!("Польский", "Polish", tw: "波蘭文", zh: "波兰语"),
        "cs" => t!("Чешский", "Czech", tw: "捷克文", zh: "捷克语"),
        _ => code,
    }
}

pub fn description(model: &Model) -> String {
    if model.engine == Engine::Whisper {
        return t!("Многоязычная", "Multilingual", tw: "多語言", zh: "多语言").to_owned();
    }
    language_name(model.languages).to_owned()
}

pub fn is_reparse(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

pub fn check_file(path: &Path, bytes: u64, digest: Option<&str>) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return false };
    if is_reparse(&meta) || !meta.is_file() || meta.len() != bytes {
        return false;
    }
    let Some(expected) = digest else { return true };
    let Ok(mut input) = std::fs::File::open(path) else { return false };
    let mut hash = Sha256::new();
    if std::io::copy(&mut input, &mut hash).is_err() {
        return false;
    }
    format!("{:x}", hash.finalize()) == expected
}

pub fn installed_at(path: &Path, file: File, full: bool) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return false };
    if !meta.is_dir() || is_reparse(&meta) {
        return false;
    }
    let marker = path.join(".verified");
    if !std::fs::symlink_metadata(&marker).is_ok_and(|m| m.is_file() && !is_reparse(&m))
        || !std::fs::read_to_string(marker).is_ok_and(|s| s == file.sha256)
    {
        return false;
    }
    for member in file.members {
        let target = path.join(member.path);
        let mut parent = target.parent();
        while let Some(dir) = parent {
            if dir == path { break; }
            if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && !is_reparse(&m)) {
                return false;
            }
            parent = dir.parent();
        }
        if !check_file(&target, member.bytes, full.then_some(member.sha256)) {
            return false;
        }
    }
    // Windows resolves imported DLLs from the runtime directory. Reject any
    // extra files there, even when the expected files have valid hashes.
    if file.name == RUNTIME.name || whisper_catalog::is_runtime(file) {
        let Ok(entries) = std::fs::read_dir(path) else { return false };
        for entry in entries {
            let Ok(entry) = entry else { return false };
            let name = entry.file_name();
            let Some(name) = name.to_str() else { return false };
            if name != ".verified" && !file.members.iter().any(|m| m.path == name) {
                return false;
            }
        }
    }
    true
}

pub fn installed(file: File) -> Result<bool, String> {
    Ok(installed_at(&package_path(file)?, file, false))
}

pub fn damaged(model: &Model) -> bool {
    [model.file, model.runtime()].into_iter().any(|file| {
        package_path(file).ok().is_some_and(|path| {
            std::fs::symlink_metadata(&path).is_ok() && !installed_at(&path, file, false)
        })
    })
}

pub fn installed_model(model: &Model) -> Result<bool, String> {
    Ok(installed(model.file)? && installed(model.runtime())?)
}

pub fn selection() -> Option<(&'static Model, String)> {
    let s = std::fs::read_to_string(root().ok()?.join("active.txt")).ok()?;
    let mut lines = s.lines();
    let model = find(lines.next()?)?;
    let language = lines.next().unwrap_or(model.languages);
    model.supports(language).then(|| (model, language.to_owned()))
}

pub fn select(model: &Model, language: &str) -> Result<(), String> {
    if !installed_model(model)? {
        return Err(t!("Модель ещё не скачана", "Model has not been downloaded", tw: "尚未下載模型", zh: "尚未下载模型").into());
    }
    if !model.supports(language) {
        return Err(t!("Язык отсутствует в модели", "Language is not supported by this model", tw: "此模型不支援這個語言", zh: "此模型不支持该语言").into());
    }
    let root = root()?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    write_selection(&root, &format!("{}\n{}\n", model.id, language)).map_err(|e| e.to_string())
}

// Replace the selection only after the new contents have been written successfully.
pub fn write_selection(root: &Path, contents: &str) -> std::io::Result<()> {
    use std::{io::Write, time::{SystemTime, UNIX_EPOCH}};
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(std::io::Error::other)?.as_nanos();
    let tmp = root.join(format!(".active-{}-{stamp}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, root.join("active.txt"))
    })();
    if result.is_err() { let _ = std::fs::remove_file(&tmp); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_is_replaced_without_leaving_temporary_files() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("voice-selection-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        write_selection(&dir, "first").unwrap();
        write_selection(&dir, "second").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("active.txt")).unwrap(), "second");
        std::fs::remove_file(dir.join("active.txt")).unwrap();
        std::fs::create_dir(dir.join("active.txt")).unwrap();
        assert!(write_selection(&dir, "third").is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn catalog_is_pinned_and_paths_are_safe() {
        assert!(MODELS.len() >= 15);
        let mut ids = std::collections::HashSet::new();
        for model in MODELS {
            assert!(ids.insert(model.id));
            assert_ne!(language_name(model.languages), model.languages);
            assert!(!model.mirror.is_empty());
            assert!(matches!(model.license, "Apache-2.0" | "MIT"));
        }
        for file in MODELS.iter().map(|m| m.file).chain([RUNTIME, whisper_catalog::RUNTIME]) {
            assert_eq!(file.sha256.len(), 64);
            assert!(file.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(file.bytes > 0 && !file.members.is_empty());
            for member in file.members {
                assert_eq!(member.sha256.len(), 64);
                assert!(member.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
                assert!(member.bytes > 0 || member.sha256 == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
                assert!(!member.path.contains(['\\', ':']));
                assert!(Path::new(member.path).components().all(|c| matches!(c, std::path::Component::Normal(_))));
            }
        }
        assert!(find("en").is_some() && find("ru").is_some());
        assert!(find("en-ru-uk").is_none());
    }

    #[test]
    fn every_catalog_language_has_a_display_name() {
        for code in MODELS.iter().map(|m| m.languages).chain(WHISPER_LANGUAGES.iter().copied()) {
            let name = language_name(code);
            assert_ne!(name, code, "missing display name for {code}");
            assert!(!name.is_empty());
        }
    }

    #[test]
    fn model_languages_follow_the_engine() {
        let whisper = find("whisper-tiny").unwrap();
        assert!(whisper.supports("auto") && whisper.supports("ru") && whisper.supports("en"));
        assert!(!whisper.supports("invalid"));
        let vosk = find("ru").unwrap();
        assert!(vosk.supports("ru"));
        assert!(!vosk.supports("auto") && !vosk.supports("en"));
    }
}
