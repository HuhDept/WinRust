use crate::catalog::{self, LanguageEntry};
use flate2::read::GzDecoder;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

pub fn validate_https_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") || url.len() > 2048 || url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err(t!(
            "Недопустимый HTTPS URL модели",
            "Invalid model HTTPS URL",
            tw: "無效的模型 HTTPS 網址",
            zh: "无效的模型 HTTPS 网址"
        ).to_owned());
    }
    Ok(())
}

pub fn gunzip_atomic(gz_path: &Path, dest_path: &Path) -> Result<(), String> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dest_path.with_extension(format!("tmp.{}", std::process::id()));
    let result = (|| -> io::Result<()> {
        let src = File::open(gz_path)?;
        let mut decoder = GzDecoder::new(src);
        let mut out = File::create(&tmp)?;
        let copied = io::copy(&mut decoder, &mut out)?;
        if copied == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "empty model file"));
        }
        out.flush()?;
        out.sync_all()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if fs::rename(&tmp, dest_path).is_err() {
        let _ = fs::remove_file(dest_path);
        fs::rename(&tmp, dest_path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    Ok(())
}

#[cfg(windows)]
fn fetch_https(url: &str, dest: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    validate_https_url(url)?;
    let output = Command::new("curl.exe")
        .creation_flags(0x08000000)
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--output",
        ])
        .arg(dest)
        .arg("--")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if err.is_empty() { format!("curl exited with {}", output.status) } else { err });
    }
    Ok(())
}

#[cfg(not(windows))]
fn fetch_https(url: &str, _dest: &Path) -> Result<(), String> {
    validate_https_url(url)?;
    Err("Model downloads require Windows".to_owned())
}

fn download_and_unpack(url: &str, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let gz_tmp = dest.with_extension(format!("gz.tmp.{}", std::process::id()));
    let fetch_res = fetch_https(url, &gz_tmp);
    if let Err(e) = fetch_res {
        let _ = fs::remove_file(&gz_tmp);
        return Err(e);
    }
    let unpack_res = gunzip_atomic(&gz_tmp, dest);
    let _ = fs::remove_file(&gz_tmp);
    unpack_res
}

pub fn install_language(entry: &LanguageEntry, mut progress: impl FnMut(&str)) -> Result<(), String> {
    let root = catalog::root()?;
    let vad_dst = catalog::vad_path(&root);
    let pack_dst = catalog::pack_path(&root, entry);
    let vad_was_present = fs::metadata(&vad_dst).is_ok_and(|m| m.is_file() && m.len() > 0);
    if !vad_was_present {
        progress(t!(
            "Скачивание Silero VAD…",
            "Downloading Silero VAD…",
            tw: "正在下載 Silero VAD…",
            zh: "正在下载 Silero VAD…"
        ));
        download_and_unpack(&catalog::vad().url, &vad_dst)?;
    }
    let pack_was_present = fs::metadata(&pack_dst).is_ok_and(|m| m.is_file() && m.len() > 0);
    if !pack_was_present {
        let msg = tf!(
            "Скачивание {}…",
            "Downloading {}…",
            tw: "正在下載 {}…",
            zh: "正在下载 {}…",
            entry.name
        );
        progress(&msg);
        download_and_unpack(&entry.url, &pack_dst)?;
    }
    progress(t!(
        "Проверка модели…",
        "Verifying model…",
        tw: "正在驗證模型…",
        zh: "正在验证模型…"
    ));
    if let Err(err) = tinyasr::Models::load_file(&pack_dst, &vad_dst) {
        if !pack_was_present {
            let _ = fs::remove_file(&pack_dst);
        }
        return Err(tf!(
            "Проверка модели не пройдена: {}",
            "Model verification failed: {}",
            tw: "模型驗證失敗：{}",
            zh: "模型验证失败：{}",
            err
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};

    #[test]
    fn validate_https_url_accepts_https_and_rejects_others() {
        assert!(validate_https_url("https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/en.tzf.gz").is_ok());
        assert!(validate_https_url("http://example.com/en.tzf.gz").is_err());
        assert!(validate_https_url("https://example.com/bad url.gz").is_err());
        assert!(validate_https_url("").is_err());
    }

    #[test]
    fn gunzip_atomic_decompresses_and_rejects_corrupt_data() {
        let dir = std::env::temp_dir().join(format!("winrust-voice-dl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let gz = dir.join("sample.gz");
        let dst = dir.join("sample.tzf");
        {
            let mut enc = GzEncoder::new(File::create(&gz).unwrap(), Compression::default());
            enc.write_all(b"tinyasr-test-payload").unwrap();
            enc.finish().unwrap();
        }
        gunzip_atomic(&gz, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"tinyasr-test-payload");

        let bad = dir.join("bad.gz");
        fs::write(&bad, b"not-a-gzip-stream").unwrap();
        assert!(gunzip_atomic(&bad, &dir.join("bad.tzf")).is_err());
        assert!(!dir.join("bad.tzf").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
