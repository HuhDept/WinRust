//! Optional application groups in the desktop background menu.
use crate::*;
use std::{io::Read, path::{Component, Prefix}};

// Keep our IDs below the layout and ShellNew ranges.
const FIRST: i32 = 100;
const MAX_GROUPS: usize = 16;
const MAX_ACTIONS: usize = 16;
const MAX_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy)]
struct Owner { pid: u32, hwnd: usize }
impl Owner {
    fn alive(self) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(self.hwnd as HWND, &mut pid) != 0 && pid == self.pid }
    }
}

struct Action<'a> { label: &'a str, args: Vec<&'a str> }
struct Group<'a> { label: &'a str, owner: Option<Owner>, exe: &'a Path, actions: Vec<Action<'a>> }

fn label(s: &str) -> bool { !s.trim().is_empty() && s.chars().count() <= 120 && !s.chars().any(char::is_control) }

fn parse(text: &str) -> Option<Group<'_>> {
    let mut lines = text.lines();
    let mut header = lines.next()?.split('\t');
    let name = header.next()?;
    if !label(name) { return None; }
    let owner = match (header.next(), header.next(), header.next()) {
        (None, None, None) => None,
        (Some(pid), Some(hwnd), None) => {
            let owner = Owner { pid: pid.parse().ok()?, hwnd: hwnd.parse().ok()? };
            if owner.pid == 0 || owner.hwnd == 0 { return None; }
            Some(owner)
        }
        _ => return None,
    };
    let exe = Path::new(lines.next()?);
    if !exe.is_absolute() || !matches!(exe.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        || !exe.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) || exe.as_os_str().to_string_lossy().chars().any(char::is_control) { return None; }
    let mut actions = Vec::new();
    for line in lines {
        let mut fields = line.split('\t');
        let text = fields.next()?;
        if actions.len() == MAX_ACTIONS || !label(text) { return None; }
        let args: Vec<_> = fields.collect();
        if args.iter().any(|arg| arg.chars().any(char::is_control)) { return None; }
        actions.push(Action { label: text, args });
    }
    (!actions.is_empty()).then_some(Group { label: name, owner, exe, actions })
}

fn read(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path).ok()?.take(MAX_BYTES as u64 + 1).read_to_string(&mut text).ok()?;
    (text.len() <= MAX_BYTES).then_some(text)
}

struct Command { exe: PathBuf, owner: Option<Owner>, args: Vec<String> }

#[derive(Default)]
pub(super) struct Menu(Vec<Command>);
impl Menu {
    pub(super) unsafe fn append(&mut self, parent: HMENU) {
        let Some(dir) = env::var_os("LOCALAPPDATA") else { return };
        let Ok(entries) = fs::read_dir(PathBuf::from(dir).join(r"WinRust\desktop-menu.d")) else { return };
        let mut paths: Vec<_> = entries.take(4 * MAX_GROUPS).flatten().filter_map(|entry| {
            let path = entry.path();
            (path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("tsv")) && entry.file_type().ok()?.is_file()).then_some(path)
        }).collect();
        paths.sort_unstable();
        let mut added = 0;
        for path in paths {
            if let Some(text) = read(&path) {
                added += usize::from(unsafe { self.append_group(parent, &text) });
                if added == MAX_GROUPS { break; }
            }
        }
    }

    unsafe fn append_group(&mut self, parent: HMENU, text: &str) -> bool {
        let Some(group) = parse(text) else { return false };
        if group.owner.is_some_and(|owner| !owner.alive()) { return false; }
        let sub = unsafe { CreatePopupMenu() };
        if sub.is_null() { return false; }
        let before = self.0.len();
        for action in group.actions {
            let count = self.0.len() - before;
            unsafe { menu::item(sub, FIRST as usize + self.0.len(), "", action.label, false); }
            if unsafe { GetMenuItemCount(sub) } == count as i32 + 1 {
                self.0.push(Command { exe: group.exe.to_owned(), owner: group.owner, args: action.args.into_iter().map(str::to_owned).collect() });
            }
        }
        let count = unsafe { GetMenuItemCount(parent) };
        if self.0.len() != before {
            unsafe { menu::submenu(parent, "\u{E71D}", group.label, sub); }
            if unsafe { GetMenuItemCount(parent) } > count { return true; }
        }
        self.0.truncate(before);
        unsafe { DestroyMenu(sub); }
        false
    }

    pub(super) fn run(&self, h: HWND, id: i32) -> bool {
        let Some(Command { exe, owner, args }) = id.checked_sub(FIRST).and_then(|i| self.0.get(i as usize)) else { return false };
        if owner.is_none_or(Owner::alive) {
            let args: Vec<_> = args.iter().map(String::as_str).collect();
            if !winrust_common::launch::executable_args(exe, &args) {
                warn(h, &exe.to_string_lossy());
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applications_keep_arguments_separate_and_reject_other_targets() {
        let group = parse("Workbench\r\nC:\\Program Files\\Workbench.exe\r\nCreate\t--create\twith spaces\t\r\nExit\t--exit\r\n").unwrap();
        assert_eq!(group.actions[0].args, ["--create", "with spaces", ""]);
        for bad in ["relative.exe", "C:relative.exe", "C:\\app.cmd", r"\\server\share\app.exe", "C:\\a.exe\0"] {
            assert!(parse(&format!("App\n{bad}\nRun")).is_none());
        }
        assert!(parse("App\t0\t1\nC:\\app.exe\nRun").is_none());
        assert!(parse("App\nC:\\app.exe").is_none());
    }

    #[test]
    fn menu_omits_invalid_or_dead_groups_and_does_not_claim_other_ids() {
        unsafe {
            let parent = CreatePopupMenu();
            assert!(!parent.is_null());
            let mut choices = Menu::default();
            choices.append_group(parent, "App\t1\t1\nC:\\app.exe\nRun");
            choices.append_group(parent, "App\nrun.cmd\nRun");
            assert_eq!(GetMenuItemCount(parent), 0);
            choices.append_group(parent, "App\nC:\\app.exe\nRun\t--arg\nOther");
            assert_eq!(GetMenuItemCount(parent), 1);
            let sub = GetSubMenu(parent, 0);
            assert_eq!(GetMenuItemCount(sub), 2);
            assert_eq!(GetMenuItemID(sub, 1), FIRST as u32 + 1);
            assert!(!choices.run(ptr::null_mut(), 0));
            assert!(!choices.run(ptr::null_mut(), 1000));

            let hwnd = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), 0, 0, 0, 0, 0,
                HWND_MESSAGE, ptr::null_mut(), ptr::null_mut(), ptr::null());
            assert!(!hwnd.is_null());
            let owned = format!("Owned App\t{}\t{}\nC:\\app.exe\nRun", std::process::id(), hwnd as usize);
            assert!(choices.append_group(parent, &owned));
            assert_ne!(DestroyWindow(hwnd), 0);
            // An open popup may outlive its owner. Its stale action must still be consumed.
            assert!(choices.run(ptr::null_mut(), FIRST + 2));
            DestroyMenu(parent);
        }
    }
}
