use crate::catalog;
use std::path::PathBuf;
use std::sync::Mutex;

struct CachedModels {
    pack: PathBuf,
    vad: PathBuf,
    models: tinyasr::Models,
}

static CACHE: Mutex<Option<CachedModels>> = Mutex::new(None);

pub fn clear_cache() {
    if let Ok(mut guard) = CACHE.lock() {
        *guard = None;
    }
}

pub fn pcm16_le_to_f32(samples: &[u8]) -> Result<Vec<f32>, String> {
    if !samples.len().is_multiple_of(2) {
        return Err(t!(
            "Неверная длина 16-битного PCM",
            "Invalid 16-bit PCM length",
            tw: "16 位元 PCM 長度無效",
            zh: "16 位 PCM 长度无效"
        ).to_owned());
    }
    let mut out = Vec::with_capacity(samples.len() / 2);
    for chunk in samples.chunks_exact(2) {
        let s = i16::from_le_bytes([chunk[0], chunk[1]]);
        out.push(f32::from(s) / 32768.0);
    }
    Ok(out)
}

pub fn join_words(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for word in words {
        let piece = word.text.trim();
        if piece.is_empty() {
            continue;
        }
        if !out.is_empty() && !word.join {
            out.push(' ');
        }
        out.push_str(piece);
    }
    out
}

pub fn pick_model_lang<'a>(available: &'a [&'a str], preferred: &str, base_code: &str) -> Option<&'a str> {
    if let Some(&exact) = available.iter().find(|l| l.eq_ignore_ascii_case(preferred)) {
        return Some(exact);
    }
    if let Some(&exact_base) = available.iter().find(|l| l.eq_ignore_ascii_case(base_code)) {
        return Some(exact_base);
    }
    let prefix = format!("{base_code}-").to_ascii_lowercase();
    if let Some(&pref) = available.iter().find(|l| l.to_ascii_lowercase().starts_with(&prefix)) {
        return Some(pref);
    }
    available.first().copied()
}

pub fn transcribe(samples: &[u8]) -> Result<String, String> {
    let entry = catalog::selection().ok_or_else(|| {
        t!(
            "Выберите язык в настройках",
            "Select a language in settings",
            tw: "請在設定中選取語言",
            zh: "请在设置中选择语言"
        ).to_owned()
    })?;
    let root = catalog::root()?;
    let pack = catalog::pack_path(&root, entry);
    let vad = catalog::vad_path(&root);
    if !catalog::is_installed_in(&root, entry) {
        return Err(t!(
            "Скачайте выбранную модель",
            "Download the selected model",
            tw: "請下載所選的模型",
            zh: "请下载所选模型"
        ).to_owned());
    }
    let pcm = pcm16_le_to_f32(samples)?;
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let needs_load = guard.as_ref().is_none_or(|c| c.pack != pack || c.vad != vad);
    if needs_load {
        let mut models = tinyasr::Models::load_file(&pack, &vad).map_err(|e| {
            tf!(
                "TinyASR не удалось загрузить модель: {}",
                "TinyASR could not load the model: {}",
                tw: "TinyASR 無法載入模型：{}",
                zh: "TinyASR 无法加载模型：{}",
                e
            )
        })?;
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
        models.set_threads(threads);
        *guard = Some(CachedModels { pack, vad, models });
    }
    let cached = guard.as_ref().expect("cached TinyASR model");
    let available = cached.models.langs();
    let lang = pick_model_lang(&available, &entry.model_lang, &entry.code).ok_or_else(|| {
        t!(
            "Язык не поддерживается этой моделью",
            "Language is not supported by this model",
            tw: "此模型不支援該語言",
            zh: "此模型不支持该语言"
        ).to_owned()
    })?;
    let mut tr = tinyasr::Transcription::new(&cached.models, lang, tinyasr::DEFAULT_BEAM).map_err(|e| {
        tf!(
            "Ошибка распознавания TinyASR: {}",
            "TinyASR recognition failed: {}",
            tw: "TinyASR 語音辨識失敗：{}",
            zh: "TinyASR 语音识别失败：{}",
            e
        )
    })?;
    tr.push(&pcm);
    tr.finish();
    let mut words = Vec::new();
    for batch in tr {
        words.extend(batch);
    }
    Ok(join_words(&words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm16_conversion_handles_extremes_and_odd_length() {
        assert!(pcm16_le_to_f32(&[0]).is_err());
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0i16.to_le_bytes());
        bytes.extend_from_slice(&i16::MAX.to_le_bytes());
        bytes.extend_from_slice(&i16::MIN.to_le_bytes());
        let pcm = pcm16_le_to_f32(&bytes).unwrap();
        assert_eq!(pcm.len(), 3);
        assert_eq!(pcm[0], 0.0);
        assert!((pcm[1] - (32767.0 / 32768.0)).abs() < 1e-6);
        assert_eq!(pcm[2], -1.0);
    }

    #[test]
    fn join_words_respects_join_flag_and_punctuation() {
        let words = vec![
            tinyasr::Word { text: "Hello".into(), start: 0.0, end: 0.4, join: false },
            tinyasr::Word { text: ",".into(), start: 0.4, end: 0.45, join: true },
            tinyasr::Word { text: "world".into(), start: 0.5, end: 0.9, join: false },
            tinyasr::Word { text: "!".into(), start: 0.9, end: 0.95, join: true },
        ];
        assert_eq!(join_words(&words), "Hello, world!");
    }

    #[test]
    fn pick_model_lang_prefers_exact_then_base_prefix() {
        let langs = ["en-US", "en-GB", "ru"];
        assert_eq!(pick_model_lang(&langs, "en-GB", "en"), Some("en-GB"));
        assert_eq!(pick_model_lang(&langs, "en-AU", "en"), Some("en-US"));
        assert_eq!(pick_model_lang(&langs, "ru", "ru"), Some("ru"));
        assert_eq!(pick_model_lang(&[], "en", "en"), None);
    }
}
