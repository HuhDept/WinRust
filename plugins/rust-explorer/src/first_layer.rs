use super::*;
use crate::menu;
use std::{fs, path::Path, process::Command};

fn config() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"WinRust\first-layer.txt"))
}

pub(super) fn pinned_labels(raw: Option<&str>) -> Vec<String> {
    let mut labels = Vec::new();
    for value in raw.unwrap_or("7-Zip").lines().take(256) {
        if !value.is_empty()
            && !value.contains(char::is_control)
            && !labels.iter().any(|s| s == value)
        {
            labels.push(value.to_owned());
        }
    }
    labels
}

pub(super) fn menu_key(text: &str) -> String {
    text.split('\t')
        .next()
        .unwrap_or_default()
        .replace('&', "")
        .trim()
        .to_string()
}

fn local_exe(exe: &Path) -> bool {
    matches!(exe.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        && exe.is_absolute()
        && exe
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
        && exe
            .to_str()
            .is_some_and(|s| !s.contains(char::is_control) && !s[2..].contains(':'))
        && exe.is_file()
}

pub(super) fn app_command(exe: &Path, files: &[PathBuf]) -> Option<Command> {
    if files.is_empty() || !local_exe(exe) {
        return None;
    }
    let mut cmd = Command::new(exe);
    cmd.args(files);
    Some(cmd)
}

unsafe fn entries(shell: HMENU) -> Vec<(i32, String)> {
    unsafe {
        let mut items = Vec::new();
        if shell.is_invalid() {
            return items;
        }
        for i in 0..GetMenuItemCount(Some(shell)) {
            let mut buf = [0u16; 512];
            let n = GetMenuStringW(shell, i as u32, Some(&mut buf), MF_BYPOSITION);
            if n <= 0 || n >= 511 || GetMenuState(shell, i as u32, MF_BYPOSITION) & 3 != 0 {
                continue;
            }
            let key = menu_key(&String::from_utf16_lossy(&buf[..n as usize]));
            if key.is_empty()
                || key.contains(char::is_control)
                || items.iter().any(|(_, v)| v == &key)
            {
                continue;
            }
            if !GetSubMenu(shell, i).is_invalid() || (1..=0x7fff).contains(&GetMenuItemID(shell, i))
            {
                items.push((i, key))
            }
        }
        items
    }
}

pub(super) unsafe fn append_pinned(shell: HMENU, short: HMENU, pins: &[String]) {
    unsafe {
        for (i, label) in entries(shell).into_iter().rev() {
            if !pins.contains(&label) {
                continue;
            }
            let sub = GetSubMenu(shell, i);
            if sub.is_invalid() {
                menu::item(
                    short.0,
                    GetMenuItemID(shell, i) as usize,
                    "\u{E8A7}",
                    &label,
                    false,
                );
            } else if RemoveMenu(shell, i as u32, MF_BYPOSITION).is_ok() {
                // Transfer ownership so the two popup guards never destroy the same submenu.
                menu::submenu(short.0, "\u{E8B7}", &label, sub.0);
            }
        }
    }
}

fn rows(raw: Option<&str>, kind: u8) -> Vec<(String, String)> {
    let text = raw.unwrap_or("7-Zip");
    if text.lines().next() != Some("!menu2") {
        if kind == 2 {
            return Vec::new();
        }
        let mut v: Vec<_> = pinned_labels(raw)
            .into_iter()
            .map(|name| (name, String::new()))
            .collect();
        for path in text
            .lines()
            .filter_map(|l| l.strip_prefix("@exe\t"))
            .take(256)
        {
            let name = Path::new(path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            v.push((name.to_string(), path.into()));
        }
        return v;
    }
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let parts = l.split('\t').collect::<Vec<_>>();
            let [k, "1", label, path] = parts.as_slice() else {
                return None;
            };
            if k.parse::<u8>().ok() != Some(kind)
                || label.trim().is_empty()
                || label.contains(char::is_control)
            {
                return None;
            }
            if !path.is_empty()
                && !(Path::new(path).is_absolute() && path.to_ascii_lowercase().ends_with(".exe"))
            {
                return None;
            }
            Some((label.to_string(), path.to_string()))
        })
        .take(512)
        .collect()
}

#[derive(Default)]
struct Icons(Vec<usize>);
impl Drop for Icons {
    fn drop(&mut self) {
        for handle in self.0.drain(..) {
            unsafe {
                windows_sys::Win32::Graphics::Gdi::DeleteObject(handle as _);
            }
        }
    }
}
#[derive(Default)]
pub(crate) struct QuickState {
    pub shares: Vec<crate::share::ShareEntry>,
    pub built: bool,
    apps: Vec<PathBuf>,
    icons: Icons,
}
impl QuickState {
    pub(crate) unsafe fn build(&mut self, shell: HMENU, root: HMENU, kind: u8) {
        unsafe {
            self.built = true;
            let raw = config().and_then(|p| fs::read_to_string(p).ok());
            for (name, path) in rows(raw.as_deref(), kind) {
                if path.is_empty() {
                    if kind == 2 {
                        let id = match bg(&name) {
                            "@cmd" => 17,
                            "@term" if crate::wt().is_some() => 18,
                            "@code" if crate::code().is_some() => 19,
                            _ => continue,
                        };
                        menu::item(root.0, id, "\u{E756}", label(bg(&name)), false);
                    } else {
                        append_pinned(shell, root, &[name]);
                    }
                    continue;
                }
                let exe = PathBuf::from(&path);
                let id = 0x9600 + self.apps.len();
                if local_exe(&exe) {
                    let icon = crate::openwith::icon_bitmap(&path, 0);
                    if icon.is_null() {
                        menu::item(root.0, id, "\u{E8A7}", &name, false)
                    } else {
                        self.icons.0.push(icon as usize);
                        menu::item_icon(root.0, id, &name, icon)
                    }
                } else {
                    menu::item_off(root.0, id, "\u{E8A7}", &name)
                }
                self.apps.push(exe);
            }
        }
    }
    pub(crate) fn apply(self, h: *mut c_void, id: u32, paths: &[PathBuf]) {
        if self
            .apps
            .get(id.wrapping_sub(0x9600) as usize)
            .and_then(|exe| app_command(exe, paths))
            .and_then(|mut c| c.spawn().ok())
            .is_none()
        {
            crate::actions::warn(h, crate::sh::menu_text::openerror());
        }
    }
}
pub(crate) fn kind(paths: &[PathBuf]) -> u8 {
    u8::from(!paths.is_empty() && paths.iter().all(|p| p.is_dir()))
}

fn available(path: &Path) -> Vec<String> {
    unsafe {
        let Ok(cm) = ui::<IContextMenu>(HWND::default(), &[path.to_owned()]) else {
            return vec![];
        };
        let Ok(m) = CreatePopupMenu() else {
            return vec![];
        };
        let _guard = menu::Popup::new(m.0);
        if cm.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL).is_err() {
            return vec![];
        }
        strip_system_zip(m);
        entries(m).into_iter().map(|(_, name)| name).collect()
    }
}
#[path = "menu_settings.rs"]
mod preferences;
pub(crate) use preferences::settings;
use preferences::{bg, label};
