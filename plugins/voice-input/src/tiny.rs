use crate::catalog;
use std::fs;

pub fn transcribe(samples: &[u8]) -> Result<String, String> {
    let (model, language) = catalog::selection().ok_or(t!("Выберите модель в настройках", "Select a model in settings", tw: "請在設定中選取模型"))?;
    transcribe_with(model, &language, samples)
}

fn transcribe_with(
    model: &catalog::Model,
    language: &str,
    samples: &[u8],
) -> Result<String, String> {
    if !catalog::installed_model(model)? {
        return Err(t!("Скачайте выбранную модель", "Download the selected model", tw: "請下載所選的模型").into());
    }
    let vad = fs::read(catalog::model_path(catalog::VAD)?).map_err(|e| e.to_string())?;
    let lid_path = catalog::model_path(catalog::LID)?;
    let mut models = tinyasr::Models::load_file(
        catalog::model_path(model.file)?,
        catalog::model_path(catalog::VAD)?,
    )
    .map_err(str::to_owned)?;
    models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
    let audio: Vec<f32> = samples
        .chunks_exact(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0)
        .collect();
    let lang = if language == "auto" && model.languages.contains('-') {
        let bytes = fs::read(lid_path).map_err(|e| e.to_string())?;
        let mut lid = tinyasr::lid::Model::from_bytes(&bytes).map_err(str::to_owned)?;
        lid.set_vad(&vad).map_err(str::to_owned)?;
        lid.detect(&audio, &models.langs())
            .map(|(l, _)| l)
            .ok_or(t!("Не удалось определить язык. Выберите его в настройках", "Could not detect the language. Select it in settings", tw: "無法偵測語言。請在設定中選取語言"))?
    } else if language == "auto" {
        model.languages.to_owned()
    } else {
        language.to_owned()
    };
    let mut transcription = tinyasr::Transcription::new(&models, &lang, tinyasr::DEFAULT_BEAM)?;
    transcription.push(&audio);
    transcription.finish();
    let mut text = String::new();
    for word in transcription.flatten() {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    Ok(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Requires an installed model and a 16 kHz, mono, 16-bit PCM WAV.
    #[test]
    #[ignore = "requires installed TinyASR and VOICE_INPUT_TEST_WAV"]
    fn smoke_installed_model() {
        let path = std::env::var("VOICE_INPUT_TEST_WAV").expect("set VOICE_INPUT_TEST_WAV");
        let wav = fs::read(path).expect("read test WAV");
        assert!(wav.len() >= 44 && &wav[..4] == b"RIFF" && &wav[8..12] == b"WAVE");
        let mut pos = 12usize;
        let mut pcm = None;
        while pos + 8 <= wav.len() {
            let size = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let start = pos + 8;
            assert!(start + size <= wav.len());
            if &wav[pos..pos + 4] == b"data" {
                pcm = Some(&wav[start..start + size]);
                break;
            }
            pos = start + size + (size & 1);
        }
        let pcm = pcm.expect("WAV data chunk");
        let model = catalog::find("en-ru-uk").unwrap();
        let language = std::env::var("VOICE_INPUT_TEST_LANG").unwrap_or_else(|_| "en".into());
        for language in [language.as_str(), "auto"] {
            let result = transcribe_with(model, language, pcm).expect("transcribe");
            println!("{language}: {result}");
            assert!(!result.is_empty(), "empty transcription");
        }
    }
}
