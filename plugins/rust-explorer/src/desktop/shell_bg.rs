//! Native Windows background context menu integration for the desktop and real folders.
//! Supplies the desktop View / Sort by / Refresh / Paste entries that `SHELLDLL_DefView` normally adds.
use crate::*;
use super::{desktop_scale, icons_hidden, set_desktop_scale, set_icons_hidden};

pub(super) fn should_reload_after_shell(desktop: bool, mutates: bool) -> bool { !desktop || mutates }

pub(super) fn new_fence_label() -> &'static str {
    t!("Новый фенс", "New fence", id: "Fence baru", ja: "フェンスを新規作成", pt: "Nova cerca", zh: "新建收纳格", es: "Nueva valla", de: "Neuer Fence", fr: "Nouvelle fence", tr: "Yeni çit", tw: "新建收納格", ko: "새 펜스", uk: "Новий фенс", pl: "Nowa zagroda")
}

/// Builds the desktop View / Sort by / Refresh / Paste items prepended to the native Windows desktop menu.
fn desktop_top_entries() -> Vec<sh::ShellEntry> {
    use sh::ShellEntry::{Item, Sep, Submenu};
    let scale = desktop_scale();
    let view_items = vec![
        Item { id: MENU_DESK_ICON_LARGE, text: viewmode::large_label().into(), checked: scale == 125 },
        Item { id: MENU_DESK_ICON_MED, text: viewmode::medium_label().into(), checked: scale == 100 },
        Item { id: MENU_DESK_ICON_SMALL, text: viewmode::small_label().into(), checked: scale == 75 },
        Sep,
        Item { id: MENU_DESK_ARRANGE, text: t!("Выровнять значки", "Arrange icons", id: "Susun ikon", ar: "ترتيب الرموز", ja: "アイコンの整列", pt: "Alinhar ícones", zh: "排列图标", es: "Organizar íconos", de: "Symbole anordnen", fr: "Organiser les icônes", tr: "Simgeleri düzenle", tw: "排列圖示", uk: "Упорядкувати значки", pl: "Rozmieść ikony").into(), checked: false },
        Item { id: MENU_DESK_AUTOSORT, text: t!("Динамическая автосортировка", "Dynamic auto-sort", id: "Urut otomatis dinamis", de: "Dynamische automatische Sortierung", es: "Orden automático dinámico", zh: "动态自动排序", tw: "動態自動排序", pl: "Dynamiczne sortowanie automatyczne").into(), checked: desk::autosort::enabled() },
        Item { id: MENU_DESK_TOGGLE_ICONS, text: t!("Показать значки рабочего стола", "Show desktop icons", id: "Tampilkan ikon desktop", ar: "إظهار رموز سطح المكتب", ja: "デスクトップ アイコンを表示", pt: "Mostrar ícones da área de trabalho", zh: "显示桌面图标", es: "Mostrar íconos del escritorio", de: "Desktopsymbole anzeigen", fr: "Afficher les icônes du bureau", tr: "Masaüstü simgelerini göster", tw: "顯示桌面圖示", uk: "Показувати значки робочого стола", pl: "Pokaż ikony pulpitu").into(), checked: !icons_hidden() },
    ];
    let sort_items = vec![
        Item { id: MENU_DESK_SORT_NAME, text: t!("Имя", "Name", id: "Nama", ar: "الاسم", ja: "名前", pt: "Nome", zh: "名称", es: "Nombre", de: "Name", fr: "Nom", tr: "Ad", tw: "名稱", uk: "Ім’я", pl: "Nazwa").into(), checked: false },
        Item { id: MENU_DESK_SORT_SIZE, text: t!("Размер", "Size", id: "Ukuran", ar: "الحجم", ja: "サイズ", pt: "Tamanho", zh: "大小", es: "Tamaño", de: "Größe", fr: "Taille", tr: "Boyut", tw: "大小", uk: "Розмір", pl: "Rozmiar").into(), checked: false },
        Item { id: MENU_DESK_SORT_TYPE, text: t!("Тип элемента", "Item type", id: "Jenis item", ar: "نوع العنصر", ja: "項目の種類", pt: "Tipo de item", zh: "项目类型", es: "Tipo de elemento", de: "Elementtyp", fr: "Type d’élément", tr: "Öğe türü", tw: "項目類型", uk: "Тип елемента", pl: "Typ elementu").into(), checked: false },
        Item { id: MENU_DESK_SORT_DATE, text: t!("Дата изменения", "Date modified", id: "Tanggal diubah", ar: "تاريخ التعديل", ja: "更新日時", pt: "Data de modificação", zh: "修改日期", es: "Fecha de modificación", de: "Änderungsdatum", fr: "Date de modification", tr: "Değiştirilme tarihi", tw: "修改日期", uk: "Дата зміни", pl: "Data modyfikacji").into(), checked: false },
    ];
    let mut entries = vec![
        Submenu { text: t!("Вид", "View", id: "Tampilan", ar: "عرض", ja: "表示", pt: "Exibir", zh: "查看", es: "Ver", de: "Ansicht", fr: "Affichage", tr: "Görünüm", tw: "檢視", uk: "Вигляд", pl: "Widok").into(), items: view_items },
        Submenu { text: t!("Сортировка", "Sort by", id: "Urutkan menurut", ar: "فرز حسب", ja: "並べ替え", pt: "Classificar por", zh: "排序方式", es: "Ordenar por", de: "Sortieren nach", fr: "Trier par", tr: "Sırala", tw: "排序方式", uk: "Сортування", pl: "Sortuj według").into(), items: sort_items },
        Item { id: MENU_DESK_REFRESH, text: t!("Обновить", "Refresh", id: "Penyegaran", ar: "التحديث", ja: "最新の情報に更新", pt: "Atualizar", zh: "刷新", es: "Actualizar", de: "Aktualisieren", fr: "Actualiser", tr: "Yenile", tw: "重新整理", uk: "Оновити", pl: "Odśwież").into(), checked: false },
    ];
    if sh::can_paste() {
        entries.push(Sep);
        entries.push(Item { id: MENU_DESK_PASTE, text: t!("Вставить", "Paste", id: "Tempel", ar: "لصق", ja: "貼り付け", pt: "Colar", zh: "粘贴", es: "Pegar", de: "Einfügen", fr: "Coller", tr: "Yapıştır", tw: "貼上", uk: "Вставити", pl: "Wklej").into(), checked: false });
    }
    entries
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn arrange_desktop(h: HWND, sort_id: Option<i32>) {
    let list = ST.with_borrow(|st| st.list);
    let before = desk::snapshot(list).0;
    if !layouts::before_arrange(h) { return; }
    if let Some(id) = sort_id {
        if let Some(col) = listing::desk_sort_col(id) {
            SORT_COL.store(col, Relaxed);
            SORT_ASC.store(true, Relaxed);
        }
        desk::autosort::note_sort(listing::desk_sort_col(id), true);
    }
    reload(h);
    let after = desk::snapshot(list).0;
    super::super::undo::record_layout(before, after);
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn handle_desktop_custom(h: HWND, dir: &Path, id: u32, at: Option<POINT>) {
    match id {
        MENU_NEW_FENCE => fences::create(h, Some(at)),
        MENU_DESK_ICON_LARGE => { set_desktop_scale(125); reload_kept(h); }
        MENU_DESK_ICON_MED => { set_desktop_scale(100); reload_kept(h); }
        MENU_DESK_ICON_SMALL => { set_desktop_scale(75); reload_kept(h); }
        MENU_DESK_ARRANGE => arrange_desktop(h, None),
        MENU_DESK_AUTOSORT => {
            if desk::autosort::enabled() { desk::autosort::disable(); return; }
            let list = ST.with_borrow(|st| st.list);
            let before = desk::snapshot(list).0;
            if !layouts::before_arrange(h) { return; }
            let rule = desk::autosort::enable();
            SORT_COL.store(rule.col, Relaxed);
            SORT_ASC.store(rule.asc, Relaxed);
            reload(h);
            super::super::undo::record_layout(before, desk::snapshot(list).0);
        }
        MENU_DESK_TOGGLE_ICONS => set_icons_hidden(!icons_hidden()),
        MENU_DESK_SORT_NAME => arrange_desktop(h, Some(8)),
        MENU_DESK_SORT_DATE => arrange_desktop(h, Some(9)),
        MENU_DESK_SORT_SIZE => arrange_desktop(h, Some(10)),
        MENU_DESK_SORT_TYPE => arrange_desktop(h, Some(12)),
        MENU_DESK_REFRESH => reload_kept(h),
        MENU_DESK_PASTE => paste_here(h, &dir.to_path_buf()),
        _ => {}
    }
}

/// Opens Windows' native background Shell context menu (desktop or real directory) and handles WinRust actions.
/// Returns `true` if the Shell menu ran, or `false` if busy/refused so the caller falls back to WinRust's menu.
#[allow(unsafe_op_in_unsafe_fn)]
pub(super) unsafe fn try_shell_bg(h: HWND, dir: &Path, desktop: bool, at: Option<POINT>, force_shift: bool) -> bool {
    if sh::is_busy() { return false; }
    let custom_terms = if console_dir(dir) { terminals::load_entries() } else { Vec::new() };
    let mut extra = Vec::new();
    if desktop { extra.push((MENU_NEW_FENCE, new_fence_label())); }
    extra.push((MENU_BG_FULL, full_menu_label()));
    if console_dir(dir) {
        for e in &custom_terms { extra.push((e.id, e.terminal.label.as_str())); }
        extra.push((terminals::MENU_CUSTOM_TERM_EDIT, terminals::edit_label()));
    }
    let picked = if desktop {
        sh::show_desktop_bg(h, dir, desktop_top_entries(), &extra, at, force_shift)
    } else {
        sh::show_folder_bg(h, dir, &extra, at)
    };
    match picked {
        Ok(sh::MenuChoice::Custom(id)) if id == MENU_BG_FULL => flip_marker(&full_menu_marker()),
        Ok(sh::MenuChoice::Custom(id)) if terminals::handle_id(h, id, &custom_terms, dir) => {}
        Ok(sh::MenuChoice::Custom(id)) if id == MENU_PROPERTIES => properties(&dir.to_path_buf()),
        Ok(sh::MenuChoice::Custom(id)) if desktop => handle_desktop_custom(h, dir, id, at),
        Ok(sh::MenuChoice::Paste) => { paste(h, &dir.to_path_buf()); reload(h); }
        Ok(sh::MenuChoice::Shell { mutates }) if should_reload_after_shell(desktop, mutates) => {
            if mutates { record_unsupported(); }
            reload(h);
        }
        Ok(_) => {}
        Err(_) => return false,
    }
    true
}
