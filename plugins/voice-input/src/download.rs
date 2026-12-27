use crate::{
    catalog::{self, File, Model},
    providers::Config,
};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    process::Command,
};

fn verify(
    path: &std::path::Path,
    file: File,
    provider: crate::providers::Provider,
) -> Result<(), String> {
    // The pinned upstream Git repository ships a different TinyLID archive than
    // the pinned Hugging Face revision. Both are explicitly pinned and verified.
    let git_lid = file.name == catalog::LID.name
        && matches!(
            provider,
            crate::providers::Provider::Github | crate::providers::Provider::Jsdelivr
        );
    let alternative = git_lid && path.metadata().is_ok_and(|m| m.len() == 3_878_012);
    let input = fs::File::open(path).map_err(|e| e.to_string())?;
    if input.metadata().map_err(|e| e.to_string())?.len() != file.bytes && !alternative {
        return Err(t!("Размер файла не совпадает с каталогом", "File size does not match the catalog", tw: "檔案大小與目錄記載的不符").into());
    }
    let mut reader = io::BufReader::new(input);
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let digest = format!("{:x}", hash.finalize());
    let git_lid_digest =
        alternative && digest == "3c5a84e8ef21c8245f07a9fe1f3ea2c0bf1366b2a2db7ecc26668d491ecf8e79";
    if digest != file.sha256 && !git_lid_digest {
        return Err(t!("Контрольная сумма SHA-256 не совпадает", "SHA-256 checksum does not match", tw: "SHA-256 校驗碼不符").into());
    }
    Ok(())
}

fn curl_error(code: Option<i32>) -> &'static str {
    match code {
        Some(6) => t!("не найден адрес сервера", "server address not found", tw: "找不到伺服器位址"),
        Some(7) => t!("нет соединения", "no connection", tw: "無法連線"),
        Some(22) => t!("ошибка HTTP", "HTTP error", tw: "HTTP 錯誤"),
        Some(28) => t!("истекло время ожидания", "timed out", tw: "連線逾時"),
        Some(35 | 60) => t!("ошибка TLS", "TLS error", tw: "TLS 錯誤"),
        Some(23) => t!("ошибка записи файла", "file write error", tw: "寫入檔案時發生錯誤"),
        _ => t!("ошибка curl", "curl error", tw: "curl 錯誤"),
    }
}

fn install(file: File, config: &Config, progress: &mut impl FnMut(&str)) -> Result<(), String> {
    if catalog::installed(file)? {
        return Ok(());
    }
    let dest = catalog::model_path(file)?;
    let dir = dest.parent().ok_or(t!("Недопустимый путь модели", "Invalid model path", tw: "模型路徑無效"))?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let gz = dest.with_extension("download.tmp");
    let unpack = dest.with_extension("unpack.tmp");
    let marker = dest.with_extension(format!(
        "{}.verified",
        dest.extension().and_then(|s| s.to_str()).unwrap_or("model")
    ));

    let result = (|| {
        let mut errors = Vec::new();
        let mut verified = false;
        for provider in config.order() {
            if provider == crate::providers::Provider::Jsdelivr
                && file.bytes > 20_000_000
                && config.index != 2
            {
                continue;
            }
            let _ = fs::remove_file(&gz);
            progress(&tf!(
                "{} · {} · скачивание…", "{} · {} · downloading…",
                tw: "{} · {} · 下載中…",
                catalog::unpacked_name(file),
                provider.label()
            ));
            let mut cmd = Command::new("curl.exe");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let status = cmd
                .args([
                    "--fail",
                    "--location",
                    "--silent",
                    "--show-error",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--connect-timeout",
                    "10",
                    "--max-time",
                    "120",
                    "--speed-limit",
                    "1024",
                    "--speed-time",
                    "20",
                    "--output",
                ])
                .arg(&gz)
                .arg(config.url(provider, file))
                .status()
                .map_err(|e| tf!("Не удалось запустить curl.exe: {}", "Could not start curl.exe: {}", tw: "無法啟動 curl.exe：{}", e))?;
            let attempt = if status.success() {
                verify(&gz, file, provider)
            } else {
                Err(format!(
                    "{} ({:?})",
                    curl_error(status.code()),
                    status.code()
                ))
            };
            match attempt {
                Ok(()) => {
                    verified = true;
                    break;
                }
                Err(e) => errors.push(format!("{} — {e}", provider.label())),
            }
        }
        if !verified {
            return Err(tf!(
                "Не удалось скачать {}. {}", "Could not download {}. {}",
                tw: "無法下載 {}。{}",
                catalog::unpacked_name(file),
                errors.join("; ")
            ));
        }
        let source = fs::File::open(&gz).map_err(|e| e.to_string())?;
        let mut decoder = GzDecoder::new(source).take(512 * 1024 * 1024 + 1);
        let mut output = fs::File::create(&unpack).map_err(|e| e.to_string())?;
        let n = io::copy(&mut decoder, &mut output).map_err(|e| e.to_string())?;
        if n == 0 || n > 512 * 1024 * 1024 {
            return Err(t!("Недопустимый размер модели", "Invalid model size", tw: "模型大小無效").into());
        }
        output.sync_all().map_err(|e| e.to_string())?;
        drop(output);
        fs::rename(&unpack, &dest).map_err(|e| e.to_string())?;
        fs::write(marker, file.sha256).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = fs::remove_file(gz);
    let _ = fs::remove_file(unpack);
    result
}

pub fn install_model(
    model: &'static Model,
    config: &Config,
    mut progress: impl FnMut(&str),
) -> Result<(), String> {
    install(catalog::VAD, config, &mut progress)?;
    install(catalog::LID, config, &mut progress)?;
    install(model.file, config, &mut progress)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::Provider;

    #[test]
    fn verification_checks_size_and_digest() {
        let path = std::env::temp_dir().join(format!(
            "winrust-voice-verify-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let file = File {
            name: "test.gz",
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        fs::write(&path, b"abc").unwrap();
        let valid = verify(&path, file, Provider::Github).is_ok();
        fs::write(&path, b"abd").unwrap();
        let wrong_digest = verify(&path, file, Provider::Github).is_err();
        fs::write(&path, b"abcd").unwrap();
        let wrong_size = verify(&path, file, Provider::Github).is_err();
        fs::remove_file(path).unwrap();
        assert!(valid && wrong_digest && wrong_size);
    }

    #[test]
    fn curl_timeout_is_explained() {
        assert_eq!(curl_error(Some(28)), t!("истекло время ожидания", "timed out", tw: "連線逾時"));
    }
}
