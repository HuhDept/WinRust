//! Use the installed 7-Zip GUI for archives that may need a password. Its
//! password dialog handles retries without putting credentials on a command line.
use super::Progress;
use std::{fs, path::{Path, PathBuf}, process::Command, time::Duration};
use std::os::windows::{fs::MetadataExt, process::CommandExt};
use winrust_common::t;

fn gui() -> Option<PathBuf> {
    let standard = ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"].into_iter()
        .filter_map(std::env::var_os).map(|p| PathBuf::from(p).join("7-Zip/7zG.exe"));
    let path = std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .filter(|p| p.is_absolute()).map(|p| p.join("7zG.exe"));
    standard.chain(path).find(|p| p.is_file())
}

fn supported(archive: &Path) -> bool {
    let ext = archive.extension().and_then(|e| e.to_str()).unwrap_or_default();
    ext.eq_ignore_ascii_case("7z") || ext.eq_ignore_ascii_case("rar")
        || (ext.eq_ignore_ascii_case("zip") && crate::zipx::encrypted(archive))
}

/// Mark files from the downloaded archive, without following reparse points.
fn mark_files(dir: &Path, mark: &str) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
        if meta.file_attributes() & 0x400 != 0 { continue; }
        if meta.is_dir() {
            mark_files(&entry.path(), mark);
        } else if meta.is_file() {
            let time = meta.modified().ok();
            crate::zipx::mark::put(&entry.path(), mark);
            if let Some(time) = time { crate::zipx::set_mtime(&entry.path(), time); }
        }
    }
}

/// None means the GUI is unavailable, so the caller can use the built-in reader.
pub(super) fn extract(archive: &Path, out: &Path, p: &Progress) -> Option<Result<(), String>> {
    if !supported(archive) { return None; }
    let gui = gui()?;
    // The destination was chosen as a new folder. Claim it before launching.
    if let Err(e) = fs::create_dir(out) { return Some(Err(e.to_string())); }
    let result = run(&gui, archive, out, None, p);
    if let Some(mark) = crate::zipx::mark::of(archive) { mark_files(out, &mark); }
    Some(result)
}

fn run(gui: &Path, archive: &Path, out: &Path, names: Option<&[String]>, p: &Progress) -> Result<(), String> {
    let mut output = std::ffi::OsString::from("-o");
    output.push(out);
    let mut command = Command::new(gui);
    command.creation_flags(0x08000000).arg("x").arg(output);
    if names.is_some() { command.arg("-spd"); }
    command.arg("--").arg(archive);
    if let Some(names) = names { command.args(names); }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let status = loop {
        if p.cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            break Err("cancelled".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => { let _ = child.kill(); let _ = child.wait(); break Err(e.to_string()); }
        }
    };
    status.and_then(|s| if s.success() { Ok(()) } else {
        Err(format!("7-Zip: {} ({})", t!("Не удалось распаковать архив", "Could not extract the archive",
            ar: "تعذر استخراج الأرشيف", ja: "アーカイブを展開できませんでした", pt: "Não foi possível extrair o arquivo",
            zh: "无法解压缩档案", es: "No se pudo extraer el archivo", de: "Archiv konnte nicht entpackt werden",
            fr: "Impossible d’extraire l’archive", tr: "Arşiv çıkarılamadı", tw: "無法解壓縮封存檔",
            uk: "Не вдалося розпакувати архів", pl: "Nie udało się rozpakować archiwum"), s.code().unwrap_or(-1)))
    })
}

/// Extract browsed ZIP entries with the GUI too, then remove the path above each selection.
pub(super) fn extract_selected(archive: &Path, out: &Path, names: &[String], p: &Progress) -> Option<Result<(), String>> {
    if !supported(archive) { return None; }
    let gui = gui()?;
    Some((|| {
        if let Some(parent) = out.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        fs::create_dir(out).map_err(|e| e.to_string())?;
        let stage = out.join(".winrust-unpack");
        if let Err(e) = fs::create_dir(&stage) {
            let _ = fs::remove_dir(out);
            return Err(e.to_string());
        }
        let result = (|| {
            run(&gui, archive, &stage, Some(names), p)?;
            if let Some(mark) = crate::zipx::mark::of(archive) { mark_files(&stage, &mark); }
            move_selected(&stage, out, names)?;
            fs::remove_dir_all(&stage).map_err(|e| e.to_string())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage);
            let _ = fs::remove_dir(out);
        }
        result
    })())
}

fn move_selected(stage: &Path, out: &Path, names: &[String]) -> Result<(), String> {
    for name in names {
        let source = crate::zipx::safe_path(stage, name)?.ok_or("empty archive name")?;
        // Refuse to traverse links created by an archive.
        let mut current = stage.to_path_buf();
        for part in source.strip_prefix(stage).map_err(|e| e.to_string())?.components() {
            current.push(part);
            if fs::symlink_metadata(&current).map_err(|e| e.to_string())?.file_attributes() & 0x400 != 0 {
                return Err("archive contains a reparse point".into());
            }
        }
        let basename = source.file_name().ok_or("empty archive name")?.to_string_lossy();
        let target = crate::zipx::safe_path(out, &basename)?.ok_or("empty archive name")?;
        fs::rename(&source, crate::zipx::unused(target)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_supported_extensions_are_sent_to_the_gui() {
        assert!(supported(Path::new("a.7Z")));
        assert!(supported(Path::new("a.RAR")));
        assert!(!supported(Path::new("a.tar.gz")));
        assert!(!supported(Path::new("a.zip")));
    }

    #[test]
    fn selected_entries_are_moved_to_the_output_root() {
        let out = std::env::temp_dir().join(format!("winrust-selected-{}", std::process::id()));
        fs::create_dir(&out).unwrap();
        let stage = out.join("stage");
        fs::create_dir_all(stage.join("parent/folder")).unwrap();
        fs::write(stage.join("parent/file.txt"), "file").unwrap();
        fs::write(stage.join("parent/folder/child.txt"), "child").unwrap();
        move_selected(&stage, &out, &["parent/file.txt".into(), "parent/folder".into()]).unwrap();
        assert_eq!(fs::read(out.join("file.txt")).unwrap(), b"file");
        assert_eq!(fs::read(out.join("folder/child.txt")).unwrap(), b"child");
        assert!(move_selected(&stage, &out, &["../outside".into()]).is_err());
        fs::remove_dir_all(out).unwrap();
    }
}
