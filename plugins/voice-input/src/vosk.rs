mod api;
use crate::catalog;
use std::path::Path;

pub fn transcribe(samples: &[u8]) -> Result<String, String> {
    let (model, _) = catalog::selection().ok_or(t!("Выберите модель в настройках", "Select a model in settings", tw: "請在設定中選取模型"))?;
    transcribe_at(&catalog::root()?, model, samples)
}

fn transcribe_at(root: &Path, model: &catalog::Model, samples: &[u8]) -> Result<String, String> {
    let packages = root.join("packages");
    let runtime = packages.join(catalog::RUNTIME.name);
    let model_path = packages.join(model.file.name);
    let runtime_valid = catalog::installed_at(&runtime, catalog::RUNTIME, true);
    let model_valid = catalog::installed_at(&model_path, model.file, true);
    if !runtime_valid || !model_valid {
        // A same-size modification can pass the fast settings check. Invalidate
        // the marker so the user can download a fresh verified copy.
        for (path, file, valid) in [(&runtime, catalog::RUNTIME, runtime_valid), (&model_path, model.file, model_valid)] {
            if !valid && catalog::installed_at(path, file, false) {
                let _ = std::fs::remove_file(path.join(".verified"));
            }
        }
        return Err(t!("Скачайте выбранную модель", "Download the selected model", tw: "請下載所選的模型").into());
    }
    api::Api::load(&runtime.join("libvosk.dll"))?.recognize(&model_path, samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Run in a separate test process with an explicitly prepared package directory.
    #[test]
    #[ignore = "requires verified Vosk packages and a 16 kHz mono PCM WAV"]
    fn smoke_installed_model() {
        let root = std::env::var("VOICE_INPUT_TEST_ROOT").expect("set VOICE_INPUT_TEST_ROOT");
        let wav = std::fs::read(std::env::var("VOICE_INPUT_TEST_WAV").expect("set VOICE_INPUT_TEST_WAV")).unwrap();
        assert!(wav.len() >= 44 && &wav[..4] == b"RIFF" && &wav[8..12] == b"WAVE");
        let mut pos = 12usize;
        let mut pcm = None;
        let mut format_ok = false;
        while pos + 8 <= wav.len() {
            let size = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let start = pos + 8;
            assert!(start + size <= wav.len());
            if &wav[pos..pos + 4] == b"fmt " && size >= 16 {
                format_ok = wav[start..start + 2] == 1u16.to_le_bytes()
                    && wav[start + 2..start + 4] == 1u16.to_le_bytes()
                    && wav[start + 4..start + 8] == 16000u32.to_le_bytes()
                    && wav[start + 14..start + 16] == 16u16.to_le_bytes();
            }
            if &wav[pos..pos + 4] == b"data" { pcm = Some(&wav[start..start + size]); }
            pos = start + size + (size & 1);
        }
        assert!(format_ok, "expected 16 kHz mono 16-bit PCM");
        let model = catalog::find(&std::env::var("VOICE_INPUT_TEST_LANG").unwrap_or_else(|_| "en".into())).unwrap();
        let text = transcribe_at(Path::new(&root), model, pcm.expect("WAV data chunk")).unwrap();
        println!("{text}");
        assert!(!text.is_empty());
    }
}
