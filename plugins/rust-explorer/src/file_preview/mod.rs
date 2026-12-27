//! A right-hand preview of the current selection. Preview and the Details pane
//! share selection notifications, but never compete for list width.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::{cell::Cell, sync::{Mutex, OnceLock, atomic::{AtomicU64, Ordering}, mpsc}};
use windows_sys::Win32::Graphics::Gdi::*;
use crate::{ui::{sc, rc, pal, fill, kept_font}, wm::WM_PREVIEW};

mod document;
mod folder;
mod web;
mod media;
mod office;
mod text;
mod paint;
mod window;

const MIN: i32 = 205;
const MAX: i32 = 620;
const LIST_MIN: i32 = 238;
const TIMER: usize = 7;

struct Bitmap(isize);
impl Drop for Bitmap {
    fn drop(&mut self) { unsafe { DeleteObject(self.0 as HGDIOBJ); } }
}

#[derive(Clone, PartialEq, Eq)]
enum Target {
    Empty,
    Multiple(usize),
    Folder { path: PathBuf, stamp: u64, size: u64, hidden: bool, system: bool },
    Virtual(String),
    File { path: PathBuf, size: u64, stamp: u64 },
}

enum Content {
    Message(&'static str),
    Text(text::Text),
    Web(web::Document),
    Office(office::Document),
    Media { path: PathBuf, video: bool },
    Archive(Vec<jobs::ArchiveItem>, bool),
    Directory(folder::Listing),
    Image(Bitmap),
    Pdf(Bitmap, u32),
}

struct Request { seq: u64, hwnd: isize, path: PathBuf, page: u32, folder: Option<(bool, bool)> }
static SEQ: AtomicU64 = AtomicU64::new(0);
static RESULT: Mutex<Option<(u64, Content)>> = Mutex::new(None);
static TX: [OnceLock<mpsc::Sender<Request>>; 4] = [const { OnceLock::new() }; 4];

thread_local! {
    static WND: Cell<isize> = const { Cell::new(0) };
    static EDIT: Cell<isize> = const { Cell::new(0) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static WIDTH: Cell<i32> = const { Cell::new(280) };
    static DRAG: Cell<Option<(i32,i32)>> = const { Cell::new(None) };
    static TARGET: RefCell<Target> = const { RefCell::new(Target::Empty) };
    static BODY: RefCell<Content> = const { RefCell::new(Content::Message("")) };
    static QUEUED: Cell<bool> = const { Cell::new(false) };
    static SCROLL: Cell<i32> = const { Cell::new(0) };
    static PAGE: Cell<u32> = const { Cell::new(0) };
    static HOT: Cell<i32> = const { Cell::new(0) };
    static BRUSH: Cell<isize> = const { Cell::new(0) };
}

pub(crate) fn title() -> &'static str {
    t!("Предпросмотр", "Preview", ar: "معاينة", de: "Vorschau", fr: "Aperçu", ja: "プレビュー", zh: "预览", es: "Vista previa", pt: "Prévia", tr: "Önizleme", tw: "預覽", cs: "Náhled", ko: "미리 보기", uk: "Перегляд")
}

fn file(name: &str) -> PathBuf { place_file().with_file_name(name) }
fn save(name: &str, value: &str) {
    let path = file(name);
    if let Some(dir) = path.parent() { let _ = fs::create_dir_all(dir); }
    let _ = fs::write(path, value);
}

pub(crate) fn window() -> HWND { WND.get() as HWND }
fn edit() -> HWND { EDIT.get() as HWND }
pub(crate) fn enabled() -> bool { ACTIVE.get() && !details::enabled() }
pub(crate) fn dragging() -> bool { DRAG.get().is_some() }

fn fit(avail: i32, want: i32) -> i32 {
    if avail < sc(MIN) + sc(LIST_MIN) { 0 } else { want.clamp(sc(MIN), sc(MAX).min(avail - sc(LIST_MIN))) }
}
pub(crate) fn pane_w(avail: i32) -> i32 {
    if !enabled() || window().is_null() { return 0; }
    fit(avail, sc(WIDTH.get()))
}

pub(crate) unsafe fn visible_width() -> i32 {
    if window().is_null() { return 0; }
    let mut r = RECT::default();
    GetClientRect(window(), &mut r);
    r.right
}

pub(crate) unsafe fn init(parent: HWND) {
    let inst = GetModuleHandleW(ptr::null());
    let name = w("RustExplorerPreview");
    RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, hInstance: inst, lpszClassName: name.as_ptr(), lpfnWndProc: Some(window::proc),
        hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), ..Default::default() });
    let h = CreateWindowExW(0, name.as_ptr(), w(title()).as_ptr(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN, 0, 0, 0, 0,
        parent, ptr::null_mut(), inst, ptr::null());
    if h.is_null() { return; }
    WND.set(h as isize);
    let view = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), WS_CHILD | WS_VSCROLL | ES_MULTILINE as u32 |
        ES_READONLY as u32 | ES_AUTOVSCROLL as u32 | ES_NOHIDESEL as u32, 0, 0, 0, 0, h, ptr::null_mut(), inst, ptr::null());
    EDIT.set(view as isize);
    SetWindowSubclass(view, Some(window::text_proc), 1, 0);
    WIDTH.set(fs::read_to_string(file("preview-width")).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(280).clamp(MIN, MAX));
    ACTIVE.set(fs::read_to_string(file("preview-pane")).is_ok_and(|v| v.trim() == "1"));
    restyle();
}

pub(crate) unsafe fn restyle() {
    window::clear_brush();
    if web::visible() { web::present(window(), false); }
    if !edit().is_null() {
        let font = kept_font(13, 400, "Consolas");
        SendMessageW(edit(), WM_SETFONT, font as usize, 1);
        let theme = if winrust_common::style::style().light() { "Explorer" } else { "DarkMode_Explorer" };
        SetWindowTheme(edit(), w(theme).as_ptr(), ptr::null());
    }
}

pub(crate) unsafe fn toggle(parent: HWND) {
    let on = !enabled();
    ACTIVE.set(on);
    save("preview-pane", if on { "1" } else { "0" });
    if details::enabled() { details::toggle(parent); }
    let mut r = RECT::default();
    GetClientRect(parent, &mut r);
    ui::layout_children(r.right, r.bottom);
    let (tab, list) = ST.with_borrow(|st| (st.tab, st.list));
    if !tab.is_null() { InvalidateRect(tab, ptr::null(), 0); }
    if !list.is_null() { SetFocus(list); }
    InvalidateRect(parent, ptr::null(), 0);
    refresh();
}

/// Coalesce notifications from multi-select, loading a folder and background
/// size updates. Do not query the list while it is sending LVN_ITEMCHANGED.
pub(crate) fn refresh() {
    let h = window();
    if !h.is_null() && !QUEUED.replace(true) { unsafe { SetTimer(h, TIMER, 55, None); } }
}

fn selected_target() -> Target {
    let list = ST.with_borrow(|s| s.list);
    if list.is_null() { return Target::Empty; }
    let count = put(list, LVM_GETSELECTEDCOUNT, 0, 0).max(0) as usize;
    if count == 0 { return Target::Empty; }
    if count != 1 { return Target::Multiple(count); }
    let i = put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
    let Some((dir, name, folder, size, stamp)) = ST.with_borrow(|st| st.rows.get(i as usize)
        .filter(|r| !r.hdr).map(|r| (st.dir.clone(), r.name.clone(), r.dir, r.size, r.time))) else { return Target::Empty; };
    let path = dir.join(&name);
    let leaf = path.file_name().map_or_else(|| name.clone(), |v| v.to_string_lossy().into_owned());
    if !ui::searching() && sh::is_portable(&dir) { return Target::Virtual(leaf); }
    if folder || this_pc(&dir) && !ui::searching() {
        return Target::Folder { path, stamp, size: if this_pc(&dir) { SIZE_UNKNOWN } else { size }, hidden: SHOW_HIDDEN.load(Relaxed), system: SHOW_SYSTEM.load(Relaxed) };
    }
    Target::File { path, size, stamp }
}

pub(super) unsafe fn update(h: HWND) {
    let target = if enabled() && visible_width() > 0 { selected_target() } else { Target::Empty };
    if TARGET.with_borrow(|cur| *cur == target) { return; }
    let size_only = TARGET.with_borrow(|cur| matches!((cur, &target),
        (Target::Folder { path: old, stamp: a, hidden: x, system: u, .. },
         Target::Folder { path: new, stamp: b, hidden: y, system: v, .. }) if old == new && a == b && x == y && u == v));
    TARGET.set(target);
    if size_only { InvalidateRect(h, ptr::null(), 0); return; }
    PAGE.set(0);
    request(h);
}

unsafe fn request(h: HWND) {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    SCROLL.set(0);
    web::hide();
    office::hide(h);
    media::stop(h);
    ShowWindow(edit(), SW_HIDE);
    SetWindowTextW(edit(), w("").as_ptr());
    let msg = TARGET.with_borrow(|t| match t {
        Target::File { path, .. } | Target::Folder { path, .. } => {
            let folder = if let Target::Folder { hidden, system, .. } = t { Some((*hidden, *system)) } else { None };
            let _ = worker(path, folder.is_some()).send(Request { seq, hwnd: h as isize, path: path.clone(), page: PAGE.get(), folder });
            t!("Загрузка…", "Loading…", ar: "جارٍ التحميل…", de: "Wird geladen…", ja: "読み込み中…", pt: "Carregando…", zh: "正在加载…", cs: "Načítání…", es: "Cargando…", fr: "Chargement…", tr: "Yükleniyor…", tw: "載入中…", ko: "불러오는 중…", uk: "Завантаження…")
        }
        Target::Virtual(_) => t!("Нет предпросмотра", "No preview available", ar: "المعاينة غير متوفرة", de: "Keine Vorschau verfügbar", ja: "プレビューできません", pt: "Prévia indisponível", zh: "无法预览", cs: "Náhled není k dispozici", es: "Vista previa no disponible", fr: "Aperçu indisponible", tr: "Önizleme yok", tw: "無法預覽", ko: "미리 보기 없음", uk: "Попередній перегляд недоступний"),
        _ => "",
    });
    BODY.set(Content::Message(msg));
    InvalidateRect(h, ptr::null(), 0);
}

// A slow renderer or large compressed archive must not block a plain text preview.
fn worker(path: &Path, folder: bool) -> &'static mpsc::Sender<Request> {
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let lane = if folder { 3 } else if ext == "pdf" { 2 } else if preview::is_media(path) || matches!(ext.as_str(), "ico" | "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "zst") { 1 } else { 0 };
    TX[lane].get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Request>();
        std::thread::spawn(move || {
            use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            for req in rx {
                let stale = || SEQ.load(Ordering::Relaxed) != req.seq;
                if stale() { continue; }
                let body = load(&req, stale);
                if let Ok(mut slot) = RESULT.lock() {
                    if stale() { continue; }
                    *slot = Some((req.seq, body));
                    if unsafe { PostMessageW(req.hwnd as HWND, WM_PREVIEW, 0, 0) } == 0 { slot.take(); }
                }
            }
        });
        tx
    })
}

fn load(req: &Request, stale: impl Fn() -> bool) -> Content {
    let path = &req.path;
    if let Some((hidden, system)) = req.folder { return folder::read(path, hidden, system, stale); }
    let unavailable = Content::Message(t!("Нет предпросмотра", "No preview available", ar: "المعاينة غير متوفرة", de: "Keine Vorschau verfügbar", ja: "プレビューできません", pt: "Prévia indisponível", zh: "无法预览", cs: "Náhled není k dispozici", es: "Vista previa no disponible", fr: "Aperçu indisponible", tr: "Önizleme yok", tw: "無法預覽", ko: "미리 보기 없음", uk: "Попередній перегляд недоступний"));
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    if !preview::local_file(path) {
        let data = zipx::split_zip(path).filter(|(zip, inner)| !inner.is_empty() && preview::local_file(zip))
            .and_then(|(zip, inner)| jobs::preview_member(&zip, &inner, text::LIMIT + 1, stale))
            .and_then(|bytes| text::read(bytes.as_slice()));
        if let Some(data) = data { return web::format(&ext, data); }
        return unavailable;
    }
    if stale() { return unavailable; }
    if ext == "pdf" {
        return document::page(path, req.page).map_or(unavailable, |(image, n)| Content::Pdf(image, n));
    }
    if jobs::is_archive(path) || matches!(ext.as_str(), "jar" | "apk" | "cbz" | "epub" | "nupkg" | "whl") {
        return match jobs::preview_headers(path, stale) {
            Ok((rows, cut)) => Content::Archive(rows, cut),
            Err(_) => Content::Message(t!("Не удалось прочитать архив", "Cannot read this archive", ar: "تعذّرت قراءة هذا الأرشيف", de: "Archiv nicht lesbar", ja: "このアーカイブを読み取れません", pt: "Não foi possível ler este arquivo compactado", zh: "无法读取此压缩包", cs: "Archiv nelze přečíst", es: "No se puede leer este archivo comprimido", fr: "Impossible de lire cette archive", tr: "Bu arşiv okunamıyor", tw: "無法讀取此壓縮檔", ko: "이 압축 파일을 읽을 수 없습니다", uk: "Не вдалося прочитати цей архів")),
        };
    }
    if let Some(doc) = office::document(path, &ext) { return Content::Office(doc); }
    if let Some(video) = media::kind(&ext) {
        // TypeScript shares the .ts suffix with MPEG transport streams.
        if let Some(data) = (ext == "ts").then(|| exact::File::open(path).ok().and_then(text::read)).flatten() {
            return Content::Text(data);
        }
        return Content::Media { path: path.clone(), video };
    }
    if is_pic(path) || ext == "ico" {
        return sh::image(path, 1280).map_or(unavailable, |bmp| Content::Image(Bitmap(bmp)));
    }
    if let Some(data) = exact::File::open(path).ok().and_then(text::read) { return web::format(&ext, data); }
    unavailable
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_reserves_the_file_list_and_its_size_column() {
        for dpi in [96, 120, 144, 168, 192, 240] {
            ui::set_dpi(dpi);
            let min = sc(LIST_MIN) + sc(MIN);
            assert_eq!(fit(min - 1, sc(290)), 0);
            assert_eq!(fit(min, sc(290)), sc(MIN));
            assert_eq!(fit(sc(660), sc(900)), sc(660) - sc(LIST_MIN));
        }
        ui::set_dpi(96);
    }
}
