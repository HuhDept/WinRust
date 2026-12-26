//! Office's registered local-server previewers, isolated from the browser's
//! message loop. The COM interface and file stream both belong to the STA worker.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::sync::{Arc, atomic::AtomicBool};
use windows::{core::{GUID, Interface, PCWSTR, Result}, Win32::{
    Foundation::{HWND as Hwnd, RECT as Bounds},
    System::Com::{CoCreateInstance, CLSCTX_LOCAL_SERVER, STGM_READ, STGM_SHARE_DENY_NONE},
    UI::Shell::{IPreviewHandler, SHCreateStreamOnFileEx, PropertiesSystem::{IInitializeWithFile, IInitializeWithStream}},
}};

mod reader;

pub(super) const DONE: u32 = WM_APP + 128;
pub(super) const LIMIT: usize = 14;

pub(super) struct Document {
    pub path: PathBuf,
    id: GUID,
    pub kind: &'static str,
    pub fallback: Option<web::Document>,
}

fn handler(ext: &str) -> Option<(GUID, &'static str)> {
    let (id, name) = match ext {
        "doc" | "dot" | "docx" | "docm" | "dotx" | "odt" => (0x84f66100_ff7c_4fb4_b0c0_02cd7fb668fe, "Word"),
        "xls" | "xlsx" | "xlsm" | "xlsb" | "xltx" | "ods" => (0x00020827_0000_0000_c000_000000000046, "Excel"),
        "ppt" | "pps" | "pptx" | "pptm" | "ppsx" | "odp" => (0x65235197_874b_4a07_bdc5_e65ea825b718, "PowerPoint"),
        "rtf" => (0xa42c2ccb_67d3_46fa_abe6_7d2f3488c7a3, "RTF"),
        _ => return None,
    };
    Some((GUID::from_u128(id), name))
}

pub(super) fn document(path: &Path, ext: &str) -> Option<Document> {
    let (id, kind) = handler(ext)?;
    let fallback = if matches!(ext, "docx" | "docm" | "xlsx" | "xlsm" | "pptx" | "pptm" | "ppsx" | "dotx" | "xltx") {
        let rich = reader::render(path, kind);
        let original = exact::File::open(path).ok().and_then(|f| text::office(f, ext));
        match (rich, original) {
            (Some(html), original) => Some(web::Document { original: original.unwrap_or_else(|| text::Text {
                body: kind.to_owned(), encoding: kind, cut: false,
            }), html, kind }),
            (None, Some(original)) => {
                let html = format!("<style>body{{font:15px/1.6 'Segoe UI';color:#18202a;background:white;padding:8px;white-space:pre-wrap}}</style>{}",
                    original.body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"));
                Some(web::Document { original, html, kind })
            }
            _ => None,
        }
    } else { None };
    Some(Document { path: path.into(), id, kind, fallback })
}

struct Host { hwnd: isize, live: Arc<AtomicBool>, seq: u64 }
thread_local! {
    static CURRENT: RefCell<Option<Host>> = const { RefCell::new(None) };
    static READER: Cell<bool> = const { Cell::new(false) };
    static ID: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn reader() -> bool { READER.get() }

pub(super) unsafe fn toggle(h: HWND) {
    if reader() {
        web::hide();
        ShowWindow(edit(), SW_HIDE);
        show(h);
    } else {
        fallback(h);
    }
    InvalidateRect(h, ptr::null(), 0);
}

pub(super) unsafe fn hide(h: HWND) {
    KillTimer(h, LIMIT);
    READER.set(false);
    if let Some(host) = CURRENT.take() {
        host.live.store(false, Ordering::Release);
        ShowWindow(host.hwnd as HWND, SW_HIDE);
    }
}

pub(super) unsafe fn resize(h: HWND) {
    let hwnd = CURRENT.with_borrow(|slot| slot.as_ref().map(|host| host.hwnd));
    if let Some(hwnd) = hwnd {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let b = paint::body_area(r);
        MoveWindow(hwnd as HWND, b.left, b.top, (b.right - b.left).max(0), (b.bottom - b.top).max(0), 1);
    }
}

pub(super) unsafe fn show(h: HWND) {
    let Some((id, path)) = BODY.with_borrow(|b| match b {
        Content::Office(d) => Some((d.id, d.path.clone())), _ => None,
    }) else { return; };
    READER.set(false);
    let seq = ID.get().wrapping_add(1);
    ID.set(seq);
    let hwnd = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
        0, 0, 1, 1, h, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null()) as isize;
    if hwnd == 0 { return fallback(h); }
    let live = Arc::new(AtomicBool::new(true));
    CURRENT.set(Some(Host { hwnd, seq, live: live.clone() }));
    resize(h);
    SetTimer(h, LIMIT, 8500, None);
    let parent = h as isize;
    std::thread::spawn(move || {
        use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
        let initialized = OleInitialize(None).is_ok();
        let result = if initialized && live.load(Ordering::Acquire) { open(hwnd, id, &path).ok() } else { None };
        if live.load(Ordering::Acquire) {
            PostMessageW(parent as HWND, DONE, seq as usize, result.is_some() as isize);
        }
        if let Some(handler) = result {
            let mut last = bounds(hwnd);
            while live.load(Ordering::Acquire) && IsWindow(hwnd as HWND) != 0 {
                let area = bounds(hwnd);
                if area.right != last.right || area.bottom != last.bottom {
                    let _ = handler.SetRect(&area);
                    last = area;
                }
                MsgWaitForMultipleObjectsEx(0, ptr::null(), 65, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                let mut m = MSG::default();
                while PeekMessageW(&mut m, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            let _ = handler.Unload();
        }
        if initialized { OleUninitialize(); }
        if GetParent(hwnd as HWND) == parent as HWND { PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0); }
    });
}

unsafe fn bounds(hwnd: isize) -> Bounds {
    let mut r = RECT::default();
    GetClientRect(hwnd as HWND, &mut r);
    Bounds { left: 0, top: 0, right: r.right, bottom: r.bottom }
}

unsafe fn open(hwnd: isize, id: GUID, path: &Path) -> Result<IPreviewHandler> {
    let preview: IPreviewHandler = CoCreateInstance(&id, None, CLSCTX_LOCAL_SERVER)?;
    let wide: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).chain(Some(0)).collect();
    if let Ok(stream) = preview.cast::<IInitializeWithStream>() {
        let input = SHCreateStreamOnFileEx(PCWSTR(wide.as_ptr()), STGM_READ.0 | STGM_SHARE_DENY_NONE.0, 0, false, None)?;
        stream.Initialize(&input, STGM_READ.0)?;
    } else {
        preview.cast::<IInitializeWithFile>()?.Initialize(PCWSTR(wide.as_ptr()), STGM_READ.0)?;
    }
    preview.SetWindow(Hwnd(hwnd as HWND), &bounds(hwnd))?;
    preview.DoPreview()?;
    Ok(preview)
}

pub(super) unsafe fn ready(h: HWND, seq: u64, ok: bool) {
    let hwnd = CURRENT.with_borrow(|c| c.as_ref().filter(|v| v.seq == seq).map(|v| v.hwnd));
    if let Some(hwnd) = hwnd {
        KillTimer(h, LIMIT);
        if ok { resize(h); ShowWindow(hwnd as HWND, SW_SHOWNOACTIVATE); }
        else { fallback(h); }
    }
}

pub(super) unsafe fn fallback(h: HWND) {
    hide(h);
    let has_reader = BODY.with_borrow(|body| match body {
        Content::Office(doc) => Some(doc.fallback.is_some()),
        _ => None,
    });
    if let Some(available) = has_reader {
        if available {
            READER.set(true);
            web::present(h, false);
        } else {
            BODY.set(Content::Message(t!("Нет предпросмотра", "No preview available", ar: "المعاينة غير متوفرة", de: "Keine Vorschau verfügbar", ja: "プレビューできません", pt: "Prévia indisponível", zh: "无法预览", cs: "Náhled není k dispozici", es: "Vista previa no disponible", fr: "Aperçu indisponible", tr: "Önizleme yok", tw: "無法預覽", ko: "미리 보기 없음", uk: "Попередній перегляд недоступний")));
        }
        InvalidateRect(h, ptr::null(), 0);
    }
}
