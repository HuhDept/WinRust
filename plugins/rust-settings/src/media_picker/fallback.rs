//! Recovery browser for machines without IFileOpenDialog. Keep file metadata and
//! network directory reads off the UI thread, including typed paths.
use super::*;
use std::{cell::Cell, path::{Path, PathBuf}, sync::mpsc};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED};
use winrust_common::ui;
mod view;

const ADDRESS: i32 = 11;
const LIST: i32 = 12;
const BACK: i32 = 13;
const UP: i32 = 14;
const TIMER: usize = 44;

struct Entry { name: String, folder: bool }
enum ResultPath { Dir(Vec<Entry>), File, Failed }
struct Browser {
    kind: Media,
    folder: RefCell<PathBuf>,
    start: PathBuf,
    entries: RefCell<Vec<Entry>>,
    history: RefCell<Vec<PathBuf>>,
    pending: RefCell<Option<mpsc::Receiver<(PathBuf, ResultPath, bool)>>>,
    chosen: RefCell<Option<String>>,
    status: Cell<&'static str>,
    theme: Theme,
    brushes: [HBRUSH; 3],
    fonts: Cell<[isize; 7]>,
    dpi: Cell<i32>,
    rows: Cell<i32>,
    drag: Cell<Option<i32>>,
}

impl Drop for Browser {
    fn drop(&mut self) {
        unsafe {
            for brush in self.brushes { DeleteObject(brush); }
            for f in self.fonts.take() { if f != 0 { DeleteObject(f as _); } }
        }
    }
}

fn accepts(path: &Path, filter: &str) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else { return false };
    filter.split(';').any(|pattern| pattern.strip_prefix("*.").is_some_and(|s| ext.eq_ignore_ascii_case(s)))
}

fn read(path: &Path, kind: Media) -> ResultPath {
    let spec = kind.filter();
    let filter = spec.split_once('\0').map_or("", |(_, pattern)| pattern);
    if !path.is_dir() {
        return if accepts(path, filter) && path.is_file() { ResultPath::File } else { ResultPath::Failed };
    }
    let Ok(dir) = std::fs::read_dir(path) else { return ResultPath::Failed };
    let mut items = Vec::new();
    for item in dir.flatten() {
        let Some(name) = item.file_name().to_str().map(str::to_owned) else { continue };
        let Ok(ty) = item.file_type() else { continue };
        let folder = ty.is_dir() || (ty.is_symlink() && item.path().is_dir());
        if folder || accepts(Path::new(&name), filter) { items.push(Entry { name, folder }); }
    }
    items.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase()));
    ResultPath::Dir(items)
}

fn initial(kind: Media) -> PathBuf {
    let (folder, _) = kind.location();
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\"));
    unsafe {
        let Ok(p) = Shell::SHGetKnownFolderPath(&folder, Shell::KF_FLAG_DONT_VERIFY, None) else { return home };
        let result = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0.cast()));
        result.unwrap_or(home)
    }
}

pub(super) fn choose(owner: HWND, kind: Media) -> Option<String> {
    choose_at(owner, kind, initial(kind))
}

fn choose_at(owner: HWND, kind: Media, start: PathBuf) -> Option<String> {
    let theme = theme();
    unsafe {
        let b = Browser {
            kind, start, folder: Default::default(), history: Default::default(), entries: Default::default(),
            pending: Default::default(), chosen: Default::default(), status: Cell::new(""), theme,
            brushes: [theme.bg, theme.field(), theme.group()].map(|c| CreateSolidBrush(c)),
            fonts: Default::default(), dpi: Cell::new(96), rows: Cell::new(8), drag: Default::default(),
        };
        let result = DialogBoxParamW(GetModuleHandleW(null()), 204 as _, owner, Some(dialog), (&raw const b) as isize);
        if result == 1 { b.chosen.take() } else { None }
    }
}

unsafe fn navigate(h: HWND, b: &Browser, path: PathBuf, back: bool) {
    unsafe {
        let (tx, rx) = mpsc::channel();
        let kind = b.kind;
        let task = move || {
            let result = read(&path, kind);
            let _ = tx.send((path, result, back));
        };
        if SetTimer(h, TIMER, 60, None) == 0 || std::thread::Builder::new().spawn(task).is_err() {
            KillTimer(h, TIMER);
            b.status.set(view::failed());
            InvalidateRect(h, null(), 0);
            return;
        }
        b.pending.replace(Some(rx));
        b.status.set(view::loading());
        for id in [UP, BACK, LIST, IDOK] { EnableWindow(GetDlgItem(h,id),0); }
        EnableWindow(ui::edit_field(h, ADDRESS),0);
        InvalidateRect(h, null(), 0);
    }
}

unsafe fn complete(h: HWND, b: &Browser) {
    unsafe {
        let Some(answer) = b.pending.borrow().as_ref().map(mpsc::Receiver::try_recv) else { return };
        if matches!(answer, Err(mpsc::TryRecvError::Empty)) { return; }
        KillTimer(h, TIMER);
        b.pending.take();
        let field = ui::edit_field(h, ADDRESS);
        let list = GetDlgItem(h, LIST);
        let mut ok = false;
        match answer {
            Ok((path, ResultPath::File, _)) => {
                b.chosen.replace(Some(path.to_string_lossy().into_owned()));
                EndDialog(h,1);
                return;
            }
            Ok((path, ResultPath::Dir(entries), back)) => {
                ok = true;
                let old = b.folder.replace(path.clone());
                if back { b.history.borrow_mut().pop(); }
                else if !old.as_os_str().is_empty() && old != path { b.history.borrow_mut().push(old); }
                SetWindowTextW(field, wide(&path.to_string_lossy()).as_ptr());
                SendMessageW(field, EM_SETSEL, usize::MAX, -1);
                SendMessageW(list, WM_SETREDRAW, 0, 0);
                SendMessageW(list, LB_RESETCONTENT, 0, 0);
                for e in &entries { SendMessageW(list, LB_ADDSTRING, 0, wide(&e.name).as_ptr() as _); }
                b.entries.replace(entries);
                SendMessageW(list, WM_SETREDRAW, 1, 0);
                ShowWindow(list, if b.entries.borrow().is_empty() { SW_HIDE } else { SW_SHOWNA });
                b.status.set("");
            }
            _ => {
                b.status.set(view::failed());
                let current = b.folder.borrow().clone();
                let retry = if current.as_os_str().is_empty() { std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default() } else { current };
                SetWindowTextW(field,wide(&retry.to_string_lossy()).as_ptr());
            }
        }
        for c in [field, list] { EnableWindow(c,1); }
        update_action(h,b);
        EnableWindow(GetDlgItem(h,BACK), (!b.history.borrow().is_empty()) as _);
        EnableWindow(GetDlgItem(h,UP), b.folder.borrow().parent().is_some() as _);
        InvalidateRect(h,null(),1);
        InvalidateRect(list,null(),1);
        SetFocus(if ok && IsWindowVisible(list) != 0 { list } else { field });
    }
}

unsafe fn address(h: HWND) -> PathBuf {
    unsafe {
        let field = ui::edit_field(h,ADDRESS);
        let mut value = vec![0u16; GetWindowTextLengthW(field).clamp(0,32767) as usize+1];
        let n = GetWindowTextW(field,value.as_mut_ptr(),value.len() as i32);
        PathBuf::from(String::from_utf16_lossy(&value[..n as usize]).trim().trim_matches('"'))
    }
}

unsafe fn update_action(h: HWND, b: &Browser) {
    unsafe {
        let path = address(h);
        let selected = SendDlgItemMessageW(h,LIST,LB_GETCURSEL,0,0) >= 0;
        let ready = !path.as_os_str().is_empty() && (selected || path != *b.folder.borrow() || matches!(b.kind,Media::Folder));
        EnableWindow(GetDlgItem(h,IDOK),ready as _);
    }
}

unsafe fn activate(h: HWND, b: &Browser, enter: bool) {
    unsafe {
        let typed = address(h);
        let current = b.folder.borrow().clone();
        if !enter && !typed.as_os_str().is_empty() && typed != current {
            let path = current.join(typed);
            if path.is_absolute() { navigate(h,b,path,false); }
            else { b.status.set(view::failed()); InvalidateRect(h,null(),0); }
            return;
        }
        let selected = SendDlgItemMessageW(h,LIST,LB_GETCURSEL,0,0) as usize;
        let path = b.entries.borrow().get(selected).map(|entry| current.join(&entry.name));
        if matches!(b.kind,Media::Folder) && !enter && !current.as_os_str().is_empty() {
            b.chosen.replace(Some(path.unwrap_or(current).to_string_lossy().into_owned()));
            EndDialog(h,1);
        } else if let Some(p) = path {
            navigate(h,b,p,false);
        }
    }
}

unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(h,GWLP_USERDATA,lp);
            let b = &*(lp as *const Browser);
            view::init(h,b);
            ShowWindow(GetDlgItem(h,LIST), SW_HIDE);
            navigate(h,b,b.start.clone(),false);
            SetFocus(GetDlgItem(h, IDCANCEL));
            return 0;
        }
        let Some(b) = (GetWindowLongPtrW(h,GWLP_USERDATA) as *const Browser).as_ref() else { return 0 };
        match msg {
            WM_TIMER if wp == TIMER => complete(h,b),
            WM_COMMAND => match ((wp & 65535) as i32,(wp >> 16) as u32) {
                (IDCANCEL,_) => { EndDialog(h,0); }
                _ if b.pending.borrow().is_some() => {}
                (UP,_) => {
                    let path = b.folder.borrow().parent().map(Path::to_path_buf);
                    if let Some(p) = path { navigate(h,b,p,false); }
                }
                (BACK,_) => {
                    let path = b.history.borrow().last().cloned();
                    if let Some(p) = path { navigate(h,b,p,true); }
                }
                (IDOK,_) => activate(h,b,false),
                (LIST,LBN_DBLCLK) => activate(h,b,true),
                (LIST,LBN_SETFOCUS | LBN_KILLFOCUS | LBN_SELCHANGE) | (ADDRESS,EN_SETFOCUS | EN_KILLFOCUS | EN_CHANGE) => {
                    update_action(h,b);
                    InvalidateRect(h,null(),0);
                    InvalidateRect(GetDlgItem(h,LIST),null(),0);
                }
                _ => return 0,
            },
            WM_CLOSE => { EndDialog(h,0); }
            WM_DPICHANGED if lp != 0 => view::place(h,b,&*(lp as *const RECT),(wp & 65535) as i32),
            WM_PAINT => view::paint(h,b),
            WM_DRAWITEM if lp != 0 => view::item(h,b,&*(lp as *const DRAWITEMSTRUCT)),
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if !view::pointer(h,b,msg,lp) { return 0; }
            }
            WM_CTLCOLORDLG => return b.brushes[0] as _,
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
                let edit = lp as HWND == ui::edit_field(h,ADDRESS);
                SetTextColor(wp as _,b.theme.fg);
                SetBkColor(wp as _,if edit { b.theme.field() } else { b.theme.group() });
                return b.brushes[if edit {1} else {2}] as _;
            }
            _ => return 0,
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_uses_the_native_picker_filters_and_folder_mode_never_lists_files() {
        let allowed = |kind: Media, path: &str| accepts(Path::new(path),kind.filter().split_once('\0').map_or("", |(_,s)| s));
        assert!(allowed(Media::Picture,"FILE.JPEG"));
        assert!(allowed(Media::StartIcon,"badge.ICO"));
        assert!(!allowed(Media::StartIcon,"file.mp4"));
        assert!(!allowed(Media::Video,"file.png"));
        assert!(allowed(Media::Video,"clip.Mp4"));
        assert!(!allowed(Media::Picture,"file.png.exe"));
        assert!(!allowed(Media::Folder,"clip.Mp4"));
    }
    #[test]
    #[ignore = "Interactive recovery dialog, never applies the chosen path"]
    fn review_browser() {
        let _ = winrust_common::dpi::per_monitor_aware_v2();
        let kind = match std::env::var("WINRUST_REVIEW_MEDIA").as_deref() {
            Ok("folder") => Media::Folder, Ok("video") => Media::Video, _ => Media::Picture,
        };
        unsafe {
            use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusShutdown, GdiplusStartupInput};
            let mut token = 0;
            let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
            GdiplusStartup(&mut token,&input,null_mut());
            let start = std::env::var_os("WINRUST_REVIEW_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows\Web\Wallpaper"));
            let _ = choose_at(null_mut(),kind,start);
            if token != 0 { GdiplusShutdown(token); }
        }
    }
}
