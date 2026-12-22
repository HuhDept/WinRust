//! Decide file-name conflicts before submitting the batch. Windows still confirms replacements and late conflicts.
use super::*;

pub(super) fn local(from: &[PathBuf], to: &Path) -> std::io::Result<Option<Vec<bool>>> {
    let regular = |m: &fs::Metadata| m.is_file() && m.file_attributes() & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT == 0;
    let mut taken = Vec::with_capacity(from.len());
    for p in from {
        let Some(name) = p.file_name() else { return Ok(None) };
        if !p.is_absolute() || !regular(&fs::symlink_metadata(p)?) { return Ok(None); } // e.g. a folder merge is the Shell's decision
        let dst = to.join(name);
        taken.push(match fs::symlink_metadata(&dst) {
            Ok(m) if regular(&m) && !jobs::is_itself(p, &dst) => true,
            Ok(_) => return Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(e),
        });
    }
    Ok(Some(taken))
}

/// Return the indexes to copy in source order. None aborts the whole batch, not just the current file.
pub(super) fn select(taken: &[bool], mut ask: impl FnMut(usize) -> Result<Option<(bool, bool)>, String>) -> Result<Option<Vec<usize>>, String> {
    let mut all = None;
    let mut keep = Vec::new();
    for (i, &clash) in taken.iter().enumerate() {
        if clash && !match all {
            Some(copy) => copy,
            None => {
                let Some((copy, remaining)) = ask(i)? else { return Ok(None) };
                if remaining { all = Some(copy); }
                copy
            }
        } { continue; }
        keep.push(i);
    }
    Ok(Some(keep))
}

pub(super) fn ask(h: HWND, source: &Path, target: &Path) -> Result<Option<(bool, bool)>, String> {
    let labels = [
        t!("Пропустить", "Skip", ja: "スキップ", pt: "Ignorar", zh: "跳过", cs: "Přeskočit", es: "Omitir", de: "Überspringen", fr: "Ignorer", tr: "Atla", tw: "略過", ko: "건너뛰기", uk: "Пропустити"),
        t!("Заменить (Windows может запросить подтверждение)", "Replace (Windows may ask again)", ja: "置き換える（Windows が再確認する場合があります）", pt: "Substituir (o Windows pode pedir confirmação)", zh: "替换（Windows 可能会再次确认）", cs: "Nahradit (Windows může požádat o potvrzení)", es: "Reemplazar (Windows puede volver a preguntar)", de: "Ersetzen (Windows fragt möglicherweise erneut)", fr: "Remplacer (Windows peut redemander confirmation)", tr: "Değiştir (Windows yeniden sorabilir)", tw: "取代（Windows 可能會再次確認）", ko: "바꾸기(Windows에서 다시 물을 수 있음)", uk: "Замінити (Windows може запитати ще раз)"),
    ];
    let verify = t!("Применить ко всем оставшимся конфликтам", "Apply to all remaining conflicts", ja: "残りの競合すべてに適用", pt: "Aplicar a todos os conflitos restantes", zh: "应用于所有剩余冲突", cs: "Použít pro všechny zbývající konflikty", es: "Aplicar a todos los conflictos restantes", de: "Auf alle verbleibenden Konflikte anwenden", fr: "Appliquer à tous les conflits restants", tr: "Kalan tüm çakışmalara uygula", tw: "套用至所有剩餘衝突", ko: "남은 모든 충돌에 적용", uk: "Застосувати до всіх решти конфліктів");
    let title = t!("Файл уже существует", "File already exists", ja: "ファイルは既に存在します", pt: "O arquivo já existe", zh: "文件已存在", cs: "Soubor již existuje", es: "El archivo ya existe", de: "Datei ist bereits vorhanden", fr: "Le fichier existe déjà", tr: "Dosya zaten var", tw: "檔案已存在", ko: "파일이 이미 있습니다", uk: "Файл уже існує");
    let info = format!("{}\n→ {}", source.display(), target.display());
    let (id, all) = task_dialog::choose(h, "WinRust Explorer", title, &info, &labels, Some(verify), None)?;
    Ok((id - task_dialog::FIRST_ID).try_into().ok().and_then(|i: usize| [false, true].get(i).copied()).map(|copy| (copy, all)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_every_decision_before_copying_any_file() {
        let taken = [false, true, true, false, true];
        for (choice, expected) in [(false, vec![0, 3]), (true, vec![0, 1, 2, 3, 4])] {
            assert_eq!(select(&taken, |i| { assert_eq!(i, 1); Ok(Some((choice, true))) }).unwrap(), Some(expected));
        }
        assert_eq!(select(&taken, |i| Ok(Some((i == 2, false)))).unwrap(), Some(vec![0, 2, 3]));
        assert_eq!(select(&taken, |i| Ok((i != 4).then_some((true, false)))).unwrap(), None);
    }
}