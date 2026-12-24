use super::*;

pub(super) unsafe fn show_inline(hwnd: HWND, paths: &[PathBuf], extra: &[(u32, &str)], pt: POINT, shift: bool, themed: bool, undoable: bool) -> Result<MenuChoice> {
    unsafe {
        let cm: IContextMenu = ui(hwnd, paths)?;
        let menu = CreatePopupMenu()?;
        let mut popup = crate::menu::Popup::new(menu.0);
        cm.QueryContextMenu(menu, 0, 1, 0x7FFF, if shift { CMF_NORMAL | CMF_EXTENDEDVERBS } else { CMF_NORMAL }).ok()?;
        strip_system_zip(menu);
        if extra.iter().any(|&(id, _)| id == crate::MENU_PIN) { hide_shell_pins(&cm, menu); }
        if !extra.is_empty() {
            let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            for (id, text) in extra.iter().rev() {
                let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_STRING, *id as usize, PCWSTR(t.as_ptr()));
            }
        }
        if themed { popup.apply_shell_theme(); }
        let msg = if crate::menu::themed_shell_active() { cm.cast::<IContextMenu3>().ok().map(MenuMessages::Themed) } else { None };
        let _guard = MenuMessagesGuard::set(msg.or_else(|| cm.cast::<IContextMenu2>().ok().map(MenuMessages::Native)));
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenuEx(menu, TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0, pt.x, pt.y, hwnd, None).0;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        drop(_guard);
        if id == 0 || extra.iter().any(|e| e.0 as i32 == id) {
            return Ok(if id == 0 { MenuChoice::Dismissed } else { MenuChoice::Custom(id as u32) });
        }
        if id > 0 {
            let verb = if undoable { command_verb(&cm, id) } else { None };
            if undoable {
                match verb.as_deref() {
                    Some("delete") => return Ok(MenuChoice::Delete),
                    Some("rename") => return Ok(MenuChoice::Rename),
                    Some("paste") => return Ok(MenuChoice::Paste),
                    _ => {}
                }
            }
            invoke_shell_verb(&cm, hwnd, id, pt, CMIC_MASK_ASYNCOK)?;
            let mutates = undoable && !verb.as_deref().is_some_and(shell_verb_is_read_only);
            return Ok(MenuChoice::Shell { mutates });
        }
        Ok(MenuChoice::Dismissed)
    }
}
