//! What a key, a button or a row means.
use super::*;
use winrust_common::shortcuts::{self, Action};

const BN_DOUBLECLICKED: u32 = 5; // the second of two quick clicks on an owner-drawn button is this instead of a click

impl Run<'_> {
    /// What a key does. None: Windows decides; Some(None): done.
    pub(super) unsafe fn key(&mut self, m: &MSG) -> Option<Option<Choice>> {
        let (v, vk) = (self.v, m.wParam as u32);
        let id = if m.hwnd == v.hwnd.get() { 0 } else { GetDlgCtrlID(m.hwnd) };
        if m.hwnd == list::editing(v) || id == TYPES && SendMessageW(m.hwnd, CB_GETDROPPEDSTATE, 0, 0) != 0 { return None; }
        let again = m.lParam & (1<<30) != 0;
        let mods = shortcuts::current_mods();
        if mods == 0 {
            match vk as u16 {
                VK_ESCAPE if again => return Some(None), // held down in the field over a row's name, it would go on to the window
                VK_ESCAPE if id == QUERY && GetWindowTextLengthW(m.hwnd) > 0 => { SetWindowTextW(m.hwnd, w("").as_ptr()); return Some(None); }
                VK_ESCAPE if id == LOCATION => { SetFocus(v.control(LIST)); return Some(None); }
                VK_ESCAPE => return Some(Some(Choice::Cancel)),
                VK_RETURN if again => return Some(None),
                VK_RETURN => return Some(match id {
                    LIST => self.act(LIST, OPENED, 0),
                    PLACES => self.act(PLACES, OPENED, SendMessageW(m.hwnd, LB_GETCURSEL, 0, 0)),
                    QUERY => { if list::first(v) { SetFocus(v.control(LIST)); } None }
                    LOCATION | BACK | FORWARD | UP | REFRESH | NEW | NATIVE | IDCANCEL => self.act(id, 0, 0),
                    _ => self.act(IDOK, 0, 0),
                }),
                VK_DOWN if id == QUERY || id == NAME => { if list::first(v) { SetFocus(v.control(LIST)); } return Some(None); }
                VK_F4 if id == TYPES => return None, // opens its list
                _ => {}
            }
        }
        let a = keys::picker_shortcut(&shortcuts::snapshot(), vk, mods, matches!(id, LOCATION | QUERY | NAME))?;
        let press = |id: i32| if IsWindowEnabled(v.control(id)) != 0 { Some(id) } else { None };
        let id = match a {
            Action::ExplorerBack => press(BACK),
            Action::ExplorerForward => press(FORWARD),
            Action::ExplorerParent => press(UP),
            Action::ExplorerRefresh => press(REFRESH),
            Action::ExplorerNewFolder if v.folders && !again => press(NEW),
            Action::ExplorerToggleHidden if !again => Some(HIDDEN),
            Action::ExplorerAddress | Action::ExplorerSearch => {
                let c = v.control(if a == Action::ExplorerAddress { LOCATION } else { QUERY });
                SetFocus(c);
                SendMessageW(c, EM_SETSEL, 0, -1);
                None
            }
            _ => None,
        };
        Some(id.and_then(|id| self.act(id, 0, 0)))
    }

    pub(super) unsafe fn act(&mut self, id: i32, event: u32, data: isize) -> Option<Choice> {
        let v = self.v;
        let pressed = event == BN_CLICKED || event == BN_DOUBLECLICKED;
        match id {
            IDCANCEL if pressed => return Some(Choice::Cancel),
            NATIVE if pressed => return Some(Choice::Windows),
            _ => {}
        }
        if let Some((_, held)) = &mut self.held { held.push((id, event, data)); return None; }
        // the name being typed over a row is finished first, in the folder it belongs to
        let moves = pressed && matches!(id, IDOK | BACK | FORWARD | UP | REFRESH | NEW | LOCATION | HIDDEN) || matches!((id, event), (LIST | PLACES | CRUMBS, OPENED) | (LIST, ORDERED));
        if moves && !list::editing(v).is_null() {
            SendMessageW(v.control(LIST), LVM_CANCELEDITLABEL, 0, 0); // which keeps what was typed
            v.act(id, event, data); // after RENAMED, which is on its way
            return None;
        }
        match id {
            IDOK if pressed => return self.accept(),
            BACK | FORWARD if pressed => {
                let step = if id == BACK { Step::Back } else { Step::Forward };
                if let Some(p) = self.trail.target(step) { return self.go(p, Want::List, step); }
            }
            UP if pressed && !self.current.as_os_str().is_empty() && self.current != Path::new(THIS_PC) => {
                return self.go(self.current.parent().map_or_else(|| THIS_PC.into(), Path::to_owned), Want::List, Step::To);
            }
            REFRESH if pressed => return self.go(self.current.clone(), Want::List, Step::Stay),
            NEW if event == BN_CLICKED && self.current != Path::new(THIS_PC) => return self.go(self.current.clone(), Want::New(strings::new_folder().into()), Step::Stay),
            LOCATION if event == 0 => {
                let typed = text(v.control(LOCATION));
                self.address = true;
                return self.go(self.typed(&typed), if v.folders { Want::List } else { Want::File }, Step::To); // the path of a file is an answer, too
            }
            LOCATION if event == EN_KILLFOCUS && IsChild(v.hwnd.get(), GetFocus()) != 0 => { // not when another program is looked at meanwhile
                SetWindowTextW(v.control(LOCATION), w(&shown(&self.current)).as_ptr()); }
            QUERY if event == EN_CHANGE && text(v.control(QUERY)) != self.query => self.arrange(list::selected(v).map(|(n, _)| n).as_deref(), true),
            TYPES if event == CBN_SELCHANGE => { self.mask.clear(); self.arrange(None, false); }
            HIDDEN => { list::toggle_hidden(v); self.arrange(list::selected(v).map(|(n, _)| n).as_deref(), true); }
            LIST if event == ORDERED => self.arrange(list::selected(v).map(|(n, _)| n).as_deref(), true),
            LIST if event == SELECTED => {
                let row = list::selected(v);
                self.into = row.as_ref().filter(|(_, dir)| *dir && !v.folders).map(|(n, _)| n.clone());
                match row {
                    Some((n, dir)) if v.folders || !dir => self.name(&n, true), // a file name that was typed stays when a folder is only looked at
                    None if text(v.control(NAME)) == self.put => self.name_here(),
                    _ => {}
                }
                self.buttons();
            }
            LIST if event == OPENED => {
                // without a row marked, Enter means the button
                let Some((name, dir)) = list::selected(v).or_else(|| list::focused(v)) else { return self.accept() };
                return self.go(self.current.join(name), if dir { Want::List } else { Want::File }, Step::To);
            }
            LIST if event == RENAMED => {
                let (dir, from, to) = list::renamed(v)?;
                if dir != self.current { return None; }
                self.held = Some((from.clone(), vec![]));
                return self.go(self.current.clone(), Want::Rename(from, to), Step::To); // `To`: it is not renamed once more
            }
            PLACES if event == OPENED => { let p = places::path(v, data as usize)?; return self.go(p, Want::List, Step::To); }
            CRUMBS if event == OPENED => { let p = crumbs::path(v, data as usize)?; return self.go(p, Want::List, Step::To); }
            NAME if event == EN_CHANGE => {
                if text(v.control(NAME)) != self.put { self.into = None; }
                self.buttons();
            }
            _ => {}
        }
        None
    }

    /// A path from what was typed.
    fn typed(&self, s: &str) -> PathBuf {
        let s = s.trim().trim_matches('"');
        if s.is_empty() { PathBuf::new() }
        else if s == shown(&self.current) { self.current.clone() }
        else if s == strings::this_pc() || winrust_common::is_this_pc_address(s) { THIS_PC.into() }
        else { self.current.join(winrust_common::files::address_path(s)) }
    }

    /// Open, or Select folder.
    unsafe fn accept(&mut self) -> Option<Choice> {
        if self.current.as_os_str().is_empty() { return None; }
        if let Some(dir) = self.into.clone() { return self.go(self.current.join(dir), Want::List, Step::To); }
        let name = text(self.v.control(NAME));
        if !self.v.folders && name.contains(['*', '?']) && !name.contains(['\\', '/']) {
            self.mask = name.trim().into();
            self.arrange(None, false);
            return None;
        }
        let want = if self.v.folders { Want::Folder } else { Want::File };
        if self.row && name == self.put { return self.go(self.current.join(name), want, Step::To); }
        (self.put, self.row) = (name.clone(), false); // typing a folder's name goes into it, and then the name has done its work
        let full = if self.v.folders { None } else { list::complete(self.v, name.trim()) };
        self.go(self.typed(&full.unwrap_or(name)), want, Step::To)
    }
}
