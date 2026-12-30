//! File-manager switches shared with rust-explorer through `%APPDATA%\rust-explorer\*` markers.
//! Windows' `HideFileExt` is only read by rust-explorer, never changed here.

use super::*;
use std::path::{Path, PathBuf};

const DIR: &str = "rust-explorer";
const EXT_SHOW: &str = "ext-show";
const EXT_HIDE: &str = "ext-hide";
const PERMANENT_DEFAULT_NO: &str = "permanent-delete-default-no";
const SHIFT_SKIP_CONFIRM: &str = "shift-delete-no-confirm";
const DELETE_PERMANENTLY: &str = "delete-permanently";

pub(crate) const DEFAULT_YES: u8 = 0;
pub(crate) const SHIFT_NO_CONFIRM: u8 = 1;
pub(crate) const DELETE_PERM: u8 = 2;

fn marker_dir() -> Option<PathBuf> { std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(DIR)) }

/// Pure: which extension mode the two markers stand for (0 follow Windows, 1 always show, 2 always hide).
pub(crate) fn ext_choice_in(dir: &Path) -> usize {
    match (dir.join(EXT_SHOW).exists(), dir.join(EXT_HIDE).exists()) {
        (true, _) => 1,
        (_, true) => 2,
        _ => 0,
    }
}

fn set_in(dir: &Path, name: &str, on: bool) {
    let f = dir.join(name);
    let _ = if on {
        std::fs::create_dir_all(dir).and_then(|_| std::fs::write(f, "1"))
    } else if f.exists() {
        std::fs::remove_file(f)
    } else {
        Ok(())
    };
}

pub(crate) fn set_ext_choice_in(dir: &Path, i: usize) {
    set_in(dir, EXT_SHOW, i == 1);
    set_in(dir, EXT_HIDE, i == 2);
}

/// Pure: the state of one deletion switch in `dir`, or None for an unknown id.
pub(crate) fn flag_in(dir: &Path, id: u8) -> Option<bool> {
    match id {
        DEFAULT_YES => Some(!dir.join(PERMANENT_DEFAULT_NO).exists()),
        SHIFT_NO_CONFIRM => Some(dir.join(SHIFT_SKIP_CONFIRM).exists()),
        DELETE_PERM => Some(dir.join(DELETE_PERMANENTLY).exists()),
        _ => None,
    }
}

pub(crate) fn toggle_in(dir: &Path, id: u8) {
    let name = match id {
        DEFAULT_YES => PERMANENT_DEFAULT_NO,
        SHIFT_NO_CONFIRM => SHIFT_SKIP_CONFIRM,
        DELETE_PERM => DELETE_PERMANENTLY,
        _ => return,
    };
    let on = flag_in(dir, id).unwrap_or(false);
    // the #4160 marker is inverted: present means "default No"
    set_in(dir, name, if id == DEFAULT_YES { on } else { !on });
}

/// Tells running rust-explorer windows to re-read their options and redraw their labels.
fn broadcast() {
    static SHELL_STATE: [u16; 11] = [
        b'S' as u16, b'h' as u16, b'e' as u16, b'l' as u16, b'l' as u16,
        b'S' as u16, b't' as u16, b'a' as u16, b't' as u16, b'e' as u16, 0,
    ];
    unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, SHELL_STATE.as_ptr() as LPARAM); }
}

pub(crate) fn flag(id: u8) -> Option<bool> { marker_dir().and_then(|d| flag_in(&d, id)) }

pub(crate) fn toggle(id: u8) {
    if let Some(d) = marker_dir() {
        toggle_in(&d, id);
        broadcast();
    }
}

pub(crate) fn extension_choices() -> (Vec<String>, Option<usize>) {
    (vec![
        t!("Как в Windows", "Follow Windows", cs: "Jako ve Windows", es: "Como en Windows", de: "Wie in Windows", fr: "Comme dans Windows", tr: "Windows gibi", tw: "跟隨 Windows", ko: "Windows와 동일", uk: "Як у Windows", ar: "كما في Windows", pl: "Jak w Windows", ja: "Windows に従う", pt: "Como no Windows", zh: "跟随 Windows").into(),
        t!("Всегда показывать", "Always show", cs: "Vždy zobrazit", es: "Mostrar siempre", de: "Immer anzeigen", fr: "Toujours afficher", tr: "Her zaman göster", tw: "一律顯示", ko: "항상 표시", uk: "Завжди показувати", ar: "إظهار دائمًا", pl: "Zawsze pokazuj", ja: "常に表示", pt: "Sempre mostrar", zh: "始终显示").into(),
        t!("Всегда скрывать", "Always hide", cs: "Vždy skrýt", es: "Ocultar siempre", de: "Immer ausblenden", fr: "Toujours masquer", tr: "Her zaman gizle", tw: "一律隱藏", ko: "항상 숨기기", uk: "Завжди приховувати", ar: "إخفاء دائمًا", pl: "Zawsze ukrywaj", ja: "常に非表示", pt: "Sempre ocultar", zh: "始终隐藏").into(),
    ], Some(marker_dir().map_or(0, |d| ext_choice_in(&d))))
}

pub(crate) fn extension_text() -> String {
    let (list, cur) = extension_choices();
    cur.and_then(|i| list.get(i).cloned()).unwrap_or_default()
}

pub(crate) fn choose_extension(i: usize) {
    if i > 2 { return; }
    if let Some(d) = marker_dir() {
        set_ext_choice_in(&d, i);
        broadcast();
    }
}

pub(crate) fn rows() -> Vec<Row> {
    vec![
        Row::Header(t!("Файловый проводник", "File manager", cs: "Správce souborů", es: "Administrador de archivos", de: "Datei-Explorer", fr: "Explorateur de fichiers", tr: "Dosya Gezgini", tw: "檔案總管", ko: "파일 탐색기", uk: "Провідник файлів", ar: "مدير الملفات", pl: "Menedżer plików", ja: "ファイル エクスプローラー", pt: "Gerenciador de arquivos", zh: "文件管理器").into()),
        Row::Cycle(t!("Расширения файлов", "File name extensions", cs: "Přípony souborů", es: "Extensiones de archivo", de: "Dateierweiterungen", fr: "Extensions de fichiers", tr: "Dosya uzantıları", tw: "副檔名", ko: "파일 확장명", uk: "Розширення файлів", ar: "امتدادات الملفات", pl: "Rozszerzenia plików", ja: "ファイル名の拡張子", pt: "Extensões de arquivo", zh: "文件扩展名").into(), extension_text, Op::ExplorerOpt(0)),
        Row::Header(t!("Удаление", "Deletion", cs: "Mazání", es: "Eliminación", de: "Löschen", fr: "Suppression", tr: "Silme", tw: "刪除", ko: "삭제", uk: "Видалення", ar: "الحذف", pl: "Usuwanie", ja: "削除", pt: "Exclusão", zh: "删除").into()),
        Row::Switch(t!("По умолчанию «Да» для Shift+Delete", "Default Shift+Delete to Yes", ar: "تعيين «نعم» كخيار افتراضي لـ Shift+Delete", ja: "Shift+Delete の既定を「はい」にする", pt: "Definir Sim como padrão para Shift+Delete", zh: "Shift+Delete 默认选中“是”", cs: "Výchozí volba Ano pro Shift+Delete", es: "Establecer Sí como predeterminado para Shift+Delete", de: "Shift+Entf standardmäßig auf Ja", fr: "Sélectionner Oui par défaut pour Maj+Suppr", tr: "Shift+Delete için varsayılanı Evet yap", tw: "Shift+Delete 預設選取「是」", ko: "Shift+Delete 기본값을 '예'로 설정", uk: "За замовчуванням «Так» для Shift+Delete", pl: "Domyślnie wybieraj Tak dla Shift+Delete").into(), || flag(DEFAULT_YES), Op::ExplorerFlag(DEFAULT_YES)),
        Row::Switch(t!("Shift+Delete без подтверждения", "Shift+Delete skips confirmation", cs: "Shift+Delete bez potvrzení", es: "Shift+Delete sin confirmación", de: "Shift+Entf ohne Bestätigung", fr: "Maj+Suppr sans confirmation", tr: "Shift+Delete onay sormadan", tw: "Shift+Delete 略過確認", ko: "Shift+Delete 확인 건너뛰기", uk: "Shift+Delete без підтвердження", ar: "Shift+Delete دون تأكيد", pl: "Shift+Delete bez potwierdzenia", ja: "Shift+Delete で確認を省略", pt: "Shift+Delete sem confirmação", zh: "Shift+Delete 跳过确认").into(), || flag(SHIFT_NO_CONFIRM), Op::ExplorerFlag(SHIFT_NO_CONFIRM)),
        Row::Switch(t!("Delete удаляет безвозвратно", "Delete permanently deletes", cs: "Delete trvale smaže", es: "Delete elimina permanentemente", de: "Entf löscht endgültig", fr: "Suppr supprime définitivement", tr: "Delete kalıcı olarak siler", tw: "Delete 永久刪除", ko: "Delete 영구 삭제", uk: "Delete видаляє назавжди", ar: "Delete يحذف نهائيًا", pl: "Delete usuwa trwale", ja: "Delete で完全に削除", pt: "Delete exclui permanentemente", zh: "Delete 永久删除").into(), || flag(DELETE_PERM), Op::ExplorerFlag(DELETE_PERM)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_mode_markers_round_trip_and_override_each_other() {
        let dir = std::env::temp_dir().join(format!("wr_ext_mode_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(ext_choice_in(&dir), 0); // absent = follow Windows
        for (i, markers) in [(1, (true, false)), (2, (false, true)), (0, (false, false))] {
            set_ext_choice_in(&dir, i);
            assert_eq!(ext_choice_in(&dir), i);
            assert_eq!((dir.join(EXT_SHOW).exists(), dir.join(EXT_HIDE).exists()), markers);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_switches_default_safe_and_sync_with_the_desktop_menu_marker() {
        let dir = std::env::temp_dir().join(format!("wr_explorer_del_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(flag_in(&dir, DEFAULT_YES), Some(true)); // #4160 default
        assert_eq!(flag_in(&dir, SHIFT_NO_CONFIRM), Some(false));
        assert_eq!(flag_in(&dir, DELETE_PERM), Some(false));
        assert_eq!(flag_in(&dir, 99), None);
        toggle_in(&dir, DEFAULT_YES);
        assert_eq!(flag_in(&dir, DEFAULT_YES), Some(false));
        assert!(dir.join(PERMANENT_DEFAULT_NO).exists());
        toggle_in(&dir, SHIFT_NO_CONFIRM);
        toggle_in(&dir, DELETE_PERM);
        assert_eq!(flag_in(&dir, SHIFT_NO_CONFIRM), Some(true));
        assert_eq!(flag_in(&dir, DELETE_PERM), Some(true));
        toggle_in(&dir, DEFAULT_YES);
        toggle_in(&dir, SHIFT_NO_CONFIRM);
        toggle_in(&dir, DELETE_PERM);
        assert_eq!(flag_in(&dir, DEFAULT_YES), Some(true));
        assert!(!dir.join(PERMANENT_DEFAULT_NO).exists());
        assert_eq!(flag_in(&dir, SHIFT_NO_CONFIRM), Some(false));
        assert_eq!(flag_in(&dir, DELETE_PERM), Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rows_offer_extension_choice_and_all_three_deletion_switches() {
        let r = rows();
        assert!(r.iter().any(|row| matches!(row, Row::Cycle(_, _, Op::ExplorerOpt(0)))));
        for id in [DEFAULT_YES, SHIFT_NO_CONFIRM, DELETE_PERM] {
            assert!(r.iter().any(|row| matches!(row, Row::Switch(_, _, Op::ExplorerFlag(x)) if *x == id)));
        }
        assert_eq!(extension_choices().0.len(), 3);
    }
}
