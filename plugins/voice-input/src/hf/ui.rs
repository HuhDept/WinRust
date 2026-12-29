use super::{active, activate, inspect, install, Artifact, Error, Manifest};
use crate::{mailbox::Mailbox, native::*, theme};
use std::{cell::RefCell, sync::{Arc, atomic::{AtomicBool, Ordering}}};

const SOURCE: usize = 201;
const INSPECT: usize = 202;
const STATUS: usize = 203;
const DOWNLOAD: usize = 204;
const USE: usize = 205;
const CANCEL: usize = 206;
const CLOSE: usize = 207;
const DONE: u32 = 0x8030;

enum Event {
    Inspected(Result<Artifact, Error>),
    Progress(u64, u64),
    Installed(Result<Manifest, Error>),
    Activated(Result<(), Error>),
}
static EVENTS: Mailbox<Event> = Mailbox::new();
struct Window {
    hwnd: Handle,
    source: Handle,
    status: Handle,
    inspect: Handle,
    download: Handle,
    apply: Handle,
    cancel: Handle,
    close: Handle,
    artifact: Option<Artifact>,
    manifest: Option<Manifest>,
    job: Option<Arc<AtomicBool>>,
}
thread_local! { static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) }; }

pub fn busy() -> bool {
    WINDOW.with(|s| s.borrow().as_ref().is_some_and(|w| w.job.is_some()))
}
pub fn dialog_message(msg: &mut Msg) -> bool {
    let h = WINDOW.with(|s| s.borrow().as_ref().map_or(0, |w| w.hwnd));
    h != 0 && unsafe { IsWindowVisible(h) != 0 && IsDialogMessageW(h, msg) != 0 }
}
fn set(h: Handle, text: &str) {
    unsafe { SetWindowTextW(h, wide(text).as_ptr()); }
}
fn enabled(h: Handle, yes: bool) {
    unsafe { EnableWindow(h, i32::from(yes)); }
}
fn refresh(w: &Window) {
    let idle = w.job.is_none();
    enabled(w.source, idle);
    enabled(w.inspect, idle);
    enabled(w.download, idle && w.artifact.is_some());
    enabled(w.apply, idle && w.manifest.is_some());
    enabled(w.cancel, !idle);
    enabled(w.close, idle);
}
fn message(e: Error) -> String {
    match e {
        Error::Input => t!("Неверный репозиторий или URL архива", "Invalid repository or archive URL", tw: "儲存庫或 封存檔網址無效", zh: "仓库或归档网址无效").into(),
        Error::Network => t!("Не удалось подключиться к Hugging Face", "Cannot reach Hugging Face", tw: "無法連線至 Hugging Face", zh: "无法连接 Hugging Face").into(),
        Error::Metadata => t!("Недопустимые метаданные модели", "Invalid model metadata", tw: "模型中繼資料無效", zh: "模型元数据无效").into(),
        Error::Access => t!("Приватные и закрытые репозитории не поддерживаются", "Private or gated repositories are not supported", tw: "不支援私人或受限的儲存庫", zh: "不支持私有或受限仓库").into(),
        Error::License => t!("Лицензия неизвестна, противоречива или не поддерживается", "License is unknown, conflicting or unsupported", tw: "授權未知、互相衝突或不受支援", zh: "许可证未知、冲突或不受支持").into(),
        Error::Format => t!("Выберите совместимый архив Vosk и сначала установите движок из каталога", "Select a compatible Vosk archive and install the runtime from the catalog first", tw: "請選擇相容的 Vosk 封存檔，並先從目錄安裝執行環境", zh: "请选择兼容的 Vosk 归档，并先从目录安装运行环境").into(),
        Error::Integrity => t!("Проверка целостности модели не пройдена", "Model integrity check failed", tw: "模型完整性檢查失敗", zh: "模型完整性检查失败").into(),
        Error::Cancelled => t!("Отменено", "Cancelled", tw: "已取消", zh: "已取消").into(),
        Error::Io(e) => tf!("Ошибка: {}", "Error: {}", tw: "錯誤：{}", zh: "错误：{}", e),
    }
}
fn text(h: Handle) -> String {
    let n = unsafe { GetWindowTextLengthW(h) }.clamp(0, 2048);
    let mut buf = vec![0; n as usize + 1];
    let count = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) }.max(0);
    String::from_utf16_lossy(&buf[..count as usize])
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDlgItem(hwnd: Handle, id: i32) -> Handle;
}
fn layout(h: Handle) {
    let d = theme::dpi(h);
    let f = theme::resources(d);
    for (id, x, y, width, height) in [
        (200, 24, 22, 660, 25), (SOURCE, 24, 54, 530, 32),
        (INSPECT, 566, 54, 118, 32), (STATUS, 24, 105, 660, 186),
        (DOWNLOAD, 24, 310, 145, 38), (USE, 181, 310, 130, 38),
        (CANCEL, 323, 310, 120, 38), (CLOSE, 552, 310, 132, 38),
    ] {
        let child = unsafe { GetDlgItem(h, id as i32) };
        if child == 0 { continue; }
        let s = |n| theme::scale(d, n);
        unsafe {
            SetWindowPos(child, 0, s(x), s(y), s(width), s(height), 0x0014);
            SendMessageW(child, 0x0030, f.normal as usize, 1);
        }
    }
}
fn relabel(w: &Window) {
    set(w.hwnd, t!("Модель Hugging Face", "Hugging Face model", tw: "Hugging Face 模型", zh: "Hugging Face 模型"));
    for (id, label) in [
        (200, t!("Репозиторий или URL архива", "Repository or archive URL", tw: "儲存庫或 封存檔網址", zh: "仓库或归档网址")),
        (INSPECT, t!("Проверить", "Inspect", tw: "檢查", zh: "检查")),
        (DOWNLOAD, t!("Скачать", "Download", tw: "下載", zh: "下载")),
        (USE, t!("Использовать", "Use", tw: "使用", zh: "使用")),
        (CANCEL, t!("Отмена", "Cancel", tw: "取消", zh: "取消")),
        (CLOSE, t!("Закрыть", "Close", tw: "關閉", zh: "关闭")),
    ] {
        set(unsafe { GetDlgItem(w.hwnd, id as i32) }, label);
    }
}
unsafe fn control(h: Handle, class: &str, style: u32, id: usize) -> Handle {
    unsafe { CreateWindowExW(0, wide(class).as_ptr(), wide("").as_ptr(), 0x50000000 | style,
        0, 0, 10, 10, h, id as isize, GetModuleHandleW(std::ptr::null()), std::ptr::null_mut()) }
}
unsafe extern "system" fn wnd(hwnd: windows_sys::Win32::Foundation::HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let h = hwnd as Handle;
    if msg == winrust_common::style::msg() {
        theme::reload(|| {
            theme::apply(h);
            layout(h);
            WINDOW.with(|s| { if let Some(w) = s.borrow().as_ref() { relabel(w); } });
        });
        return 0;
    }
    match msg {
        0x000f => { theme::paint(h); 0 }
        0x0014 => 1,
        0x002b => {
            if lp != 0 { theme::draw_item(unsafe { &*(lp as *const theme::DrawItem) }); }
            1
        }
        0x0133 | 0x0134 => theme::control_color(h, wp as Handle, true),
        0x0138 => theme::control_color(h, wp as Handle, false),
        0x02e0 => {
            if lp != 0 {
                let r = unsafe { &*(lp as *const Rect) };
                unsafe { SetWindowPos(h, 0, r.left, r.top, r.right-r.left, r.bottom-r.top, 0x0014); }
                layout(h);
            }
            0
        }
        0x0010 => {
            if !busy() { unsafe { ShowWindow(h, 0); } }
            0
        }
        0x0111 => {
            WINDOW.with(|s| {
                let Ok(mut slot) = s.try_borrow_mut() else { return };
                let Some(w) = slot.as_mut() else { return };
                let id = wp & 0xffff;
                let notification = (wp >> 16) & 0xffff;
                match id {
                    SOURCE if notification == 0x0300 && w.job.is_none() => {
                        w.artifact = None;
                        w.manifest = None;
                        set(w.status, "");
                    }
                    INSPECT if w.job.is_none() => {
                        let input = text(w.source);
                        w.artifact = None;
                        w.manifest = None;
                        let cancel = Arc::new(AtomicBool::new(false));
                        w.job = Some(cancel.clone());
                        set(w.status, t!("Проверка…", "Inspecting…", tw: "檢查中…", zh: "检查中…"));
                        std::thread::spawn(move || EVENTS.post(h, DONE, Event::Inspected(inspect(&input, &cancel))));
                    }
                    DOWNLOAD if w.job.is_none() => {
                        if let Some(artifact) = w.artifact.clone() {
                            let cancel = Arc::new(AtomicBool::new(false));
                            w.job = Some(cancel.clone());
                            w.manifest = None;
                            set(w.status, t!("Импорт…", "Importing…", tw: "匯入中…", zh: "导入中…"));
                            std::thread::spawn(move || {
                                let result = install(&artifact, &cancel, |bytes, total| EVENTS.post(h, DONE, Event::Progress(bytes, total)));
                                EVENTS.post(h, DONE, Event::Installed(result));
                            });
                        }
                    }
                    USE if w.job.is_none() => {
                        if let Some(m) = w.manifest.clone() {
                            let cancel = Arc::new(AtomicBool::new(false));
                            w.job = Some(cancel.clone());
                            set(w.status, t!("Проверка…", "Inspecting…", tw: "檢查中…", zh: "检查中…"));
                            std::thread::spawn(move || EVENTS.post(h, DONE, Event::Activated(activate(&m, &cancel))));
                        }
                    }
                    CANCEL => { if let Some(job) = &w.job { job.store(true, Ordering::Relaxed); } }
                    CLOSE if w.job.is_none() => unsafe { ShowWindow(h, 0); },
                    _ => {}
                }
                refresh(w);
            });
            0
        }
        DONE => {
            if let Some(event) = EVENTS.take() {
                WINDOW.with(|s| {
                    if let Some(w) = s.borrow_mut().as_mut() {
                        if let Event::Progress(bytes, total) = event {
                            let percent = bytes.saturating_mul(100).checked_div(total).unwrap_or(0).min(100);
                            set(w.status, &tf!("Скачивание: {}%", "Downloading: {}%", tw: "下載中：{}%", zh: "正在下载：{}%", percent));
                            return;
                        }
                        let cancelled = w.job.take().is_some_and(|j| j.load(Ordering::Relaxed));
                        if cancelled && matches!(event, Event::Inspected(_)) { set(w.status, &message(Error::Cancelled)); }
                        else {
                            match event {
                                Event::Inspected(Ok(a)) => {
                                    set(w.status, &format!("{} · {} · {} · {:.1} MB\n{}\n{}\n{}\nSHA-256: {}",
                                        a.repo, a.engine.adapter().name(), a.license, a.bytes as f64 / 1_000_000.0,
                                        tf!("Файл: {}", "File: {}", tw: "檔案：{}", zh: "文件：{}", a.file),
                                        tf!("Ревизия: {}", "Revision: {}", tw: "修訂版本：{}", zh: "修订版本：{}", a.revision),
                                        t!("Общедоступный · проверка модели после загрузки", "Public · model validation after download", tw: "公開 · 下載後驗證模型", zh: "公开 · 下载后验证模型"), a.sha256));
                                    w.artifact = Some(a);
                                }
                                Event::Installed(Ok(m)) => {
                                    set(w.status, &format!("{} · {}", m.artifact.repo,
                                        t!("Скачано", "Downloaded", tw: "已下載", zh: "已下载")));
                                    w.manifest = Some(m);
                                }
                                Event::Activated(Ok(())) => {
                                    set(w.status, t!("Модель выбрана", "Model selected", tw: "已選取模型", zh: "已选择模型"));
                                    let settings = unsafe { FindWindowW(wide("WinRustVoiceSettings").as_ptr(), std::ptr::null()) };
                                    if settings != 0 { unsafe { PostMessageW(settings, 0x8031, 0, 0); } }
                                }
                                Event::Inspected(Err(e)) | Event::Installed(Err(e)) | Event::Activated(Err(e)) => set(w.status, &message(e)),
                                Event::Progress(..) => unreachable!(),
                            }
                        }
                        refresh(w);
                    }
                });
            }
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}
unsafe fn create() -> Option<Window> {
    let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let class = wide("WinRustVoiceHuggingFace");
    register_class(class.as_ptr(), wnd, inst, application_icon(inst), 0);
    let d = unsafe { theme::GetDpiForSystem() }.max(96);
    let style = 0x00ca0000;
    let mut r = Rect { left: 0, top: 0, right: theme::scale(d, 708), bottom: theme::scale(d, 372) };
    unsafe { theme::AdjustWindowRectExForDpi(&mut r, style, 0, 0, d); }
    let h = unsafe { CreateWindowExW(0, class.as_ptr(), wide("Hugging Face").as_ptr(), style,
        i32::MIN, i32::MIN, r.right-r.left, r.bottom-r.top, 0, 0, inst, std::ptr::null_mut()) };
    if h == 0 { return None; }
    unsafe {
        theme::apply(h);
        control(h, "STATIC", 0, 200);
        let source = control(h, "EDIT", 0x00010080, SOURCE);
        SendMessageW(source, 0x00c5, 2048, 0);
        let inspect = control(h, "BUTTON", 0x0001000b, INSPECT);
        let status = control(h, "STATIC", 0, STATUS);
        let download = control(h, "BUTTON", 0x0001000b, DOWNLOAD);
        let apply = control(h, "BUTTON", 0x0001000b, USE);
        let cancel = control(h, "BUTTON", 0x0001000b, CANCEL);
        let close = control(h, "BUTTON", 0x0001000b, CLOSE);
        let w = Window { hwnd: h, source, status, inspect, download, apply, cancel, close,
            artifact: None, manifest: active(), job: None };
        layout(h);
        relabel(&w);
        refresh(&w);
        Some(w)
    }
}
pub fn show() {
    WINDOW.with(|s| {
        if s.borrow().is_none() {
            let w = unsafe { create() };
            *s.borrow_mut() = w;
        }
        let h = s.borrow().as_ref().map_or(0, |w| w.hwnd);
        if h != 0 { unsafe { ShowWindow(h, 5); SetForegroundWindow(h); } }
    });
}
