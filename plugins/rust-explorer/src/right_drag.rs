//! The menu belongs to the destination. A right drag must never silently use
//! the left-button default when the user dismisses it or the target vanishes.
use super::*;
use std::{cell::Cell, os::windows::{ffi::OsStrExt, fs::{symlink_dir, symlink_file}}};
use windows::{core::{Interface, PCWSTR}, Win32::{
    Foundation::POINTL,
    System::{Com::*, Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE},
        SystemServices::{MK_RBUTTON, MODIFIERKEYS_FLAGS}},
    UI::Shell::{IShellLinkW, SHCreateStreamOnFileEx, ShellLink},
}};

// Preserve the input mask from DragEnter, not the single feedback effect.
// Once observed, a right drag stays one until Drop or DragLeave.
#[derive(Default)]
pub(super) struct Gesture {
    allowed: Cell<DROPEFFECT>,
    right: Cell<bool>,
}

impl Gesture {
    pub fn begin(&self, keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT, marked: impl FnOnce() -> bool) {
        self.allowed.set(allowed);
        self.right.set(keys.0 & MK_RBUTTON.0 != 0 || marked());
    }

    pub fn observe(&self, keys: MODIFIERKEYS_FLAGS) {
        if keys.0 & MK_RBUTTON.0 != 0 { self.right.set(true); }
    }

    pub fn active(&self) -> bool { self.right.get() }

    pub fn take(&self) -> Option<DROPEFFECT> {
        let allowed = self.allowed.take();
        self.right.take().then_some(allowed)
    }

    pub fn offer(&self, usual: DROPEFFECT) -> DROPEFFECT {
        if !self.active() || usual == DROPEFFECT_NONE { return usual; }
        let allowed = self.allowed.get();
        [usual, DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_LINK].into_iter()
            .find(|e| allowed.0 & e.0 != 0).unwrap_or(DROPEFFECT_NONE)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Link { Shortcut, Hard, Symbolic }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action { Move, Copy, Link(Link) }

impl Action {
    fn effect(self) -> DROPEFFECT {
        match self {
            Self::Move => DROPEFFECT_MOVE,
            Self::Copy => DROPEFFECT_COPY,
            Self::Link(_) => DROPEFFECT_LINK,
        }
    }
}

fn valid(paths: &[PathBuf], dir: &Path) -> bool {
    let absolute = |p: &Path| p.is_absolute() && !p.components().any(|c| c == std::path::Component::ParentDir);
    !paths.is_empty() && absolute(dir) && !is_bin(dir) && paths.iter().all(|p| {
        absolute(p) && p.file_name().is_some() && recycle::bin_item(p).is_none()
            && !dir.ancestors().any(|a| {
                let (a, b) = (a.as_os_str(), p.as_os_str());
                if a.is_ascii() && b.is_ascii() { a.eq_ignore_ascii_case(b) } else { pins::same_path(Path::new(a), p) }
            })
    })
}

fn actions(paths: &[PathBuf], dir: &Path, allowed: DROPEFFECT) -> Option<[bool; 5]> {
    if !valid(paths, dir) { return None; }
    let links = allowed.0 & DROPEFFECT_LINK.0 != 0 && !jobs::busy();
    let hard = links && paths.iter().all(|p| jobs::same_volume(p, dir) && fs::symlink_metadata(p).is_ok_and(|m| m.is_file()));
    let moving = allowed.0 & DROPEFFECT_MOVE.0 != 0 && paths.iter().all(|p| !p.parent().is_some_and(|a| pins::same_path(a, dir)));
    let enabled = [moving, allowed.0 & DROPEFFECT_COPY.0 != 0, links, hard, links];
    enabled.contains(&true).then_some(enabled)
}

fn choose(h: HWND, pt: POINT, enabled: [bool; 5]) -> Option<Action> {
    use Action::{Copy, Move};
    let items = [
        (Move, "\u{E8DE}", t!("Переместить сюда", "Move here", ja: "ここに移動", pt: "Mover para cá", zh: "移动到此处", cs: "Přesunout sem", es: "Mover aquí", de: "Hierher verschieben", fr: "Déplacer ici", tr: "Buraya taşı", tw: "移到這裡", ko: "여기로 이동")),
        (Copy, "\u{E8C8}", t!("Копировать сюда", "Copy here", ja: "ここにコピー", pt: "Copiar para cá", zh: "复制到此处", cs: "Kopírovat sem", es: "Copiar aquí", de: "Hierher kopieren", fr: "Copier ici", tr: "Buraya kopyala", tw: "複製到這裡", ko: "여기에 복사")),
        (Action::Link(Link::Shortcut), "\u{E8A7}", t!("Создать ярлыки", "Create shortcut here", ja: "ここにショートカットを作成", pt: "Criar atalhos aqui", zh: "在此处创建快捷方式", cs: "Vytvořit zde zástupce", es: "Crear accesos directos aquí", de: "Verknüpfungen hier erstellen", fr: "Créer des raccourcis ici", tr: "Burada kısayollar oluştur", tw: "在這裡建立捷徑", ko: "여기에 바로 가기 만들기")),
        (Action::Link(Link::Hard), "\u{E71B}", t!("Создать жёсткую ссылку", "Create hard link here", ja: "ここにハードリンクを作成", pt: "Criar link físico aqui", zh: "在此处创建硬链接", cs: "Vytvořit zde pevný odkaz", es: "Crear enlace físico aquí", de: "Hardlink hier erstellen", fr: "Créer un lien physique ici", tr: "Burada sabit bağlantı oluştur", tw: "在這裡建立硬連結", ko: "여기에 하드 링크 만들기")),
        (Action::Link(Link::Symbolic), "\u{E8A7}", t!("Создать символическую ссылку", "Create symbolic link here", ja: "ここにシンボリックリンクを作成", pt: "Criar link simbólico aqui", zh: "在此处创建符号链接", cs: "Vytvořit zde symbolický odkaz", es: "Crear enlace simbólico aquí", de: "Symbolischen Link hier erstellen", fr: "Créer un lien symbolique ici", tr: "Burada sembolik bağlantı oluştur", tw: "在這裡建立符號連結", ko: "여기에 심볼릭 링크 만들기")),
    ];
    unsafe {
        let m = CreatePopupMenu();
        if m.is_null() { return None; }
        for (i, &(_, glyph, label)) in items.iter().enumerate() {
            if enabled[i] { menu::item(m, i + 1, glyph, label, false); }
            else { menu::item_off(m, i + 1, glyph, label); }
        }
        menu::sep(m);
        menu::item(m, items.len() + 1, "\u{E711}", t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消", cs: "Zrušit", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", ko: "취소"), false);
        SetForegroundWindow(h);
        let i = (menu::track_at(h, m, Some(pt)) as usize).checked_sub(1)?;
        items.get(i).filter(|_| enabled[i]).map(|item| item.0)
    }
}

pub(super) fn finish(main: isize, pt: &POINTL, allowed: DROPEFFECT, paths: Vec<PathBuf>, to: Option<PathBuf>) -> DROPEFFECT {
    let Some(dir) = to else { return DROPEFFECT_NONE };
    let h = main as HWND;
    let Some(action) = actions(&paths, &dir, allowed).and_then(|enabled| choose(h, POINT { x: pt.x, y: pt.y }, enabled))
        else { return DROPEFFECT_NONE };
    let accepted = match action {
        Action::Link(kind) => jobs::links(main, paths, dir, kind),
        Action::Copy if paths.iter().all(|p| p.parent().is_some_and(|parent| pins::same_path(parent, &dir))) =>
            jobs::copy(main, paths, dir, false),
        Action::Move | Action::Copy => {
            let done = undo::shell_paste(h, action == Action::Move, &paths, &dir);
            unsafe { PostMessageW(h, WM_APP, 0, 0); }
            done
        }
    };
    if accepted { action.effect() } else { DROPEFFECT_NONE }
}

pub(super) struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) { unsafe { CoUninitialize(); } }
}

impl Link {
    pub fn apartment(self) -> windows::core::Result<Option<Apartment>> {
        // Both IShellLink and ShellExecuteEx (the optional UAC retry) use COM.
        if self == Self::Hard { return Ok(None); }
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; }
        Ok(Some(Apartment))
    }

    pub fn create(self, src: &Path, dir: &Path) -> std::io::Result<PathBuf> {
        use std::io::{Error, ErrorKind};
        let name = src.file_name().and_then(|s| s.to_str()).ok_or(ErrorKind::InvalidInput)?;
        let md = fs::symlink_metadata(src)?;
        let folder = md.file_attributes() & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY != 0;
        let dst = match self {
            Self::Shortcut => jobs::free_name(dir, &format!("{name}.lnk"), false),
            _ => jobs::free_name(dir, name, folder),
        };
        // free_name is only a suggestion. Each API must reject an intervening
        // creation as well, including an existing or dangling symbolic link.
        match self {
            Self::Shortcut => shortcut(src, &dst).map_err(Error::other)?,
            Self::Hard if md.is_file() => fs::hard_link(src, &dst)?,
            Self::Hard => return Err(ErrorKind::InvalidInput.into()),
            Self::Symbolic if folder => symlink_dir(src, &dst)?,
            Self::Symbolic => symlink_file(src, &dst)?,
        }
        Ok(dst)
    }
}

pub(super) const SYMLINKS: &str = "--create-symbolic-links";

// This entry point cannot open a window, run a command or request elevation.
pub(super) fn symlinks(mut args: impl Iterator<Item = PathBuf>) -> std::io::Result<()> {
    use std::io::ErrorKind::InvalidInput;
    let dir = args.next().ok_or(InvalidInput)?;
    let paths: Vec<_> = args.collect();
    if !valid(&paths, &dir) || !dir.is_dir() { return Err(InvalidInput.into()); }
    for src in paths { Link::Symbolic.create(&src, &dir)?; }
    Ok(())
}

// Retry the remainder of the batch once after ERROR_PRIVILEGE_NOT_HELD.
// Pass literal paths directly to this executable, never to a command shell.
pub(super) fn request_symlinks(h: isize, dir: &Path, paths: &[PathBuf]) -> std::io::Result<()> {
    use std::{io::{Error, ErrorKind}, os::windows::io::{FromRawHandle, OwnedHandle}};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    let exe: Vec<_> = env::current_exe()?.as_os_str().encode_wide().chain([0]).collect();
    let mut params: Vec<u16> = SYMLINKS.encode_utf16().collect();
    for path in std::iter::once(dir).chain(paths.iter().map(PathBuf::as_path)) {
        params.extend([32, 34]);
        let start = params.len();
        params.extend(path.as_os_str().encode_wide());
        if params[start..].iter().any(|&c| c == 0 || c == 34) { return Err(ErrorKind::InvalidInput.into()); }
        // Double trailing backslashes before the closing quote, e.g. a drive root.
        let n = params.iter().rev().take_while(|&&c| c == 92).count();
        params.resize(params.len() + n, 92);
        params.push(34);
        if params.len() + exe.len() + 4 >= 32767 { return Err(Error::from_raw_os_error(206)); }
    }
    params.push(0);
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: h as HWND, lpVerb: windows_sys::w!("runas"), lpFile: exe.as_ptr(),
            lpParameters: params.as_ptr(), ..Default::default()
        };
        if ShellExecuteExW(&mut info) == 0 { return Err(Error::last_os_error()); }
        if info.hProcess.is_null() { return Err(ErrorKind::Other.into()); }
        let _child = OwnedHandle::from_raw_handle(info.hProcess);
        let mut code = 0;
        if WaitForSingleObject(info.hProcess, INFINITE) != WAIT_OBJECT_0 || GetExitCodeProcess(info.hProcess, &mut code) == 0 {
            return Err(Error::last_os_error());
        }
        if code == 0 { Ok(()) } else { Err(Error::from_raw_os_error(code as i32)) }
    }
}

fn shortcut(src: &Path, dst: &Path) -> windows::core::Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(wide(src).as_ptr()))?;
        let persist: IPersistStream = link.cast()?;
        let mode = STGM_WRITE | STGM_SHARE_EXCLUSIVE | STGM_FAILIFTHERE;
        let stream = SHCreateStreamOnFileEx(PCWSTR(wide(dst).as_ptr()), mode.0, 0, true, None)?;
        persist.Save(&stream, true)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn exercise_popup(drop_file: impl Fn(HWND, PathBuf, bool, usize) -> DROPEFFECT) {
        use windows_sys::Win32::System::StationsAndDesktops::*;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GetProcessHandleCount};
        use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
        use std::time::{Duration, Instant};
        unsafe extern "system" fn owner(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
            unsafe {
                match msg {
                    WM_MEASUREITEM | WM_DRAWITEM if menu::message(h, msg, lp) => 1,
                    WM_INITMENUPOPUP => {
                        let row = GetWindowLongPtrW(h, GWLP_USERDATA);
                        for _ in 0..=row { PostMessageW(h, WM_KEYDOWN, 0x28, 1); }
                        PostMessageW(h, WM_KEYDOWN, if row < 0 { 0x1b } else { 0x0d }, 1);
                        0
                    }
                    WM_TIMER => { EndMenu(); 0 }
                    _ => DefWindowProcW(h, msg, wp, lp),
                }
            }
        }
        let f = Fixture::new("popup");
        let dir = f.0.join("dest");
        fs::create_dir(&dir).unwrap();
        ST.with_borrow_mut(|s| s.dir = dir.clone());
        unsafe {
            let name = w(&format!("RightDragTest{}", std::process::id()));
            let saved = GetThreadDesktop(windows_sys::Win32::System::Threading::GetCurrentThreadId());
            let desk = CreateDesktopW(name.as_ptr(), ptr::null(), ptr::null(), 0, GENERIC_ALL, ptr::null());
            assert!(!desk.is_null() && SetThreadDesktop(desk) != 0);
            OleInitialize(None).unwrap();
            let inst = GetModuleHandleW(ptr::null());
            let wc = WNDCLASSW { lpfnWndProc: Some(owner), hInstance: inst, lpszClassName: name.as_ptr(), ..Default::default() };
            assert_ne!(RegisterClassW(&wc), 0);
            let h = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            assert!(!h.is_null());
            ST.with_borrow_mut(|s| s.list = h);
            let can_symlink = symlink_dir(&dir, f.0.join("probe")).is_ok();
            for (i, row) in [-2, -1, 5, 1, 2, 3, 4, 0].into_iter().cycle().take(80).enumerate() {
                if row == 4 && !can_symlink { continue; }
                let file = format!("test{i}.txt");
                let src = f.0.join(&file);
                fs::write(&src, b"test").unwrap();
                SetWindowLongPtrW(h, GWLP_USERDATA, row);
                SetTimer(h, 1, 3000, None);
                let effect = drop_file(h, src.clone(), row == -2, i / 8);
                KillTimer(h, 1);
                let expected = match row { 0 => DROPEFFECT_MOVE, 1 => DROPEFFECT_COPY, 2..=4 => DROPEFFECT_LINK, _ => DROPEFFECT_NONE };
                assert_eq!(effect, expected, "row {row}");
                if effect == DROPEFFECT_LINK {
                    let end = Instant::now() + Duration::from_secs(5);
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, h, WM_JOB, WM_JOB, PM_REMOVE) == 0 {
                        assert!(Instant::now() < end);
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    let done = Box::from_raw(msg.wParam as *mut jobs::JobDone);
                    assert_eq!(done.err, None);
                }
                let dst = dir.join(&file);
                assert_eq!(src.exists(), row != 0);
                assert_eq!(dst.exists(), matches!(row, 0 | 1 | 3 | 4));
                if row == 4 { assert_target(fs::read_link(dst).unwrap(), &src); }
                if row == 2 { assert_target(menus::link_target(&dir.join(format!("{file}.lnk"))).unwrap(), &src); }
                if i % 16 == 15 {
                    // Let the shell dispose its transient progress windows before sampling.
                    let end = Instant::now() + Duration::from_millis(350);
                    let mut msg = MSG::default();
                    while Instant::now() < end {
                        while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                            DispatchMessageW(&msg);
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    let mut handles = 0;
                    let proc = GetCurrentProcess();
                    assert_ne!(GetProcessHandleCount(proc, &mut handles), 0);
                    eprintln!("{} drops, symlinks {can_symlink}, handles {handles}, GDI {}, USER {}", i + 1,
                        GetGuiResources(proc, 0), GetGuiResources(proc, 1));
                }
            }
            DestroyWindow(h);
            UnregisterClassW(name.as_ptr(), inst);
            OleUninitialize();
            SetThreadDesktop(saved);
            CloseDesktop(desk);
        }
    }

    struct Fixture(PathBuf);
    impl Fixture {
        fn new(name: &str) -> Self {
            let root = env::temp_dir().join(format!("right-drag-{}-{name}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn remembers_the_button_only_until_drop_or_leave() {
        let drag = Gesture::default();
        drag.begin(MK_RBUTTON, DROPEFFECT_LINK, || panic!("button already known"));
        assert_eq!(drag.offer(DROPEFFECT_MOVE), DROPEFFECT_LINK);
        assert_eq!(drag.offer(DROPEFFECT_NONE), DROPEFFECT_NONE);
        assert_eq!(drag.take(), Some(DROPEFFECT_LINK));
        assert_eq!(drag.take(), None);
        drag.begin(MODIFIERKEYS_FLAGS(0), DROPEFFECT_COPY, || true);
        assert_eq!(drag.offer(DROPEFFECT_MOVE), DROPEFFECT_COPY);
        drag.begin(MODIFIERKEYS_FLAGS(1), DROPEFFECT_MOVE, || false);
        assert!(!drag.active());
        assert_eq!(drag.offer(DROPEFFECT_MOVE), DROPEFFECT_MOVE);
        drag.observe(MK_RBUTTON);
        drag.observe(MODIFIERKEYS_FLAGS(0));
        assert_eq!(drag.take(), Some(DROPEFFECT_MOVE));
        assert!(!drag.active());
    }

    #[test]
    fn filters_unsafe_destinations_and_unsupported_effects() {
        let both = DROPEFFECT_MOVE | DROPEFFECT_COPY;
        let paths = [PathBuf::from(r"C:\a\Folder")];
        assert_eq!(actions(&paths, Path::new(r"C:\A\folder\child"), both), None);
        assert_eq!(actions(&paths, &paths[0], both), None);
        assert_eq!(actions(&paths, Path::new(r"C:\a"), both), Some([false, true, false, false, false]));
        assert_eq!(actions(&paths, Path::new(r"C:\b"), DROPEFFECT_COPY), Some([false, true, false, false, false]));
        assert_eq!(actions(&paths, Path::new(r"C:\b"), DROPEFFECT_NONE), None);
        assert_eq!(actions(&[], Path::new(r"C:\b"), both), None);
        assert!(!valid(&paths, Path::new(r"C:\b\..\a\folder")));
        assert!(!valid(&[PathBuf::from("relative.txt")], Path::new(r"C:\b")));
        assert!(!valid(&[PathBuf::from(r"C:\")], Path::new(r"C:\b")));
        assert!(symlinks([env::temp_dir()].into_iter()).is_err());
    }

    #[test]
    fn links_preserve_existing_files_and_hard_links_share_data() {
        let f = Fixture::new("hard");
        let src = f.0.join("item.txt");
        let dir = f.0.join("out");
        fs::create_dir(&dir).unwrap();
        fs::write(&src, "original").unwrap();
        fs::write(dir.join("item.txt"), "keep").unwrap();
        let dst = Link::Hard.create(&src, &dir).unwrap();
        assert_eq!(dst, dir.join("item (2).txt"));
        fs::write(&dst, "changed").unwrap();
        assert_eq!(fs::read_to_string(&src).unwrap(), "changed");
        assert_eq!(fs::read_to_string(dir.join("item.txt")).unwrap(), "keep");
        assert!(Link::Hard.create(&dir, &f.0).is_err());
    }

    fn assert_target(target: PathBuf, src: &Path) {
        // Shell data objects and .lnk files may expand 8.3 aliases in the runner's TEMP.
        assert_eq!(fs::canonicalize(target).unwrap(), fs::canonicalize(src).unwrap());
    }

    #[test]
    fn shortcuts_resolve_and_cannot_replace_an_existing_entry() {
        let f = Fixture::new("shortcut");
        let _com = Link::Shortcut.apartment().unwrap();
        let src = f.0.join("some & 水.txt");
        fs::write(&src, "test").unwrap();
        let dst = Link::Shortcut.create(&src, &f.0).unwrap();
        assert_eq!(dst, f.0.join("some & 水.txt.lnk"));
        assert_target(menus::link_target(&dst).unwrap(), &src);
        let bytes = fs::read(&dst).unwrap();
        assert!(shortcut(&src, &dst).is_err());
        assert_eq!(fs::read(&dst).unwrap(), bytes);
    }

    #[test]
    fn symbolic_links_keep_the_target_type_or_report_missing_privilege() {
        let f = Fixture::new("symbolic");
        let file = f.0.join("item.txt");
        let dir = f.0.join("folder");
        fs::write(&file, "contents").unwrap();
        fs::create_dir(&dir).unwrap();
        for src in [file, dir] {
            match Link::Symbolic.create(&src, &f.0) {
                Ok(dst) => {
                    assert_target(fs::read_link(&dst).unwrap(), &src);
                    assert_eq!(dst.is_dir(), src.is_dir());
                }
                Err(e) if e.raw_os_error() == Some(1314) => eprintln!("Symbolic link privilege unavailable"),
                Err(e) => panic!("{e}"),
            }
        }
    }
}
