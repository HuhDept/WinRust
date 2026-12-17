//! Win+V without Explorer (#171): the bar listens to the clipboard and keeps the last texts and images copied;
//! Win+V lists them (pinned first) in a menu and the picked one is put back on the clipboard and pasted into the
//! window that had the focus. Pinned items survive restarts (pinned.txt, one per line: `T:<text>` / `I:<image>`);
//! the image files live in %LOCALAPPDATA%\WinRust\clip. Copies a password manager marks as private are not kept.
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::{
        BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, GetDC, GetDIBits, GetObjectW, HBITMAP,
        HGDIOBJ, ReleaseDC,
    },
    System::{DataExchange::*, Memory::*},
    UI::{
        Input::KeyboardAndMouse::*,
        Shell::DragQueryFileW,
        WindowsAndMessaging::*,
    },
};

const MAX: usize = 25;
const CF_UNICODETEXT: u32 = 13;
const CF_BITMAP: u32 = 2;
const CF_HDROP: u32 = 15;
const IMG_EXTS: [&str; 5] = ["gif", "png", "jpg", "jpeg", "bmp"];

#[derive(Clone, Debug, PartialEq)]
enum Item {
    Text(String),
    Img(String), // a file name in the clip store
}

thread_local! {
    static HIST: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
    static PINNED: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
}

fn clip_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("WinRust").join("clip")).unwrap_or_default()
}

fn pinned_file() -> PathBuf {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("topbar-taskband").join("pinned.txt")).unwrap_or_default()
}

fn ts() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Starts listening (WM_CLIPBOARDUPDATE comes to `bar`) and loads the pinned items.
pub unsafe fn init(bar: HWND) {
    AddClipboardFormatListener(bar);
    let f = pinned_file();
    if !f.as_os_str().is_empty() {
        PINNED.with_borrow_mut(|v| *v = load_pinned(&f));
    }
}

/// The newest copy goes on top; a repeat moves up instead of appearing twice. Files that fall out of the history
/// and are not pinned are deleted.
fn push(v: &mut Vec<Item>, it: Item) {
    if matches!(&it, Item::Text(s) if s.trim().is_empty()) {
        return;
    }
    v.retain(|x| *x != it);
    v.insert(0, it);
    let removed = if v.len() > MAX { v.split_off(MAX) } else { Vec::new() };
    for r in &removed {
        if !PINNED.with_borrow(|p| p.contains(r)) {
            drop_file(r);
        }
    }
}

fn drop_file(it: &Item) {
    if let Item::Img(n) = it {
        let _ = std::fs::remove_file(clip_dir().join(n));
    }
}

fn format(name: &str) -> u32 {
    let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe { RegisterClipboardFormatW(w.as_ptr()) }
}

/// One dropped file (browsers copy an image as its file plus a bitmap): keep it when it is a picture, copied into
/// the clip store so the history owns it.
unsafe fn drop_image(h: HANDLE) -> Option<String> {
    if DragQueryFileW(h, 0xFFFFFFFF, std::ptr::null_mut(), 0) != 1 {
        return None; // zero or several files: not a single image copy
    }
    let mut buf = vec![0u16; 32768];
    if DragQueryFileW(h, 0, buf.as_mut_ptr(), buf.len() as u32) == 0 {
        return None;
    }
    let p = String::from_utf16_lossy(&buf);
    let ext = Path::new(&p).extension()?.to_string_lossy().to_lowercase();
    if !IMG_EXTS.contains(&ext.as_str()) {
        return None;
    }
    let dir = clip_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let name = format!("img-{}.{}", ts(), ext);
    std::fs::copy(&p, dir.join(&name)).ok()?;
    Some(name)
}

/// A plain bitmap copy (screenshot, selected image): saved as a .bmp in the clip store.
/// shortcut: 64 MP cap, 32bpp only — bigger copies are skipped; raise if it ever bites
unsafe fn save_bitmap(h: HANDLE) -> Option<String> {
    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(h as HGDIOBJ, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _) == 0 {
        return None;
    }
    let (w, ht) = (bm.bmWidth, bm.bmHeight);
    if w <= 0 || ht <= 0 || w as u64 * ht as u64 > 64_000_000 {
        return None;
    }
    let dc = GetDC(std::ptr::null_mut());
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = ht; // bottom-up, as in a .bmp
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let mut px = vec![0u8; (w as u64 * ht as u64 * 4) as usize];
    let ok = GetDIBits(dc, h as HBITMAP, 0, ht as u32, px.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS) == ht;
    ReleaseDC(std::ptr::null_mut(), dc);
    if !ok {
        return None;
    }
    let dir = clip_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let name = format!("img-{}.bmp", ts());
    let off = (14 + std::mem::size_of::<BITMAPINFOHEADER>()) as u32;
    let mut f = Vec::with_capacity(off as usize + px.len());
    f.extend_from_slice(b"BM");
    f.extend_from_slice(&((off + px.len() as u32) as u32).to_le_bytes());
    f.extend_from_slice(&0u16.to_le_bytes());
    f.extend_from_slice(&0u16.to_le_bytes());
    f.extend_from_slice(&off.to_le_bytes());
    f.extend_from_slice(&std::mem::transmute::<BITMAPINFOHEADER, [u8; 40]>(bi.bmiHeader));
    f.extend_from_slice(&px);
    std::fs::write(dir.join(&name), f).ok()?;
    Some(name)
}

/// WM_CLIPBOARDUPDATE: keeps the new copy — a dropped image file wins, then text, then a plain bitmap —
/// unless the copying app asked clipboard history not to keep it.
pub unsafe fn on_update(bar: HWND) {
    let private = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "Clipboard Viewer Ignore"].iter().any(|f| IsClipboardFormatAvailable(format(f)) != 0);
    if private || OpenClipboard(bar) == 0 {
        return;
    }
    let drop = (IsClipboardFormatAvailable(CF_HDROP) != 0)
        .then(|| GetClipboardData(CF_HDROP))
        .filter(|h| !h.is_null())
        .and_then(|h| unsafe { drop_image(h) });
    let text = (IsClipboardFormatAvailable(CF_UNICODETEXT) != 0)
        .then(|| GetClipboardData(CF_UNICODETEXT))
        .filter(|h| !h.is_null())
        .and_then(|h| unsafe { read_text(h) })
        .filter(|s| !s.trim().is_empty());
    let bmp = (drop.is_none() && text.is_none() && IsClipboardFormatAvailable(CF_BITMAP) != 0)
        .then(|| GetClipboardData(CF_BITMAP))
        .filter(|h| !h.is_null())
        .and_then(|h| unsafe { save_bitmap(h) });
    CloseClipboard();
    let item = drop.map(Item::Img).or(text.map(Item::Text)).or(bmp.map(Item::Img));
    if let Some(it) = item {
        HIST.with_borrow_mut(|v| push(v, it));
    }
}

unsafe fn read_text(h: HANDLE) -> Option<String> {
    let p = GlobalLock(h as _) as *const u16;
    if p.is_null() {
        return None;
    }
    let n = (0..GlobalSize(h as _) / 2).take_while(|&i| *p.add(i) != 0).count();
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
    GlobalUnlock(h as _);
    Some(s)
}

pub unsafe fn set_text(bar: HWND, s: &str) -> bool {
    let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
    let g = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
    if g.is_null() {
        return false;
    }
    let p = GlobalLock(g) as *mut u16;
    std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
    GlobalUnlock(g);
    if OpenClipboard(bar) == 0 {
        GlobalFree(g);
        return false;
    }
    EmptyClipboard();
    let ok = !SetClipboardData(CF_UNICODETEXT, g as _).is_null(); // the clipboard owns the memory from here on
    CloseClipboard();
    if !ok {
        GlobalFree(g);
    }
    ok
}

/// The image back on the clipboard as a file drop (the animated part of a .gif survives).
/// shortcut: CF_HDROP only — an app that pastes bitmaps but not dropped files would get nothing; add CF_BITMAP via CreateDIBitmap if one matters
unsafe fn set_file(bar: HWND, name: &str) -> bool {
    let w: Vec<u16> = clip_dir().join(name).to_string_lossy().encode_utf16().chain([0]).collect();
    let g = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
    if g.is_null() {
        return false;
    }
    let p = GlobalLock(g) as *mut u16;
    std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
    GlobalUnlock(g);
    if OpenClipboard(bar) == 0 {
        GlobalFree(g);
        return false;
    }
    EmptyClipboard();
    let ok = !SetClipboardData(CF_HDROP, g as _).is_null();
    CloseClipboard();
    if !ok {
        GlobalFree(g);
    }
    ok
}

// ---------- pinned: one line per item, `T:` text (escaped) / `I:` image file name ----------

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn load_pinned(p: &Path) -> Vec<Item> {
    std::fs::read_to_string(p)
        .map(|s| {
            s.lines()
                .filter_map(|l| match l.split_once(':') {
                    Some(("T", r)) => Some(Item::Text(unesc(r))),
                    Some(("I", r)) => Some(Item::Img(r.to_string())),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn save_pinned(p: &Path, v: &[Item]) {
    let s = v
        .iter()
        .map(|i| match i {
            Item::Text(t) => format!("T:{}", esc(t)),
            Item::Img(n) => format!("I:{n}"),
        })
        .collect::<Vec<_>>()
        .join("\n");
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, s);
}

fn toggle_pin(all: &[Item], i: usize) {
    let Some(it) = all.get(i) else {
        return;
    };
    PINNED.with_borrow_mut(|p| {
        if let Some(pos) = p.iter().position(|x| x == it) {
            p.remove(pos);
        } else {
            p.insert(0, it.clone());
        }
        let f = pinned_file();
        if !f.as_os_str().is_empty() {
            save_pinned(&f, p);
        }
    });
}

fn clear_history() {
    let kept = PINNED.with_borrow(|p| {
        p.iter().filter_map(|i| match i {
            Item::Img(n) => Some(n.clone()),
            _ => None,
        }).collect::<Vec<_>>()
    });
    HIST.with_borrow_mut(|h| {
        for it in h.iter() {
            if let Item::Img(n) = it {
                if !kept.contains(n) {
                    let _ = std::fs::remove_file(clip_dir().join(n));
                }
            }
        }
        h.clear();
    });
}

// ---------- the menu ----------

fn label(it: &Item) -> String {
    match it {
        Item::Text(s) => {
            let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
            if one.chars().count() > 60 {
                format!("{}…", one.chars().take(60).collect::<String>())
            } else {
                one
            }
        }
        Item::Img(n) => format!("🖼 {n}"),
    }
}

unsafe fn paste(bar: HWND, target: HWND, it: &Item) {
    let ok = match it {
        Item::Text(s) => set_text(bar, s),
        Item::Img(n) => set_file(bar, n),
    };
    if ok && !target.is_null() {
        crate::force_fg(target);
        crate::keys(&[VK_CONTROL, b'V' as u16]);
    }
}

/// The manage-pinned menu: every item once, the pinned ones marked; the pick toggles its pin.
fn manage_menu(cx: i32, all: Vec<Item>, pinned: Vec<Item>) {
    let items = all
        .iter()
        .map(|it| crate::fly::MItem::new(if pinned.contains(it) { format!("📌 {}", label(it)) } else { label(it) }))
        .collect();
    crate::fly::menu(cx, None, items, move |i| toggle_pin(&all, i));
}

/// Win+V: the panel's history tab; the pick is pasted into the window that was in front, the hover pin toggles the item's pin.
pub unsafe fn show(bar: HWND, cx: i32) {
    let (items, pick, state, toggle) = build(bar, cx, GetForegroundWindow());
    crate::fly::clip_open(items, pick);
    crate::fly::menu_pin(state, toggle);
}

/// The panel's rows plus the closures that drive them, built from the live pinned/history state.
/// Rebuilt after every pin toggle so the panel reflects the change without closing.
unsafe fn build(bar: HWND, cx: i32, target: HWND) -> (Vec<crate::fly::MItem>, Box<dyn FnOnce(usize)>, Box<dyn Fn(usize) -> Option<bool>>, Box<dyn FnMut(usize)>) {
    let pinned = PINNED.with_borrow(|v| v.clone());
    let hist = HIST.with_borrow(|v| v.clone());
    let all: Vec<Item> = pinned.iter().cloned().chain(hist.iter().filter(|h| !pinned.contains(h)).cloned()).collect();
    let (n_pin, n_hist) = (pinned.len(), hist.len());
    let empty = n_pin == 0 && n_hist == 0;
    // one list, pinned first: a pinned row is the one carrying an always-visible pin at its right end
    let mut items: Vec<crate::fly::MItem> = Vec::new();
    for it in &pinned {
        items.push(crate::fly::MItem::new(label(it)));
    }
    for it in &hist {
        items.push(crate::fly::MItem::new(label(it)));
    }
    // the action rows' own indices, so the pick needs no off-by-one arithmetic on the tail
    let mut idx_manage: Option<usize> = None;
    let mut idx_clear: Option<usize> = None;
    if empty {
        items.push(crate::fly::MItem::new(winrust_common::t!("Буфер обмена пуст: скопируйте текст", "The clipboard history is empty: copy some text", ja: "クリップボードの履歴は空です。テキストをコピーしてください", pt: "O histórico da área de transferência está vazio: copie um texto", zh: "剪贴板历史为空：请复制一些文本")));
    }
    if !all.is_empty() {
        items.push(crate::fly::MItem::new("").sep());
        idx_manage = Some(items.len());
        items.push(crate::fly::MItem::new(winrust_common::t!("Управлять закреплёнными…", "Manage pinned…", ja: "ピン留めを管理…", pt: "Gerenciar fixados…", zh: "管理固定项…")));
    }
    if n_hist > 0 {
        idx_clear = Some(items.len());
        items.push(crate::fly::MItem::new(winrust_common::t!("Очистить всё", "Clear all", ja: "すべてクリア", pt: "Limpar tudo", zh: "全部清除")).sep().danger());
    }
    let pick_all = all.clone();
    let toggle_all = all.clone(); // the pick and the pin-toggle closures each take their own copy
    let pick: Box<dyn FnOnce(usize)> = Box::new(move |i| {
        if let Some(it) = pinned.get(i) {
            return paste(bar, target, it);
        }
        let j = i - n_pin;
        if (0..n_hist).contains(&j) {
            return paste(bar, target, &hist[j]);
        }
        if Some(i) == idx_manage {
            return manage_menu(cx, pick_all.clone(), pinned.clone());
        }
        if Some(i) == idx_clear {
            return clear_history();
        }
    });
    // the pin is only shown (always, filled) on the pinned rows; the pin zone — and thus the toggle — only exists there
    let state: Box<dyn Fn(usize) -> Option<bool>> = Box::new(move |i| (i < n_pin).then_some(true));
    let toggle: Box<dyn FnMut(usize)> = Box::new(move |i| {
        if i < n_pin {
            toggle_pin(&toggle_all, i);
            // the rows and pin state above are snapshots: rebuild them in place, or the toggle looks like a no-op
            let (items, pick, state, toggle) = build(bar, cx, target);
            crate::fly::clip_refresh(items, pick, state, toggle);
        }
    });
    (items, pick, state, toggle)
}

#[cfg(test)]
mod tests {
    #[test]
    fn history_keeps_newest_first_without_repeats() {
        let mut v = vec![];
        for s in ["a", "b", "a", " ", "c"] {
            super::push(&mut v, super::Item::Text(s.to_string()));
        }
        assert_eq!(v, vec![super::Item::Text("c".into()), super::Item::Text("a".into()), super::Item::Text("b".into())]);
        for i in 0..40u32 {
            super::push(&mut v, super::Item::Text(i.to_string()));
        }
        assert_eq!((v.len(), &v[0]), (25, &super::Item::Text("39".into())));
        assert_eq!(super::label(&super::Item::Text("x\n  y\tz".into())), "x y z");
        assert!(super::label(&super::Item::Text("й".repeat(100))).ends_with('…'));
        assert_eq!(super::label(&super::Item::Img("img-1.gif".into())), "🖼 img-1.gif");
    }

    #[test]
    fn escape_round_trips_newlines_and_backslashes() {
        for s in ["plain", "line1\nline2", "back\\slash", "mix\n\\end\r"] {
            assert_eq!(super::unesc(&super::esc(s)), s);
        }
    }

    #[test]
    fn pinned_round_trips_through_the_file() {
        let p = std::env::temp_dir().join(format!("winrust-hist-test-{}", std::process::id()));
        let v = vec![super::Item::Text("a\nb".into()), super::Item::Img("img-1.gif".into()), super::Item::Text("c\\d".into())];
        super::save_pinned(&p, &v);
        assert_eq!(super::load_pinned(&p), v);
        let _ = std::fs::remove_file(&p);
        assert_eq!(super::load_pinned(&p), Vec::<super::Item>::new()); // a missing file is an empty list
    }
}
