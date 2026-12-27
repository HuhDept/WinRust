//! Menus of Start's Windows 10 layout: a tile's sizes, "More", the power button's and the account's.

use super::*;

pub(super) const SIZE_ID: usize = 20;
pub(super) const TO_BAR: i32 = 6;

pub(super) unsafe fn append_resize(m: HMENU, item: &crate::start_pins::StartItem) {
    let sizes = CreatePopupMenu();
    append_sizes(sizes, item);
    AppendMenuW(m, MF_POPUP, sizes as usize, wide(t!("Изменить размер", "Resize", ar: "تغيير الحجم", ja: "サイズ変更", pt: "Redimensionar", zh: "调整大小", cs: "Změnit velikost", es: "Cambiar el tamaño", de: "Größe ändern", fr: "Redimensionner", tr: "Yeniden boyutlandır", tw: "調整大小", ko: "크기 조정", uk: "Змінити розмір", pl: "Zmień rozmiar")).as_ptr());
}

/// "More", with the taskbar pin already in it.
pub(super) unsafe fn append_more(m: HMENU) -> HMENU {
    let more = CreatePopupMenu();
    AppendMenuW(more, MF_STRING, TO_BAR as usize, wide(t!("Закрепить на панели", "Pin to the bar", ar: "تثبيت على الشريط", ja: "バーに固定する", pt: "Fixar na barra", zh: "固定到任务栏", es: "Anclar a la barra", de: "An Leiste anheften", fr: "Épingler à la barre", tr: "Çubuğa sabitle", tw: "釘選到工作列", uk: "Закріпити на панелі", pl: "Przypnij do paska")).as_ptr());
    AppendMenuW(m, MF_POPUP, more as usize, wide(t!("Дополнительно", "More", ar: "المزيد", ja: "その他", pt: "Mais", zh: "更多", cs: "Více", es: "Más", de: "Mehr", fr: "Plus", tr: "Diğer", tw: "更多", ko: "자세히", uk: "Додатково", pl: "Więcej")).as_ptr());
    more
}

pub(super) unsafe fn pin_to_bar(path: &str) {
    match path.strip_prefix(r"shell:AppsFolder\") {
        Some(id) => crate::pin_store_app(id),
        None => crate::pin_exe(path, ""),
    }
    crate::refresh_buttons();
}

unsafe fn append_sizes(m: HMENU, item: &crate::start_pins::StartItem) {
    for (i, s) in TileSize::ALL.into_iter().enumerate() {
        AppendMenuW(m, if s == size_of_tile(item) { MF_CHECKED } else { MF_STRING }, SIZE_ID + i, wide(s.label()).as_ptr());
    }
}

pub(super) fn pick_size(item: &crate::start_pins::StartItem, cmd: i32) {
    if let Some(&s) = TileSize::ALL.get((cmd as usize).wrapping_sub(SIZE_ID)) {
        set_tile_size(tile_key(item), s);
        clamp_start_scroll(size(Kind::Start).0);
    }
}

/// Right-click menu of a group's tile: its sizes.
pub(in crate::fly) unsafe fn group_tile_menu(hw: HWND, item: &crate::start_pins::StartItem, x: i32, y: i32) {
    let m = CreatePopupMenu();
    append_sizes(m, item);
    let mut pt = POINT { x, y };
    ClientToScreen(hw, &mut pt);
    i18n::style::menus();
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hw, null());
    DestroyMenu(m);
    pick_size(item, cmd);
}

/// The power button of the Windows 10 rail (at `rc`): what it can do, over it.
pub(in crate::fly) unsafe fn rail_power_menu(hw: HWND, rc: RECT) {
    let m = CreatePopupMenu();
    for p in power_order() {
        AppendMenuW(m, MF_STRING, p as usize + 1, wide(power_face(p).1).as_ptr());
    }
    let mut pt = POINT { x: rc.left, y: rc.top };
    ClientToScreen(hw, &mut pt);
    i18n::style::menus();
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hw, null());
    DestroyMenu(m);
    if cmd > 0 {
        run_act(Act::Power((cmd - 1) as u8), rc, 0);
    }
}

/// The account in the rail (at `rc`): its settings, lock and sign out.
pub(in crate::fly) unsafe fn rail_user_menu(hw: HWND, rc: RECT) {
    let m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, 1, wide(t!("Изменить параметры учётной записи", "Change account settings", ar: "تغيير إعدادات الحساب", ja: "アカウント設定の変更", pt: "Alterar configurações da conta", zh: "更改帐户设置", cs: "Změnit nastavení účtu", es: "Cambiar la configuración de la cuenta", de: "Kontoeinstellungen ändern", fr: "Modifier les paramètres du compte", tr: "Hesap ayarlarını değiştir", tw: "變更帳戶設定", ko: "계정 설정 변경", uk: "Змінити параметри облікового запису", pl: "Zmień ustawienia konta")).as_ptr());
    for p in [0, 5u8] {
        AppendMenuW(m, MF_STRING, p as usize + 2, wide(power_face(p).1).as_ptr());
    }
    let mut pt = POINT { x: rc.left, y: rc.top };
    ClientToScreen(hw, &mut pt);
    i18n::style::menus();
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hw, null());
    DestroyMenu(m);
    match cmd {
        1 => run_act(Act::Settings("ms-settings:yourinfo"), rc, 0),
        2.. => run_act(Act::Power((cmd - 2) as u8), rc, 0),
        _ => {}
    }
}
