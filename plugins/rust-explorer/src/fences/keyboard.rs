use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_SHIFT, VK_F2, VK_F5, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN};

fn step(sel: &mut Selection, vk: u16, shift: bool, cols: usize, n: usize) -> Option<usize> {
    if n == 0 { return None; }
    sel.retain(n);
    let edge = if sel.anchor == sel.items.last().copied() { sel.items.first() } else { sel.items.last() };
    let k = edge.map_or(0, |&k| match vk {
        VK_LEFT => k.saturating_sub(1),
        VK_RIGHT => (k + 1).min(n - 1),
        VK_UP => k.checked_sub(cols).unwrap_or(k),
        _ => if k / cols == (n - 1) / cols { k } else { (k + cols).min(n - 1) },
    });
    if shift { sel.extend_to(k); } else { sel.select_only(k); }
    Some(k)
}

fn navigate(i: usize, vk: u16) {
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
    let Ok(mut v) = FENCES.lock() else { return };
    let Some(f) = v.get_mut(i) else { return };
    let Some(s) = f.sheets.get_mut(f.active) else { return };
    let (cols, ch) = s.row_size(f.w);
    let Some(k) = step(&mut f.sel.borrow_mut(), vk, shift, cols, s.items.len()) else { return };
    let visible = ((f.h - title_h() - sc(PAD)) / ch).max(1) as usize;
    let row = k / cols;
    s.first_row = s.first_row.clamp((row + 1).saturating_sub(visible), row);
    s.clamp_scroll(f.w, f.h);
    drop(v);
    invalidate_fence(i);
}

pub(super) fn handle(h: HWND, i: usize, vk: u16, ctrl: bool, repeated: bool) -> bool {
    match vk {
        0x5A | 0x59 if ctrl => {
            if !repeated {
                let host = transfer::owner(h);
                if vk == 0x5A { crate::undo::undo_last(host); } else { crate::undo::redo_last(host); }
            }
        }
        VK_F2 => {
            let paths = sheet_menu::selected_item_paths(i, &selection_indices(i)).0;
            if !repeated && let [path] = paths.as_slice() { unsafe { open_file_edit(h, i, path.clone()); } }
        }
        VK_F5 => if !repeated { after_transfer(h); invalidate_fence(i); },
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => navigate(i, vk),
        _ => return false,
    }
    true
}

pub(super) fn rename_file(h: HWND, path: PathBuf, name: &str) {
    if path.file_name() == Some(name.as_ref()) { return; }
    if ui::has_invalid_name_chars(name) || name.ends_with('.') || name.encode_utf16().count() > 255 {
        warn(h, tr!("rust_explorer.invalid_file_name"));
        return;
    }
    let before = history::snapshot();
    match crate::desk::rename_file(transfer::owner(h), &path, name) {
        (sh::Outcome::Done, Some(new)) => {
            let old = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if sh::desktop_dirs().iter().any(|d| Some(d.as_path()) == path.parent()) &&
                let Ok(mut v) = FENCES.lock() {
                for s in v.iter_mut().flat_map(|f| &mut f.sheets).filter(|s| s.folder.is_none()) {
                    for n in &mut s.items { if *n == old { n.clone_from(&new); } }
                }
            }
            let to = path.with_file_name(&new);
            history::record(before, &[old, new], Some(crate::undo::UndoAction::Rename { from: path, to }));
            after_transfer(h);
            unsafe { InvalidateRect(h, ptr::null(), 0); }
        }
        (sh::Outcome::Done, None) => { crate::undo::record_unsupported(); after_transfer(h); }
        (sh::Outcome::Failed(e), _) => warn(h, &e),
        _ => {}
    }
}

#[test]
fn arrows_extend_shrink_and_reach_partial_last_row() {
    let mut sel = Selection::default();
    assert_eq!(step(&mut sel, VK_DOWN, false, 3, 0), None);
    sel.select_only(2);
    assert_eq!(step(&mut sel, VK_DOWN, true, 3, 5), Some(4));
    assert_eq!(sel.items, [2, 3, 4]);
    assert_eq!(step(&mut sel, VK_LEFT, true, 3, 5), Some(3));
    assert_eq!(sel.items, [2, 3]);
    assert_eq!(step(&mut sel, VK_UP, false, 3, 5), Some(0));
}
