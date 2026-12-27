use std::path::PathBuf;

#[derive(Clone, Copy)]
pub struct File {
    pub name: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

pub struct Model {
    pub id: &'static str,
    pub file: File,
    pub languages: &'static str,
}

#[path = "catalog_data.rs"]
mod data;
pub use data::{LID, MODELS, REVISION, VAD};

pub fn root() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
    Ok(PathBuf::from(base).join("WinRust").join("VoiceInput"))
}

pub fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

pub fn language_name(code: &str) -> &str {
    match code {
        "en" => t!("Английский", "English"),
        "ru" => t!("Русский", "Russian"),
        "uk" => t!("Украинский", "Ukrainian"),
        "es" => t!("Испанский", "Spanish"),
        "it" => t!("Итальянский", "Italian"),
        "pt" => t!("Португальский", "Portuguese"),
        "fr" => t!("Французский", "French"),
        "de" => t!("Немецкий", "German"),
        "ja" => t!("Японский", "Japanese"),
        "ko" => t!("Корейский", "Korean"),
        "zh" => t!("Китайский", "Chinese"),
        "tr" => t!("Турецкий", "Turkish"),
        "pl" => t!("Польский", "Polish"),
        "ar" => t!("Арабский", "Arabic"),
        "hi" => t!("Хинди", "Hindi"),
        "vi" => t!("Вьетнамский", "Vietnamese"),
        "fa" => t!("Персидский", "Persian"),
        "he" => t!("Иврит", "Hebrew"),
        _ => code,
    }
}

pub fn description(model: &Model) -> String {
    model
        .languages
        .split('-')
        .map(language_name)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn unpacked_name(file: File) -> &'static str {
    file.name
        .strip_prefix("models/")
        .unwrap_or(file.name)
        .strip_suffix(".gz")
        .expect("catalog files are gzip archives")
}

pub fn installed(file: File) -> Result<bool, String> {
    let path = root()?.join("models").join(unpacked_name(file));
    let marker = path.with_extension(format!(
        "{}.verified",
        path.extension().and_then(|s| s.to_str()).unwrap_or("model")
    ));
    Ok(path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0)
        && std::fs::read_to_string(marker).is_ok_and(|s| s == file.sha256))
}

pub fn installed_model(model: &Model) -> Result<bool, String> {
    Ok(installed(model.file)? && installed(VAD)? && installed(LID)?)
}

pub fn model_path(file: File) -> Result<PathBuf, String> {
    Ok(root()?.join("models").join(unpacked_name(file)))
}

pub fn selection() -> Option<(&'static Model, String)> {
    let s = std::fs::read_to_string(root().ok()?.join("active.txt")).ok()?;
    let mut lines = s.lines();
    let m = find(lines.next()?)?;
    let lang = lines.next().unwrap_or("auto");
    if lang != "auto" && !m.languages.split('-').any(|l| l == lang) {
        return None;
    }
    Some((m, lang.to_owned()))
}

pub fn select(model: &Model, language: &str) -> Result<(), String> {
    if !installed_model(model)? {
        return Err(t!("Модель ещё не скачана", "Model has not been downloaded").into());
    }
    if language != "auto" && !model.languages.split('-').any(|l| l == language) {
        return Err(t!("Язык отсутствует в модели", "Language is not supported by this model").into());
    }
    let root = root()?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let tmp = root.join("active.tmp");
    std::fs::write(&tmp, format!("{}\n{}\n", model.id, language)).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, root.join("active.txt")).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_catalog() {
        assert_eq!(MODELS[0].id, "en-ru-uk");
        for m in MODELS {
            assert!(m.file.name.starts_with("models/") && m.file.name.ends_with(".tzf.gz"));
            assert_eq!(m.file.sha256.len(), 64);
            assert!(m.file.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(m.file.bytes > 0);
            assert!(!m.id.contains(['/', '\\', '.']));
            assert!(!description(m).is_empty());
        }
        assert_eq!(unpacked_name(VAD), "silero_vad.onnx");
        assert_eq!(unpacked_name(LID), "tinylid.bin");
    }
}
