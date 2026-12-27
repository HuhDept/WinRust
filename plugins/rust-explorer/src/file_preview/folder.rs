//! One level only. Folder navigation and selection always stay on the UI thread.
use super::*;
use std::time::{Duration, Instant};
use crate::ui::text as draw;

const LIMIT: usize = 500;
const PITCH: i32 = 32;

struct Item {
    name: String,
    folder: bool,
    size: Option<u64>,
    icon: i32,
}
pub(super) struct Listing { rows: Vec<Item>, cut: bool }

fn sort(rows: &mut [Item], mixed: bool) {
    rows.sort_by_cached_key(|row| (!mixed && !row.folder, row.name.to_lowercase()));
}

pub(super) fn read(dir: &Path, hidden: bool, system: bool, stale: impl Fn() -> bool) -> Content {
    let unavailable = Content::Message(t!("Нет доступа к папке", "Cannot read this folder", ar: "تعذّرت قراءة هذا المجلد", de: "Ordner kann nicht gelesen werden", ja: "このフォルダーを読み取れません", pt: "Não foi possível ler esta pasta", zh: "无法读取此文件夹", cs: "Složku nelze přečíst", es: "No se puede leer esta carpeta", fr: "Impossible de lire ce dossier", tr: "Bu klasör okunamıyor", tw: "無法讀取此資料夾", ko: "이 폴더를 읽을 수 없습니다", uk: "Не вдалося прочитати цю теку"));
    let mut rows = vec![];
    let mut cut = false;
    let start = Instant::now();
    if let Ok(files) = exact::read_dir(dir) {
        for entry in files {
            if stale() || start.elapsed() > Duration::from_secs(2) { cut = true; break; }
            let Ok(entry) = entry else { cut = true; continue; };
            let Ok(m) = entry.metadata() else { cut = true; continue; };
            if concealed(m.file_attributes(), hidden, system) { continue; }
            if rows.len() == LIMIT { cut = true; break; }
            let folder = m.is_dir();
            let name = exact::show_name(&entry.file_name());
            rows.push(Item { name, folder, size: m.is_file().then_some(m.len()), icon: -1 });
        }
    } else if let Some((zip, inner)) = zipx::split_zip(dir).filter(|(zip, _)| preview::local_file(zip)) {
        let Ok(items) = zipx::list_dir(&zip, &inner) else { return unavailable; };
        cut = items.len() > LIMIT;
        for it in items.into_iter().take(LIMIT) {
            rows.push(Item { name: it.name, folder: it.dir, size: (!it.dir).then_some(it.size), icon: -1 });
        }
    } else { return unavailable; }
    sort(&mut rows, mixed_marker().exists());
    for row in &mut rows {
        if stale() { return unavailable; }
        row.icon = rowicons::type_icon(&row.name, row.folder);
    }
    Content::Directory(Listing { rows, cut })
}

fn visible(area: RECT) -> usize { ((area.bottom - area.top - sc(8)) / sc(PITCH)).max(1) as usize }

pub(super) unsafe fn scroll(h: HWND, list: &Listing, area: RECT, amount: i32) {
    let max = list.rows.len().saturating_sub(visible(area)) as i32;
    SCROLL.set(SCROLL.get().saturating_add(amount).clamp(0, max));
    InvalidateRect(h, ptr::null(), 0);
}

/// Double-click reveals the entry in the main file list. Never execute a previewed file.
pub(super) unsafe fn reveal(h: HWND, area: RECT, x: i32, y: i32) {
    if !ui::inside(&area, x, y) || y < area.top + sc(4) { return; }
    let index = ((y - area.top - sc(4)) / sc(PITCH)) as usize;
    if index >= visible(area) { return; }
    let name = BODY.with_borrow(|content| match content {
        Content::Directory(list) => list.rows.get(index + SCROLL.get() as usize).map(|row| row.name.clone()),
        _ => None,
    });
    let dir = TARGET.with_borrow(|t| match t { Target::Folder { path, .. } => Some(path.clone()), _ => None });
    if let (Some(dir), Some(name)) = (dir, name) {
        let main = GetParent(h);
        SetFocus(ST.with_borrow(|st| st.list));
        go_then(main, dir, move || select_row(&name));
    }
}

pub(super) unsafe fn paint(dc: HDC, area: RECT, list: &Listing) -> String {
    let n = list.rows.len();
    let count = visible(area);
    let offset = (SCROLL.get() as usize).min(n.saturating_sub(count));
    SCROLL.set(offset as i32);
    if n == 0 {
        let s = if list.cut { t!("Нет доступа к папке", "Cannot read this folder", ar: "تعذّرت قراءة هذا المجلد", de: "Ordner kann nicht gelesen werden", ja: "このフォルダーを読み取れません", pt: "Não foi possível ler esta pasta", zh: "无法读取此文件夹", cs: "Složku nelze přečíst", es: "No se puede leer esta carpeta", fr: "Impossible de lire ce dossier", tr: "Bu klasör okunamıyor", tw: "無法讀取此資料夾", ko: "이 폴더를 읽을 수 없습니다", uk: "Не вдалося прочитати цю теку") }
            else { t!("Папка пуста", "This folder is empty", ar: "هذا المجلد فارغ", de: "Dieser Ordner ist leer", ja: "このフォルダーは空です", pt: "Esta pasta está vazia", zh: "此文件夹为空", cs: "Tato složka je prázdná", es: "Esta carpeta está vacía", fr: "Ce dossier est vide", tr: "Bu klasör boş", tw: "此資料夾是空的", ko: "폴더가 비어 있습니다", uk: "Ця тека порожня") };
        paint::message(dc, area, "\u{E8B7}", s);
    }
    let icons = ui::small_icons();
    let pitch = sc(PITCH);
    for (i, row) in list.rows.iter().skip(offset).take(count).enumerate() {
        let top = area.top + sc(4) + i as i32 * pitch;
        let x = area.left + sc(10);
        if icons != 0 && row.icon >= 0 {
            ImageList_DrawEx(icons as _, row.icon, dc, x, top + (pitch - sc(16)) / 2, sc(16), sc(16),
                CLR_NONE as u32, CLR_NONE as u32, ILD_TRANSPARENT);
        }
        let mut end = area.right - sc(12);
        if let Some(bytes) = row.size {
            let value = size_text(bytes);
            paint::font(dc, 12, 400);
            let width = ui::label_width(dc, &value) + sc(3);
            draw(dc, &value, rc(end - width, top, end, top + pitch), pal().dim, DT_RIGHT);
            end -= width + sc(9);
        }
        paint::font(dc, 13, 400);
        draw(dc, &row.name, rc(x + sc(24), top, end, top + pitch), pal().text, DT_LEFT);
    }
    if n > count {
        let room = area.bottom - area.top - sc(12);
        let len = (room * count as i32 / n as i32).max(sc(18));
        let y = area.top + sc(6) + (room - len) * offset as i32 / (n - count) as i32;
        fill(dc, rc(area.right - sc(6), y, area.right - sc(3), y + len), pal().dim, sc(3));
    }
    if list.cut { tf!("Показано: {}", "Showing {} items", ar: "عرض {} من العناصر", de: "{} Elemente angezeigt", ja: "{} 項目を表示", pt: "Mostrando {} itens", zh: "显示 {} 个项目", cs: "Zobrazeno {} položek", es: "Se muestran {} elementos", fr: "{} éléments affichés", tr: "{} öğe gösteriliyor", tw: "顯示 {} 個項目", ko: "항목 {}개 표시 중", uk: "Показано елементів: {}", n) } else { ui::items_text(n) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immediate_children_are_sorted_with_folders_first() {
        let base = std::env::temp_dir().join(format!("RustExplorer-dir-{}", std::process::id()));
        fs::create_dir_all(base.join("Projects")).unwrap();
        fs::write(base.join("Projects/nested.txt"), "not shown").unwrap();
        fs::write(base.join("b.txt"), "abc").unwrap();
        fs::write(base.join("A.txt"), "hello").unwrap();
        let data = read(&base, false, false, || false);
        let _ = fs::remove_dir_all(&base);
        let Content::Directory(mut list) = data else { panic!("no directory"); };
        assert_eq!(list.rows.len(), 3);
        sort(&mut list.rows, true);
        assert_eq!(list.rows[0].name, "A.txt");
        sort(&mut list.rows, false);
        assert_eq!(list.rows[0].name, "Projects");
        assert_eq!(list.rows[0].size.unwrap_or(9), 9);
        assert_eq!(list.rows[1..].iter().map(|r| (r.name.as_str(), r.size)).collect::<Vec<_>>(),
            [("A.txt", Some(5)), ("b.txt", Some(3))]);
        assert!(!list.cut);
    }
}
