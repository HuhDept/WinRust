//! Editing commands shared by single-line fields that draw their own text.
use windows_sys::Win32::{Foundation::{HWND, POINT}, Graphics::Gdi::{ClientToScreen, UpdateWindow}, UI::WindowsAndMessaging::*};
use std::ptr::null;
use crate::t;
use Command::{Cut, Delete, Paste, Redo, SelectAll, Undo};

#[derive(Clone, Copy)]
pub enum Command {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
}

impl Command {
    pub fn from_character(c: u32) -> Option<Self> {
        match c {
            1 => Some(Self::SelectAll), // Ctrl+A
            3 => Some(Self::Copy),
            22 => Some(Self::Paste),
            24 => Some(Self::Cut),
            _ => None,
        }
    }
}

fn label(command: Command) -> (&'static str, &'static str) {
    use Command::Copy;
    match command {
        Undo => (t!("Отменить", "Undo", ar: "تراجع", ja: "元に戻す", pt: "Desfazer", zh: "撤销", tw: "復原", es: "Deshacer", de: "Rückgängig", fr: "Annuler", tr: "Geri al", ko: "실행 취소", uk: "Скасувати", cs: "Zpět", pl: "Cofnij"), "Ctrl+Z"),
        Redo => (t!("Повторить", "Redo", ar: "إعادة", ja: "やり直す", pt: "Refazer", zh: "重做", tw: "重做", es: "Rehacer", de: "Wiederholen", fr: "Rétablir", tr: "Yinele", ko: "다시 실행", uk: "Повторити", cs: "Znovu", pl: "Ponów"), "Ctrl+Y"),
        Cut => (t!("Вырезать", "Cut", ar: "قص", ja: "切り取り", pt: "Recortar", zh: "剪切", tw: "剪下", es: "Cortar", de: "Ausschneiden", fr: "Couper", tr: "Kes", ko: "잘라내기", uk: "Вирізати", cs: "Vyjmout", pl: "Wytnij"), "Ctrl+X"),
        Copy => (t!("Копировать", "Copy", ar: "نسخ", ja: "コピー", pt: "Copiar", zh: "复制", tw: "複製", es: "Copiar", de: "Kopieren", fr: "Copier", tr: "Kopyala", ko: "복사", uk: "Копіювати", cs: "Kopírovat", pl: "Kopiuj"), "Ctrl+C"),
        Paste => (t!("Вставить", "Paste", ar: "لصق", ja: "貼り付け", pt: "Colar", zh: "粘贴", tw: "貼上", es: "Pegar", de: "Einfügen", fr: "Coller", tr: "Yapıştır", ko: "붙여넣기", uk: "Вставити", cs: "Vložit", pl: "Wklej"), "Ctrl+V"),
        Delete => (t!("Удалить", "Delete", ar: "حذف", ja: "削除", pt: "Excluir", zh: "删除", tw: "刪除", es: "Eliminar", de: "Löschen", fr: "Supprimer", tr: "Sil", ko: "삭제", uk: "Видалити", cs: "Odstranit", pl: "Usuń"), "Del"),
        SelectAll => (t!("Выделить всё", "Select all", ar: "تحديد الكل", ja: "すべて選択", pt: "Selecionar tudo", zh: "全选", tw: "全選", es: "Seleccionar todo", de: "Alles auswählen", fr: "Tout sélectionner", tr: "Tümünü seç", ko: "모두 선택", uk: "Виділити все", cs: "Vybrat vše", pl: "Zaznacz wszystko"), "Ctrl+A"),
    }
}

/// Opens the text menu in client coordinates. The caller verifies the field is still active
/// before applying the returned command, since tracking the popup pumps window messages.
///
/// # Safety
/// The caller must own the live window.
pub unsafe fn popup(hw: HWND, mut pt: POINT, enabled: impl Fn(Command) -> bool) -> Option<Command> {
    unsafe {
        if ClientToScreen(hw, &mut pt) == 0 { return None }
        let menu = CreatePopupMenu();
        if menu.is_null() { return None }
        let items = [Some(Undo), Some(Redo), None, Some(Cut), Some(Command::Copy), Some(Paste), Some(Delete), None, Some(SelectAll)];
        for (i, item) in items.iter().copied().enumerate() {
            if let Some(cmd) = item {
                let (title, shortcut) = label(cmd);
                let flags = MF_STRING | if enabled(cmd) { MF_ENABLED } else { MF_GRAYED };
                AppendMenuW(menu, flags, i + 1, format!("{title}\t{shortcut}\0").encode_utf16().collect::<Vec<_>>().as_ptr());
            } else {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
        }
        UpdateWindow(hw);
        crate::style::menus();
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, 0, hw, null());
        DestroyMenu(menu);
        items.get((id as usize).checked_sub(1)?).copied().flatten()
    }
}
