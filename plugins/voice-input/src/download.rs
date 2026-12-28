use crate::{catalog::{self, File, Model}, providers::Config};
use std::{fs, io::{self, Read}, path::{Path, PathBuf}, process::Command, time::{SystemTime, UNIX_EPOCH}};

fn unique_stage(parent: &Path) -> Result<PathBuf, String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let path = parent.join(format!(".stage-{}-{stamp}", std::process::id()));
    fs::create_dir(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn extract(archive: &Path, output: &Path, file: File) -> Result<(), String> {
    if !catalog::check_file(archive, file.bytes, Some(file.sha256)) {
        return Err(t!("Контрольная сумма SHA-256 не совпадает", "SHA-256 checksum does not match", tw: "SHA-256 校驗碼不符").into());
    }
    let input = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(input).map_err(|e| e.to_string())?;
    let prefix = format!("{}/", file.name);
    let mut seen = std::collections::HashSet::new();
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?;
        if !name.starts_with(&prefix) || name.contains('\\') || entry.enclosed_name().is_none() {
            return Err(t!("Недопустимый или повреждённый архив", "Invalid or damaged archive", tw: "封存檔無效或已損毀").into());
        }
        if entry.is_dir() { continue; }
        let relative = &name[prefix.len()..];
        if !seen.insert(relative.to_owned()) || !file.members.iter().any(|m| m.path == relative) {
            return Err(t!("Недопустимый или повреждённый архив", "Invalid or damaged archive", tw: "封存檔無效或已損毀").into());
        }
    }
    if seen.len() != file.members.len() { return Err(t!("Недопустимый или повреждённый архив", "Invalid or damaged archive", tw: "封存檔無效或已損毀").into()); }
    fs::create_dir(output).map_err(|e| e.to_string())?;
    for member in file.members {
        let name = format!("{prefix}{}", member.path);
        let entry = zip.by_name(&name).map_err(|e| e.to_string())?;
        if entry.size() != member.bytes { return Err(t!("Недопустимый или повреждённый архив", "Invalid or damaged archive", tw: "封存檔無效或已損毀").into()); }
        let dest = output.join(member.path);
        if let Some(parent) = dest.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut target = fs::OpenOptions::new().write(true).create_new(true).open(&dest).map_err(|e| e.to_string())?;
        let n = io::copy(&mut entry.take(member.bytes + 1), &mut target).map_err(|e| e.to_string())?;
        drop(target);
        if n != member.bytes || !catalog::check_file(&dest, member.bytes, Some(member.sha256)) {
            return Err(t!("Недопустимый или повреждённый архив", "Invalid or damaged archive", tw: "封存檔無效或已損毀").into());
        }
    }
    fs::write(output.join(".verified"), file.sha256).map_err(|e| e.to_string())
}

fn install(file: File, config: &Config, progress: &mut impl FnMut(&str)) -> Result<(), String> {
    if catalog::installed(file)? { return Ok(()); }
    let dest = catalog::package_path(file)?;
    let parent = dest.parent().ok_or(t!("Недопустимый путь к пакету", "Invalid package path", tw: "套件路徑無效"))?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let stage = unique_stage(parent)?;
    let result = (|| {
        let archive = stage.join("download.zip");
        let mut errors = Vec::new();
        let mut downloaded = false;
        for provider in config.order() {
            let Some(url) = config.url(provider, file) else { continue };
            let _ = fs::remove_file(&archive);
            progress(&tf!("{} · {} · скачивание…", "{} · {} · downloading…", tw: "{} · {} · 下載中…", file.name, provider.label()));
            let mut cmd = Command::new(winrust_common::launch::system_program("curl.exe"));
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let status = cmd.args(["-q", "--fail", "--location", "--silent", "--show-error", "--proto", "=https",
                "--proto-redir", "=https", "--connect-timeout", "10", "--max-time", "180", "--speed-limit", "1024",
                "--speed-time", "30", "--max-filesize", &file.bytes.to_string(), "--output"])
                .arg(&archive).arg(url).status().map_err(|e| e.to_string())?;
            if status.success() && catalog::check_file(&archive, file.bytes, Some(file.sha256)) {
                downloaded = true;
                break;
            }
            errors.push(format!("{} ({:?})", provider.label(), status.code()));
        }
        if !downloaded {
            return Err(tf!("Не удалось скачать {}. {}", "Could not download {}. {}", tw: "無法下載 {}。{}", file.name, errors.join(", ")));
        }
        let payload = stage.join("payload");
        extract(&archive, &payload, file)?;
        // Preserve an incomplete installation for inspection instead of deleting it.
        if fs::symlink_metadata(&dest).is_ok() {
            fs::rename(&dest, stage.with_extension("previous")).map_err(|e| e.to_string())?;
        }
        fs::rename(payload, &dest).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_dir_all(&stage);
    result
}

pub fn install_model(model: &'static Model, config: &Config, mut progress: impl FnMut(&str)) -> Result<(), String> {
    install(catalog::RUNTIME, config, &mut progress)?;
    install(model.file, config, &mut progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires official archives and an empty test root"]
    fn extract_official_archives() {
        let archives = PathBuf::from(std::env::var("VOICE_INPUT_TEST_ARCHIVES").expect("set VOICE_INPUT_TEST_ARCHIVES"));
        let root = PathBuf::from(std::env::var("VOICE_INPUT_TEST_ROOT").expect("set VOICE_INPUT_TEST_ROOT"));
        let packages = root.join("packages");
        fs::create_dir_all(&packages).unwrap();
        for file in catalog::MODELS.iter().map(|m| m.file).chain([catalog::RUNTIME]) {
            let dest = packages.join(file.name);
            extract(&archives.join(format!("{}.zip", file.name)), &dest, file).unwrap();
            assert!(catalog::installed_at(&dest, file, true));
        }
    }

    #[test]
    fn rejects_wrong_archive_before_extraction() {
        let dir = unique_stage(&std::env::temp_dir()).unwrap();
        let archive = dir.join("bad.zip");
        fs::write(&archive, b"not a zip").unwrap();
        assert!(extract(&archive, &dir.join("out"), catalog::RUNTIME).is_err());
        assert!(!dir.join("out").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
