//! The icons of the rows: that of the type at once, without the disk, and the own one of a program or a folder later, from a thread.
use super::*;
use std::{collections::HashMap, sync::{Arc, atomic::{AtomicUsize, Ordering::Relaxed}, mpsc::{self, Receiver, Sender, TryRecvError}}};
use windows_sys::Win32::{Storage::FileSystem::*, System::Com::*, UI::Shell::*};
use winrust_common::drives::{own_icon, small_icons};

const NETWORK: u32 = 4; // DRIVE_REMOTE
const CLOUD: u32 = FILE_ATTRIBUTE_OFFLINE|FILE_ATTRIBUTE_RECALL_ON_OPEN|FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS; // reading one would download it

/// What the thread is asked and answers with; both have the number of the folder they are about.
struct Thread { ask: Sender<(usize, PathBuf)>, found: Receiver<(usize, String, i32)> }

#[derive(Default)]
pub(super) struct Icons {
    types: RefCell<HashMap<String, i32>>, // by ending; "\\" = a folder
    own: RefCell<HashMap<String, Option<i32>>>, // by name, in the open folder; None: asked for
    folder: Arc<AtomicUsize>, // its number
    dir: RefCell<Option<PathBuf>>, // None: nothing in it is asked for its icon
    thread: RefCell<Option<Thread>>,
}

fn general(name: &str, attrs: u32) -> i32 {
    small_icons();
    let mut info = SHFILEINFOW::default();
    let list = unsafe { SHGetFileInfoW(w(name).as_ptr(), attrs, &mut info, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX|SHGFI_SMALLICON|SHGFI_USEFILEATTRIBUTES) };
    if list == 0 { -1 } else { info.iIcon }
}

impl Icons {
    /// Another folder is open: what the thread has not read yet is dropped. An elevated program never lets the handlers of
    /// other programs run in it, and a share may not answer.
    pub(super) unsafe fn enter(&self, dir: &Path) {
        self.folder.fetch_add(1, Relaxed);
        self.own.borrow_mut().clear();
        let root = dir.ancestors().last().unwrap_or(dir);
        let local = !dir.to_string_lossy().starts_with(r"\\") && GetDriveTypeW(w(&root.to_string_lossy()).as_ptr()) != NETWORK;
        self.dir.replace((local && !winrust_common::launch::elevated()).then(|| dir.into()));
    }

    fn of_type(&self, r: &Row, ending: String) -> i32 {
        let key = if r.dir { "\\".into() } else { ending };
        if let Some(&i) = self.types.borrow().get(&key) { return i; }
        let icon = if r.dir { general("x", FILE_ATTRIBUTE_DIRECTORY) } else { general(&format!("x.{key}"), FILE_ATTRIBUTE_NORMAL) };
        self.types.borrow_mut().insert(key, icon);
        icon
    }

    fn ask(&self, window: HWND, name: &str) {
        let Some(path) = self.dir.borrow().as_ref().map(|d| d.join(name)) else { return };
        self.own.borrow_mut().insert(name.into(), None);
        let mut thread = self.thread.borrow_mut();
        let thread = thread.get_or_insert_with(|| {
            let ((ask, asked), (tell, found)) = (mpsc::channel(), mpsc::channel());
            let (window, folder) = (window as isize, self.folder.clone());
            let _ = std::thread::Builder::new().spawn(move || unsafe { read(window, &folder, &asked, &tell) }); // without one the general icons stay
            Thread { ask, found }
        });
        let _ = thread.ask.send((self.folder.load(Relaxed), path));
    }
}

/// The thread: the icon asked for last first, that row is on screen. It ends with the window's `Sender`.
unsafe fn read(window: isize, folder: &AtomicUsize, asked: &Receiver<(usize, PathBuf)>, tell: &Sender<(usize, String, i32)>) {
    let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
    let mut waiting = Vec::new();
    loop {
        match if waiting.is_empty() { asked.recv().map_err(|_| TryRecvError::Disconnected) } else { asked.try_recv() } {
            Ok(job) => { waiting.push(job); continue; }
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => {}
        }
        let Some((n, path)) = waiting.pop() else { continue };
        if n != folder.load(Relaxed) { continue; }
        let icon = own_icon(&w(&path.to_string_lossy()));
        if let Some(name) = path.file_name().filter(|_| icon >= 0) && tell.send((n, name.to_string_lossy().into_owned(), icon)).is_ok() { PostMessageW(window as _, ICONS, 0, 0); }
    }
    if com { CoUninitialize(); }
}

/// The icon of a row in the system's list. `ask`: it is being painted, so its own icon is worth reading.
pub(super) fn of(v: &View, r: &Row, ask: bool) -> i32 {
    let s = &v.list.icons;
    if let Some(d) = &r.drive { return d.sys; }
    let ending = r.name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
    // a folder with an icon of its own is marked read-only or system
    let own = if r.dir { r.attrs & (FILE_ATTRIBUTE_READONLY|FILE_ATTRIBUTE_SYSTEM) != 0 } else { matches!(&*ending, "exe" | "lnk" | "ico" | "url" | "scr") };
    if own && r.attrs & CLOUD == 0 {
        let known = s.own.borrow().get(&r.name).copied();
        match known {
            Some(Some(icon)) => return icon,
            None if ask => s.ask(v.hwnd.get(), &r.name),
            _ => {}
        }
    }
    s.of_type(r, ending)
}

/// ICONS: takes the icons the thread has found.
pub(crate) unsafe fn icons_ready(v: &View) {
    let (s, list) = (&v.list, v.control(LIST));
    let found: Vec<(String, i32)> = s.icons.thread.borrow().iter().flat_map(|t| t.found.try_iter()).filter(|f| f.0 == s.icons.folder.load(Relaxed)).map(|f| (f.1, f.2)).collect();
    if found.is_empty() { return; }
    let top = SendMessageW(list, LVM_GETTOPINDEX, 0, 0) as usize;
    for i in top..=top+SendMessageW(list, LVM_GETCOUNTPERPAGE, 0, 0) as usize {
        if s.row(i, |r| found.iter().any(|f| f.0 == r.name)) == Some(true) { redraw(list, i as i32); }
    }
    s.icons.own.borrow_mut().extend(found.into_iter().map(|(name, icon)| (name, Some(icon))));
}
