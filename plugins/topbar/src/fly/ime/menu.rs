//! Standard editing commands for the owner-drawn Start search field.
use super::*;
use super::EditCommand::{Copy, Cut, Delete, Paste, Redo, SelectAll, Undo};

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// Keep Start open while Windows tracks the menu in its modal loop.
pub(in crate::fly) fn active() -> bool { ACTIVE.get() }

fn label(command: EditCommand) -> (&'static str, &'static str) {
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

/// Mouse positions are in client pixels. A keyboard invocation opens by the caret.
pub(in crate::fly) unsafe fn show(hw: HWND, at: Option<POINT>) {
    if hw.is_null() || FLY.get() != Some(Kind::Start) || FH.get() != hw || active() || composing() { return }
    let mut pt = at.unwrap_or_else(|| {
        if let Some((x, _, bottom)) = ANCHOR.get() {
            POINT { x, y: bottom }
        } else {
            let mut r = RECT::default();
            GetClientRect(hw, &mut r);
            POINT { x: r.right / 2, y: r.bottom / 2 }
        }
    });
    if ClientToScreen(hw, &mut pt) == 0 { return }
    let menu = CreatePopupMenu();
    if menu.is_null() { return }
    let items = [Some(Undo), Some(Redo), None, Some(Cut), Some(Copy), Some(Paste), Some(Delete), None, Some(SelectAll)];
    for (i, item) in items.iter().copied().enumerate() {
        if let Some(cmd) = item {
            let (title, shortcut) = label(cmd);
            let flags = MF_STRING | if can_execute(cmd) { MF_ENABLED } else { MF_GRAYED };
            AppendMenuW(menu, flags, i + 1, wide(&format!("{title}\t{shortcut}")).as_ptr());
        } else {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        }
    }
    let before = GetForegroundWindow();
    ACTIVE.set(true);
    UpdateWindow(hw);
    i18n::style::menus();
    let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, 0, hw, null());
    ACTIVE.set(false);
    DestroyMenu(menu);
    if FLY.get() != Some(Kind::Start) || FH.get() != hw { return }
    // The modal menu may have consumed the only notification that another program took focus.
    let after = GetForegroundWindow();
    if after != before && after != hw {
        crate::fly::wnd::on_external_foreground();
    } else if id > 0 && let Some(&Some(cmd)) = items.get(id as usize - 1) {
        run_edit_command(hw, cmd);
    }
}
