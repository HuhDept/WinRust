//! The small part of the script-mod metadata the store needs: head comments, permissions, paths, template.
use std::path::PathBuf;
use winrust_common::{tr, trf};

/// `// name: ...`, `// author: ...`, `// description: ...`, `// permissions: ...` from the head comment.
pub(crate) fn header<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    src.trim_start_matches('\u{FEFF}').lines().take_while(|l| l.trim_start().starts_with("//") || l.trim().is_empty()).find_map(|l| {
        let (k, v) = l.trim_start().trim_start_matches('/').split_once(':')?;
        k.trim().eq_ignore_ascii_case(key).then(|| v.trim())
    })
}

/// Where a mod keeps its own files (`<dir>\settings\<name>.ini`, `<dir>\logs\<name>.log`).
#[derive(Clone)]
pub(crate) struct Ctx {
    pub(crate) name: String,
    pub(crate) dir: PathBuf,
}
impl Ctx {
    fn file(&self, kind: &str, ext: &str) -> PathBuf {
        self.dir.join(kind).join(format!("{}.{ext}", self.name))
    }
    pub(crate) fn log_file(&self) -> PathBuf {
        self.file("logs", "log")
    }
    pub(crate) fn settings_file(&self) -> PathBuf {
        self.file("settings", "ini")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Perms {
    pub(crate) clipboard: bool,
    pub(crate) windows: bool,
    pub(crate) system: bool,
    pub(crate) keyboard: bool,
    pub(crate) net: Vec<String>,
}

/// `// permissions: clipboard, windows, net:api.example.com other.org` from the head comment.
pub(crate) fn perms_of(src: &str) -> Perms {
    let mut p = Perms::default();
    let Some(line) = header(src, "permissions") else { return p };
    let mut net = false;
    for w in line.split([',', ' ']).map(str::trim).filter(|w| !w.is_empty()) {
        let w = w.to_ascii_lowercase();
        match w.split_once(':') {
            Some(("net", h)) => {
                net = true;
                if !h.is_empty() {
                    p.net.push(h.to_string());
                }
            }
            _ if w == "clipboard" => p.clipboard = true,
            _ if w == "windows" => p.windows = true,
            _ if w == "system" => p.system = true,
            _ if w == "keyboard" => p.keyboard = true,
            _ if net && w.contains('.') => p.net.push(w),
            _ => net = false,
        }
    }
    p
}

impl Perms {
    /// True when the mod can read what the user has (same set `may_open_for` treats as sensitive in rust-search).
    pub(crate) fn reads_sensitive(&self) -> bool {
        self.clipboard || self.windows || self.system || !self.net.is_empty()
    }

    /// One line per permission, in words, for the store's install dialog.
    pub(crate) fn describe(&self) -> Vec<String> {
        let mut v = vec![];
        if self.clipboard {
            v.push(tr!("rust_search.clipboard_read_and_change").to_string());
        }
        if self.windows {
            v.push(tr!("rust_search.windows_see_switch_move_and").to_string());
        }
        if self.system {
            v.push(tr!("rust_search.system_cpu_memory_battery_volume").to_string());
        }
        if self.keyboard {
            v.push(tr!("rust_search.keyboard_press_keys_and_type").to_string());
        }
        if !self.net.is_empty() {
            v.push(trf!("rust_search.network_only", self.net.join(", ")));
        }
        v
    }
}

/// What "New mod" in the store writes: a working mod that shows every kind of block, ready to edit.
pub(crate) const TEMPLATE: &str = r#"// name: My mod
// author: your-github-name
// description: what it does, in one short line
// permissions: clipboard
//
// Permissions you can add: clipboard, windows, system, keyboard, net:api.example.com
// Docs: https://github.com/HuhDept/WinRust/blob/main/mods/README.md
// Save the file and open the search card (Alt+Space): the mod reloads. print(...) goes to the mod's log.

hotkey "Win+Shift+D" {
    copy(now())
    say(`Copied ${now()}`)
}

command "Hello from my mod" {
    say("It works!")
}

// every 30.min {
//     say("Time to stretch")
// }

// at "09:00" { open("https://calendar.google.com") }

// widget "Clock" 1.min { time() }

// search q {
//     if q.starts_with("hi ") { [`Hello, ${q.sub_string(3)}!`] }
// }

// on window_opened(w) {          // needs: windows
//     if w.app == "Telegram" { w.snap("right") }
// }

// expand ";mail" { "me@example.com" }   // needs: keyboard
"#;

/// An unchecked mod has no signed hash to compare against and can read what the user has: one Yes next to a warning
/// is too little, so the dialog asks a second time.
pub(crate) fn needs_second_ask(checked: bool, perms: &Option<Perms>) -> bool {
    !checked && perms.as_ref().is_some_and(Perms::reads_sensitive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unchecked_mod_that_can_read_the_users_data_is_asked_twice() {
        let harmless = Some(Perms::default());
        let reading = Some(Perms { clipboard: true, ..Perms::default() });
        let keyboard_only = Some(Perms { keyboard: true, ..Perms::default() });
        assert!(needs_second_ask(false, &reading));
        assert!(needs_second_ask(false, &Some(Perms { net: vec!["a.example".into()], ..Perms::default() })));
        assert!(!needs_second_ask(true, &reading), "a checked mod's hash was verified");
        assert!(!needs_second_ask(false, &harmless));
        assert!(!needs_second_ask(false, &keyboard_only), "typing is not reading the user's data");
        assert!(!needs_second_ask(false, &None), "a command mod runs the commands it shows");
    }

    #[test]
    fn head_comment_and_permissions_are_read() {
        assert_eq!(header(TEMPLATE, "name"), Some("My mod"));
        let p = perms_of("// permissions: clipboard, windows, net:api.example.com other.org\ncommand x { 1 }");
        assert!(p.clipboard && p.windows && !p.system && !p.keyboard);
        assert_eq!(p.net, vec!["api.example.com".to_string(), "other.org".to_string()]);
        assert!(perms_of(TEMPLATE).clipboard);
    }
}
