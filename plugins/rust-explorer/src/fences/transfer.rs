use super::*;
use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_DELETE};

fn selected(i: usize) -> Vec<PathBuf> {
    sheet_menu::selected_item_paths(i, &selection_indices(i)).0
}

pub(super) fn file_key(h: HWND, i: usize, vk: u16, ctrl: bool, repeated: bool) -> bool {
    if keyboard::handle(h, i, vk, ctrl, repeated) { return true; }
    match vk {
        VK_DELETE => {
            if !repeated {
                let paths = selected(i);
                if !paths.is_empty() { crate::undo::delete_in_background(owner(h), &paths); }
            }
        }
        0x43 | 0x58 if ctrl => {
            let paths = selected(i);
            if !paths.is_empty()
                && let Err(e) = sh::clip_set(h, &paths, vk == b'X' as u16) { warn(h, &e.to_string()); }
        }
        0x56 if ctrl => { if !repeated { paste_into(h, i); } }
        _ => return false,
    }
    true
}

pub(super) fn owner(h: HWND) -> HWND {
    let parent = unsafe { GetWindow(h, GW_OWNER) };
    if parent.is_null() { h } else { parent }
}

fn active_sheet(i: usize) -> Option<(usize, usize)> {
    FENCES.lock().ok()?.get(i).map(|f| (i, f.active))
}

pub(super) fn paste_into(h: HWND, i: usize) {
    let seq = unsafe { GetClipboardSequenceNumber() };
    if let Some((paths, cut)) = sh::clip_get() {
        let Some(dst) = active_sheet(i) else { return };
        transfer(h, Some(dst), paths, cut, seq);
    }
}

pub(super) fn drop_items(h: HWND, i: usize, point: POINT) -> bool {
    let dst = if let Some(tab) = item_tab_target(i, point) {
        Some(tab)
    } else {
        let destination = fence_under(point);
        if let Some(k) = destination {
            let hit = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
            let target = FENCES.lock().ok().and_then(|v| v.get(k).map(|f| f.hwnd.get()));
            if hit.is_null() || target != Some(hit as isize) { return false; }
        }
        if destination == Some(i) || (destination.is_none() && !over_open_desktop(point)) { return false; }
        match destination {
            Some(k) => {
                let Some(sheet) = active_sheet(k) else { return false };
                Some(sheet)
            }
            None => None,
        }
    };
    let cut = unsafe { GetKeyState(VK_CONTROL as i32) >= 0 };
    transfer(h, dst, selected(i), cut, 0)
}

// An items sheet hides existing desktop names. A same-directory cut must release the names;
// a same-directory copy needs a new name, or the copied icon stays hidden by the sheet.
pub(crate) fn paste_fenced_desktop(h: HWND, dir: &Path, paths: &[PathBuf], cut: bool, seq: u32) -> bool {
    if !desk() || paths.is_empty() { return false; }
    let dirs = sh::desktop_dirs();
    if dirs.first().is_none_or(|d| d != dir) { return false; }
    let mirrors: Vec<PathBuf> = FENCES.lock().map(|v| v.iter().flat_map(|f| f.sheets.iter().filter_map(|s| s.folder.clone()).collect::<Vec<_>>()).collect()).unwrap_or_default();
    let hidden = fenced_names();
    if !paths.iter().any(|p| in_dirs(p, &mirrors) ||
        (in_dirs(p, &dirs) && p.file_name().is_some_and(|n| hidden.contains(n.to_string_lossy().as_ref())))) {
        return false;
    }
    transfer(h, None, paths.to_vec(), cut, seq);
    true
}

fn in_dirs(path: &Path, dirs: &[PathBuf]) -> bool {
    path.parent().is_some_and(|d| dirs.iter().any(|root| root == d))
}

fn available_target(src: &Path, dirs: &[PathBuf]) -> Option<PathBuf> {
    let root = dirs.first()?;
    let name = src.file_name()?;
    let stem = src.file_stem()?;
    for k in 1..=10000 {
        let mut candidate = name.to_os_string();
        if k > 1 {
            candidate = stem.to_os_string();
            candidate.push(format!(" ({k})"));
            if let Some(ext) = src.extension() { candidate.push("."); candidate.push(ext); }
        }
        let mut free = true;
        for dir in dirs {
            if dir.join(&candidate).try_exists().ok()? { free = false; break; }
        }
        if free { return Some(root.join(candidate)); }
    }
    None
}

fn assign_names(fences: &mut [Fence], dst: Option<(usize, usize)>, names: &[String]) {
    for (i, f) in fences.iter_mut().enumerate() {
        for (k, s) in f.sheets.iter_mut().enumerate() {
            if s.folder.is_some() { continue; }
            let before = s.items.len();
            if Some((i, k)) == dst {
                let incoming = new_names(&s.items, names);
                s.items.extend(incoming);
            } else {
                s.items.retain(|name| !names.contains(name));
            }
            if before != s.items.len() && k == f.active { f.sel.borrow_mut().clear(); }
        }
    }
}

fn transfer(h: HWND, dst: Option<(usize, usize)>, paths: Vec<PathBuf>, cut: bool, seq: u32) -> bool {
    if paths.is_empty() { return false; }
    let host = owner(h);
    let tracker = crate::undo::copies::Tracker::default();
    let mut target = None;
    if let Some((i, k)) = dst {
        let Some((hwnd, id, folder, count)) = FENCES.lock().ok().and_then(|f| {
            let f = f.get(i)?;
            let s = f.sheets.get(k)?;
            Some((f.hwnd.get(), s.id, s.folder.clone(), s.items.len()))
        }) else { return false };
        if let Some(dir) = folder {
            if paths.iter().all(|p| p.parent() == Some(dir.as_path())) {
                if cut {
                    warn(h, tr!("rust_explorer.already_in_this_folder_use_copy"));
                    return false;
                }
                let mut copies = vec![];
                for src in paths {
                    let Some(out) = available_target(&src, std::slice::from_ref(&dir)) else { break };
                    match sh::tracked_copy_as(host, &src, &out, Some(&tracker)) {
                        sh::Outcome::Done => copies.push((src, out)),
                        sh::Outcome::Failed(e) => { warn(host, &e); break; }
                        _ => break,
                    }
                }
                refresh_folder_sheets();
                if copies.is_empty() { return false; }
                crate::undo::record(crate::undo::UndoAction::Copy(tracker.finish(copies)));
                return true;
            }
            let paths = operable_paths(&paths, &dir, !cut);
            if paths.is_empty() { return false; }
            return crate::actions::start_transfer(host, paths, dir, cut, seq, crate::actions::AfterTransfer::Fence(hwnd), None);
        }
        if count + paths.len() > 512 {
            warn(h, tr!("rust_explorer.not_enough_room_in_this_sheet"));
            return false;
        }
        target = Some((i, k, hwnd, id));
    }
    let dirs = sh::desktop_dirs();
    let Some(root) = dirs.first() else { return false };
    let before = history::snapshot();
    let mut pairs = Vec::new();
    let mut names = Vec::new();
    for src in &paths {
        if !src.is_absolute() || !src.exists() || root.starts_with(src) {
            warn(host, &src.display().to_string());
            break;
        }
        let out = if cut && in_dirs(src, &dirs) {
            src.clone()
        } else {
            let Some(out) = available_target(src, &dirs) else {
                warn(host, tr!("rust_explorer.cannot_create_a_file_on_the_desktop"));
                break;
            };
            let outcome = if cut { sh::move_as(host, src, &out) } else { sh::tracked_copy_as(host, src, &out, Some(&tracker)) };
            match outcome {
                sh::Outcome::Done if out.exists() => out,
                sh::Outcome::Failed(e) => { warn(host, &e); break; }
                _ => break,
            }
        };
        if &out != src { pairs.push((src.clone(), out.clone())); }
        if let Some(n) = out.file_name() { names.push(n.to_string_lossy().into_owned()); }
    }
    if names.is_empty() { return false; }
    let mut placed = false;
    if let Ok(mut fences) = FENCES.lock() {
        // A Shell dialog can pump messages. Never assign to a different fence after reindexing.
        let sheet = target.and_then(|(i, k, hwnd, id)| {
            let f = fences.get(i)?;
            (f.hwnd.get() == hwnd && f.sheets.get(k)?.id == id && f.sheets[k].folder.is_none()).then_some((i, k))
        });
        placed = target.is_none() || sheet.is_some();
        if placed { assign_names(&mut fences, sheet, &names); }
    }
    let files = if pairs.is_empty() { None }
        else if cut { Some(crate::undo::UndoAction::Move(pairs)) }
        else { Some(crate::undo::UndoAction::Copy(tracker.finish(pairs))) };
    history::record(before, &names, files);
    if placed && cut && names.len() == paths.len() && seq != 0 && seq == unsafe { GetClipboardSequenceNumber() } {
        sh::clip_clear();
    }
    refresh_folder_sheets();
    prune_missing_item_members();
    save();
    let windows = FENCES.lock().map(|v| v.iter().map(|f| f.hwnd.get()).collect::<Vec<_>>()).unwrap_or_default();
    for w in windows { if w != 0 { unsafe { InvalidateRect(w as HWND, ptr::null(), 0); } } }
    unsafe { PostMessageW(host, WM_DESKCHANGED, 0, 0); }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_between_items_sheets_and_desktop_leaves_mirrors_alone() {
        let mut fences = load_text("fence\t0\t0\t400\t300\nsheet\tA\titems\ticons\t100\nitem\tnote.txt\nfence\t0\t0\t400\t300\nsheet\tB\titems\ticons\t100\n");
        let mut mirror = Sheet::new("Mirror");
        mirror.folder = Some("C:\\Example".into());
        let names = vec![String::from("note.txt")];
        mirror.items = names.clone();
        fences[0].sheets.push(mirror);
        assign_names(&mut fences, Some((1, 0)), &names);
        assert!(fences[0].sheets[0].items.is_empty());
        assert_eq!(fences[1].sheets[0].items, names);
        assign_names(&mut fences, None, &names);
        assert!(fences[1].sheets[0].items.is_empty());
        assert_eq!(fences[0].sheets[1].items, names);
    }

    #[test]
    fn moving_one_item_does_not_remove_other_members_or_duplicate_the_destination() {
        let mut fences = load_text("fence\t0\t0\t400\t300\nsheet\tA\titems\ticons\t100\nitem\tkeep.txt\nitem\tmove.txt\nsheet\tB\titems\ticons\t100\nitem\tmove.txt\n");
        fences[0].active = 0; // select move.txt in the two-item source tab
        fences[0].sel.borrow_mut().select_only(1);
        assign_names(&mut fences, Some((0, 1)), &["move.txt".to_owned()]);
        assert_eq!(fences[0].sheets[0].items, ["keep.txt"]);
        assert_eq!(fences[0].sheets[1].items, ["move.txt"]);
        assert!(fences[0].sel.borrow().items.is_empty());
    }

    #[test]
    fn desktop_copy_chooses_a_visible_name_and_preserves_original() {
        let root = std::env::temp_dir().join(format!("winrust-fence-copy-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let src = root.join("note.txt");
        fs::write(&src, b"test").unwrap();
        let dest = available_target(&src, std::slice::from_ref(&root)).unwrap();
        assert_eq!(dest, root.join("note (2).txt"));
        unsafe { windows::Win32::System::Ole::OleInitialize(None).unwrap(); }
        // Exercise the native data object without taking ownership of the user's clipboard.
        {
            let data = sh::data_object_for(ptr::null_mut(), std::slice::from_ref(&src)).unwrap();
            let dropped = dropped_paths(&data).unwrap();
            assert_eq!(dropped.len(), 1);
            // Windows may hand the short 8.3 spelling (RUNNER~1) back; both paths name the same file.
            assert_eq!(dropped[0].canonicalize().unwrap(), src.canonicalize().unwrap());
        }
        let copy = sh::copy_as(ptr::null_mut(), &src, &dest);
        let moved = root.join("renamed.txt");
        let movement = sh::move_as(ptr::null_mut(), &dest, &moved);
        unsafe { windows::Win32::System::Ole::OleUninitialize(); }
        assert!(matches!(copy, sh::Outcome::Done));
        assert!(matches!(movement, sh::Outcome::Done));
        assert!(!dest.exists());
        assert_eq!(fs::read(&moved).unwrap(), b"test");
        fs::remove_file(moved).unwrap();
        assert_eq!(fs::read(&src).unwrap(), b"test");
        fs::remove_file(src).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
