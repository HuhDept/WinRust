use super::*;
use crate::ui::{mix, text as draw};

pub(super) fn surface() -> u32 {
    if winrust_common::style::style().light() { ui::listbg() } else { mix(pal().bg, 0, 0.21) }
}
pub(super) fn body_area(r: RECT) -> RECT {
    rc(sc(12), sc(76), r.right - sc(12), (r.bottom - sc(38)).max(sc(76)))
}
pub(super) fn close_button(r: RECT) -> RECT {
    rc(r.right - sc(40), sc(5), r.right - sc(10), sc(35))
}
pub(super) fn source_button(r: RECT) -> RECT {
    rc(r.right - sc(100), r.bottom - sc(34), r.right - sc(12), r.bottom - sc(4))
}
pub(super) fn page_button(r: RECT, next: bool) -> RECT {
    let edge = if next { r.right - sc(12) } else { r.right - sc(46) };
    rc(edge - sc(30), r.bottom - sc(34), edge, r.bottom - sc(4))
}
const ENTRY_H: i32 = 42;
pub(super) fn visible_rows(r: RECT) -> i32 { ((r.bottom - r.top - sc(8)) / sc(ENTRY_H)).max(1) }

pub(super) unsafe fn font(dc: HDC, px: i32, weight: i32) {
    SelectObject(dc, kept_font(px, weight, ui::ui_face()) as HFONT);
}
pub(super) unsafe fn glyph(dc: HDC, px: i32, value: &str, r: RECT, color: u32) {
    SelectObject(dc, kept_font(px, 400, winrust_common::style::icon_face()) as HFONT);
    draw(dc, value, r, color, DT_CENTER);
}
pub(super) unsafe fn button(dc: HDC, action: i32, r: RECT, value: &str, enabled: bool) {
    if HOT.get() == action && enabled { fill(dc, r, pal().hover, sc(7)); }
    glyph(dc, 12, value, r, if enabled { pal().text } else { ui::off() });
}

pub(super) unsafe fn message(dc: HDC, r: RECT, icon: &str, value: &str) {
    let mid = (r.top + r.bottom) / 2;
    glyph(dc, 34, icon, rc(r.left, mid - sc(43), r.right, mid), pal().dim);
    font(dc, 13, 400);
    let mut area = rc(r.left + sc(10), mid + sc(10), r.right - sc(10), r.bottom);
    SetTextColor(dc, pal().dim);
    DrawTextW(dc, w(value).as_ptr(), -1, &mut area, DT_CENTER | DT_NOPREFIX | DT_WORDBREAK);
}

unsafe fn archive(dc: HDC, r: RECT, rows: &[jobs::ArchiveItem]) {
    let pitch = sc(ENTRY_H);
    let visible = visible_rows(r) as usize;
    let start = (SCROLL.get() as usize).min(rows.len().saturating_sub(visible));
    SCROLL.set(start as i32);
    if rows.is_empty() {
        message(dc, r, "\u{E8B7}", t!("Пустой архив", "Empty archive", ar: "أرشيف فارغ", de: "Leeres Archiv", ja: "空のアーカイブ", pt: "Arquivo compactado vazio", zh: "空压缩包", cs: "Prázdný archiv", es: "Archivo comprimido vacío", fr: "Archive vide", tr: "Boş arşiv", tw: "空的壓縮檔", ko: "빈 압축 파일", uk: "Порожній архів"));
        return;
    }
    for (i, row) in rows.iter().skip(start).take(visible).enumerate() {
        let y = r.top + sc(4) + i as i32 * pitch;
        let icon = rc(r.left + sc(5), y, r.left + sc(30), y + pitch);
        glyph(dc, 14, if row.dir { "\u{E8B7}" } else { "\u{E7C3}" }, icon,
            if row.dir { winrust_common::style::rgb(223, 165, 44) } else { pal().dim });
        let mut end = r.right - sc(11);
        if let Some(n) = row.size.filter(|_| !row.dir) {
            let value = size_text(n);
            font(dc, 11, 400);
            let width = ui::label_width(dc, &value) + sc(4);
            draw(dc, &value, rc(end - width, y, end, y + pitch), pal().dim, DT_RIGHT);
            end -= width + sc(7);
        }
        let (parent, name) = row.name.rsplit_once('/').unwrap_or(("", &row.name));
        let left = icon.right + sc(1);
        let mut bottom = y + pitch;
        if !parent.is_empty() {
            bottom = y + sc(24);
            font(dc, 11, 400);
            draw(dc, &parent.replace('/', "\\"), rc(left, bottom - sc(2), end, y + pitch - sc(2)), pal().dim, DT_LEFT | DT_PATH_ELLIPSIS);
        }
        font(dc, 13, 400);
        draw(dc, name, rc(left, y, end, bottom), pal().text, DT_LEFT | DT_PATH_ELLIPSIS);
    }
    if rows.len() > visible {
        let room = r.bottom - r.top - sc(10);
        let len = (room * visible as i32 / rows.len() as i32).max(sc(22));
        let y = r.top + sc(5) + (room - len) * start as i32 / (rows.len() - visible) as i32;
        fill(dc, rc(r.right - sc(5), y, r.right - sc(2), y + len), pal().dim, sc(3));
    }
}

unsafe fn content(dc: HDC, outer: RECT, r: RECT, target: &Target, body: &Content) {
    let (name, size) = match target {
        Target::File { path, size, .. } => (path.file_name().unwrap_or_default().to_string_lossy().into_owned(), *size),
        Target::Folder { path, size, .. } => (path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned(), *size),
        Target::Virtual(name) => (name.clone(), SIZE_UNKNOWN),
        Target::Multiple(count) => {
            return message(dc, r, "\u{E8B3}", &format!("{}\n{}", ui::items_text(*count), t!("Выберите один файл", "Select one file to preview", ar: "حدّد ملفًا واحدًا لمعاينته", de: "Eine Datei auswählen", ja: "プレビューするファイルを 1 つ選択してください", pt: "Selecione apenas um arquivo para visualizar", zh: "请选择一个文件进行预览", cs: "Vyberte jeden soubor k náhledu", es: "Selecciona un solo archivo para la vista previa", fr: "Sélectionnez un seul fichier à prévisualiser", tr: "Önizleme için tek bir dosya seçin", tw: "請選取單一檔案以預覽", ko: "미리 볼 파일 하나를 선택하세요", uk: "Виберіть один файл для перегляду")));
        }
        Target::Empty => {
            return message(dc, r, "\u{E8A5}", t!("Выберите файл для просмотра", "Select a file to preview", ar: "حدّد ملفًا لمعاينته", de: "Datei für die Vorschau auswählen", ja: "プレビューするファイルを選択してください", pt: "Selecione um arquivo para visualizar", zh: "选择要预览的文件", cs: "Vyberte soubor k náhledu", es: "Selecciona un archivo para la vista previa", fr: "Sélectionnez un fichier à prévisualiser", tr: "Önizlemek için bir dosya seçin", tw: "選取要預覽的檔案", ko: "미리 볼 파일을 선택하세요", uk: "Виберіть файл для перегляду"));
        }
    };
    font(dc, 14, 600);
    let mut title = rc(r.left + sc(3), sc(39), r.right - sc(3), sc(68));
    if size != SIZE_UNKNOWN {
        let size = size_text(size);
        font(dc, 12, 400);
        let width = ui::label_width(dc, &size) + sc(4);
        draw(dc, &size, rc(title.right - width, title.top, title.right, title.bottom), pal().dim, DT_RIGHT);
        title.right -= width + sc(8);
    }
    font(dc, 14, 600);
    draw(dc, &name, title, pal().text, DT_LEFT | DT_PATH_ELLIPSIS);
    if r.bottom - r.top < sc(36) { return; }
    fill(dc, r, surface(), sc(9));
    let footer = match body {
        Content::Message(msg) => return message(dc, r, "\u{E7C3}", msg),
        Content::Media { video, .. } => media::paint(dc, r, *video),
        Content::Office(d) => {
            if d.fallback.is_some() {
                let b = source_button(outer);
                if HOT.get() == 6 { fill(dc, b, pal().hover, sc(7)); }
                font(dc, 12, 400);
                let label = if office::reader() { "Office" } else { t!("Чтение", "Reader", ar: "وضع القراءة", de: "Lesemodus", ja: "閲覧表示", pt: "Leitor", zh: "阅读模式", cs: "Čtečka", es: "Lector", fr: "Lecture", tr: "Okuyucu", tw: "閱讀模式", ko: "읽기 모드", uk: "Читання") };
                draw(dc, label, b, pal().accent, DT_CENTER);
            }
            message(dc, r, "\u{E7C3}", t!("Загрузка…", "Loading…", ar: "جارٍ التحميل…", de: "Wird geladen…", ja: "読み込み中…", pt: "Carregando…", zh: "正在加载…", cs: "Načítání…", es: "Cargando…", fr: "Chargement…", tr: "Yükleniyor…", tw: "載入中…", ko: "불러오는 중…", uk: "Завантаження…"));
            d.kind.to_owned()
        }
        Content::Web(d) => {
            if !web::visible() && !web::source() { message(dc, r, "\u{E7C3}", t!("Загрузка…", "Loading…", ar: "جارٍ التحميل…", de: "Wird geladen…", ja: "読み込み中…", pt: "Carregando…", zh: "正在加载…", cs: "Načítání…", es: "Cargando…", fr: "Chargement…", tr: "Yükleniyor…", tw: "載入中…", ko: "불러오는 중…", uk: "Завантаження…")); }
            let b = source_button(outer);
            if HOT.get() == 5 { fill(dc, b, pal().hover, sc(7)); }
            font(dc, 12, 400);
            let mode = if web::source() { super::title() } else { t!("Исходник", "Source", ar: "المصدر", de: "Quelltext", ja: "ソース", pt: "Código-fonte", zh: "源代码", cs: "Zdroj", es: "Código fuente", fr: "Source", tr: "Kaynak", tw: "原始碼", ko: "소스", uk: "Код") };
            draw(dc, mode, b, pal().accent, DT_CENTER);
            if d.original.cut { format!("{} · 128 KB", d.kind) } else { d.kind.to_string() }
        }
        Content::Text(data) => {
            if data.cut { format!("{}  ·  {}", data.encoding, t!("Первые 128 КБ", "First 128 KB", ar: "أول 128 كيلوبايت", de: "Erste 128 KB", ja: "先頭の 128 KB", pt: "Primeiros 128 KB", zh: "前 128 KB", cs: "Prvních 128 KB", es: "Primeros 128 KB", fr: "128 premiers Ko", tr: "İlk 128 KB", tw: "前 128 KB", ko: "처음 128KB", uk: "Перші 128 КБ")) }
            else if data.body.lines().count() == 1 { data.encoding.to_string() }
            else { format!("{}  ·  {}", data.encoding, tf!("Строк: {}", "{} lines", ar: "عدد الأسطر: {}", de: "{} Zeilen", ja: "{} 行", pt: "{} linhas", zh: "{} 行", cs: "Počet řádků: {}", es: "{} líneas", fr: "{} lignes", tr: "{} satır", tw: "{} 行", ko: "{}줄", uk: "Рядків: {}", data.body.lines().count())) }
        }
        Content::Image(bmp) | Content::Pdf(bmp, _) => {
            let pad = sc(6);
            details::paint_image(dc, bmp.0 as HBITMAP, r.left + pad, r.top + pad, r.right - r.left - 2 * pad, r.bottom - r.top - 2 * pad);
            if let Content::Pdf(_, count) = body {
                button(dc, 2, page_button(outer, false), "\u{E76B}", PAGE.get() > 0);
                button(dc, 3, page_button(outer, true), "\u{E76C}", PAGE.get() + 1 < *count);
                format!("PDF   ·   {} / {}", PAGE.get() + 1, count)
            } else { String::new() }
        }
        Content::Directory(list) => folder::paint(dc, r, list),
        Content::Archive(rows, cut) => {
            archive(dc, r, rows);
            if *cut { tf!("Показано: {}", "Showing first {} entries", ar: "عرض أول {} من العناصر", de: "Erste {} Einträge", ja: "先頭の {} 件を表示", pt: "Mostrando os primeiros {} itens", zh: "显示前 {} 个项目", cs: "Zobrazeno prvních {} položek", es: "Se muestran los primeros {} elementos", fr: "Affichage des {} premières entrées", tr: "İlk {} öğe gösteriliyor", tw: "顯示前 {} 個項目", ko: "처음 {}개 항목 표시 중", uk: "Показано перші {} елементів", rows.len()) }
            else { ui::items_text(rows.len()) }
        }
    };
    font(dc, 12, 400);
    draw(dc, &footer, rc(r.left + sc(4), r.bottom, r.right - sc(4), outer.bottom), pal().dim, DT_LEFT);
}

pub(super) unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let wdc = BeginPaint(h, &mut ps);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });
    if r.right < sc(80) || r.bottom < sc(60) { EndPaint(h, &ps); return; }
    let dc = FRAME.with(|f| f.get(wdc, r.right, r.bottom));
    if dc.is_null() { EndPaint(h, &ps); return; }
    let saved = SaveDC(dc);
    SetBkMode(dc, TRANSPARENT as i32);
    fill(dc, r, pal().bg, 0);
    let active = dragging() || HOT.get() == 4;
    let width = if active { sc(2) } else { 1 };
    fill(dc, rc(0, 0, width, r.bottom), if active { pal().accent } else { pal().line }, 0);
    font(dc, 14, 600);
    draw(dc, title(), rc(sc(15), 0, r.right - sc(42), sc(40)), pal().text, DT_LEFT);
    button(dc, 1, close_button(r), "\u{E711}", true);
    TARGET.with_borrow(|t| BODY.with_borrow(|b| content(dc, r, body_area(r), t, b)));
    RestoreDC(dc, saved);
    FRAME.with(|f| f.show(wdc, &r));
    EndPaint(h, &ps);
}
