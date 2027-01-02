use crate::catalog::{self, Model};
use std::{fs, io::{self, Write}, os::windows::process::CommandExt, path::{Path, PathBuf},
    process::{Command, Stdio}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

struct WorkDir(PathBuf);

impl WorkDir {
    fn create() -> io::Result<Self> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(io::Error::other)?.as_nanos();
        let path = std::env::temp_dir().join(format!("winrust-voice-{}-{stamp}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn write_wav(path: &Path, samples: &[u8]) -> io::Result<()> {
    let length = u32::try_from(samples.len()).ok().filter(|n| n % 2 == 0 && *n <= u32::MAX - 36)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid PCM length"))?;
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + length).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&16000u32.to_le_bytes())?;
    out.write_all(&32000u32.to_le_bytes())?;
    out.write_all(&2u16.to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&length.to_le_bytes())?;
    out.write_all(samples)
}

pub fn transcribe(root: &Path, model: &Model, language: &str, samples: &[u8]) -> Result<String, String> {
    if model.engine != catalog::Engine::Whisper || !model.supports(language) {
        return Err(t!("Неподдерживаемая модель или язык", "Unsupported model or language", tw: "不支援的模型或語言", zh: "不支持的模型或语言").into());
    }
    let runtime = root.join("packages").join(model.runtime().name);
    let weights = root.join("packages").join(model.file.name);
    let runtime_valid = catalog::installed_at(&runtime, model.runtime(), true);
    let weights_valid = catalog::installed_at(&weights, model.file, true);
    if !runtime_valid || !weights_valid {
        // Make a same-size modification visible to the settings download button.
        for (path, file, valid) in [(&runtime, model.runtime(), runtime_valid), (&weights, model.file, weights_valid)] {
            if !valid && catalog::installed_at(path, file, false) {
                let _ = fs::remove_file(path.join(".verified"));
            }
        }
        return Err(t!("Проверка модели или движка не пройдена. Скачайте их снова.", "Model or runtime verification failed. Download them again.", tw: "模型或執行環境驗證失敗。請重新下載。", zh: "模型或运行环境验证失败，请重新下载。").into());
    }
    let work = WorkDir::create().map_err(|e| e.to_string())?;
    let input = work.0.join("audio.wav");
    let output = work.0.join("result");
    write_wav(&input, samples).map_err(|e| e.to_string())?;
    let mut child = Command::new(runtime.join("whisper-cli.exe"))
        .current_dir(&runtime).creation_flags(0x08000000)
        .args(["-ng", "-np", "-nt", "-otxt", "-l", language, "-m"])
        .arg(weights.join(model.file.members[0].path)).arg("-f").arg(&input)
        .arg("-of").arg(&output).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|e| e.to_string())?;
    let started = Instant::now();
    let limit = Duration::from_secs(180 + (samples.len() as u64 / 32000).saturating_mul(12));
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => break,
            Some(_) => return Err(t!("Ошибка распознавания Whisper", "Whisper recognition failed", tw: "Whisper 辨識失敗", zh: "Whisper 识别失败").into()),
            None if started.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(t!("Превышено время распознавания Whisper", "Whisper recognition timed out", tw: "Whisper 辨識逾時", zh: "Whisper 识别超时").into());
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    let path = output.with_extension("txt");
    let metadata = fs::metadata(&path).map_err(|e| e.to_string())?;
    if metadata.len() > 16 * 1024 * 1024 {
        return Err(t!("Ошибка распознавания Whisper", "Whisper recognition failed", tw: "Whisper 辨識失敗", zh: "Whisper 识别失败").into());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires verified Whisper packages and a 16 kHz mono PCM WAV"]
    fn smoke_whisper() {
        let root = PathBuf::from(std::env::var("VOICE_INPUT_WHISPER_TEST_ROOT").expect("set VOICE_INPUT_WHISPER_TEST_ROOT"));
        let wav = fs::read(std::env::var("VOICE_INPUT_WHISPER_TEST_WAV").expect("set VOICE_INPUT_WHISPER_TEST_WAV")).unwrap();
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
        let language = std::env::var("VOICE_INPUT_WHISPER_TEST_LANG").unwrap_or_else(|_| "auto".into());
        for id in ["whisper-tiny", "whisper-base"] {
            let text = transcribe(&root, catalog::find(id).unwrap(), &language, pcm.expect("WAV data chunk")).unwrap();
            println!("{id}: {text}");
            assert!(!text.is_empty());
            if let Ok(expected) = std::env::var("VOICE_INPUT_WHISPER_TEST_EXPECT") {
                assert!(text.to_lowercase().contains(&expected.to_lowercase()), "{id}: expected {expected}");
            }
        }
    }

    #[test]
    fn wav_header_matches_recording_format() {
        let work = WorkDir::create().unwrap();
        let path = work.0.join("test.wav");
        write_wav(&path, &[1, 0, 2, 0]).unwrap();
        let bytes = fs::read(path).unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[24..28], &16000u32.to_le_bytes());
        assert_eq!(&bytes[40..44], &4u32.to_le_bytes());
        assert_eq!(&bytes[44..], &[1, 0, 2, 0]);
        assert!(write_wav(&work.0.join("bad.wav"), &[1]).is_err());
    }
}
