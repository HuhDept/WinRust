//! Which command buttons and entries of the left pane are shown (#3607): all of them, less those unticked in the menu a
//! right-click on a toolbar button or on a heading of the pane opens. One file for all windows, a name per line.
use super::*;
use std::sync::atomic::AtomicU32;

/// The names in the file. The first seven are the command buttons, in the order of `CMD_GLYPHS`.
const NAMES: [&str; 15] = ["cut", "copy", "paste", "rename", "delete", "powershell", "powershell-admin", "home", "recent", "recycle-bin", "this-pc", "drives", "network", "computers", "map-drive"];
pub(crate) const HOME: usize = 7;
pub(crate) const RECENT_FILES: usize = 8;
pub(crate) const RECYCLE_BIN: usize = 9;
pub(crate) const PC: usize = 10;
pub(crate) const DRIVE_LIST: usize = 11;
pub(crate) const NET: usize = 12;
pub(crate) const COMPUTERS: usize = 13;
pub(crate) const MAP_DRIVE: usize = 14;
const ONEDRIVE_ROW: usize = NAMES.len(); // has its own marker file

static HIDDEN: AtomicU32 = AtomicU32::new(0); // a bit per name

pub(crate) fn shown(part: usize) -> bool { HIDDEN.load(Relaxed) & (1 << part) == 0 }

fn file() -> PathBuf { onedrive_marker().with_file_name("explorer-hidden-parts.txt") }

fn parse(text: &str) -> u32 { text.lines().filter_map(|l| NAMES.iter().position(|n| *n == l.trim())).fold(0, |bits, i| bits | 1 << i) }

fn write_out(bits: u32) -> String { NAMES.iter().enumerate().filter(|(i, _)| bits & (1 << i) != 0).map(|(_, n)| format!("{n}\r\n")).collect() }

/// Reads the file again; true if another window changed it.
pub(crate) fn reload() -> bool {
    let bits = parse(&std::fs::read_to_string(file()).unwrap_or_default());
    HIDDEN.swap(bits, Relaxed) != bits
}

fn label(part: usize) -> &'static str {
    match part {
        HOME => home_row_label(),
        RECENT_FILES => recent_label(),
        RECYCLE_BIN => bin_row_label(),
        PC => pc_label(),
        DRIVE_LIST => drives_label(),
        NET => network_label(),
        COMPUTERS => computers_label(),
        MAP_DRIVE => map_drive_label(),
        ONEDRIVE_ROW => "OneDrive",
        button => tip_text(CMD + button as i32),
    }
}

/// The menu at the pointer that shows and hides the command buttons, or the entries of the left pane. `h`: the folder window.
pub(crate) unsafe fn choose(h: HWND, pane: bool) {
    let mut parts: Vec<usize> = if pane { (HOME..NAMES.len()).collect() } else { (0..HOME).collect() };
    if pane && onedrive().is_some() { parts.insert(1, ONEDRIVE_ROW); }
    let m = CreatePopupMenu();
    for &p in &parts {
        let on = if p == ONEDRIVE_ROW { !onedrive_hidden() } else { shown(p) };
        menu::item(m, p + 1, if p < HOME { CMD_GLYPHS[p] } else { "" }, label(p), on);
    }
    let Some(part) = (menu::track(h, m) as usize).checked_sub(1) else { return };
    let saved = if part == ONEDRIVE_ROW { set_onedrive_hidden(!onedrive_hidden()) } else {
        let bits = HIDDEN.load(Relaxed) ^ (1 << part);
        let f = file();
        f.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&f, write_out(bits)))
    };
    if let Err(e) = saved { crate::warn(h, &e.to_string()); return; }
    reload();
    refresh();
    let message = pins::changed_msg(); // the other windows follow now, not only when activated
    if message != 0 { PostMessageW(HWND_BROADCAST, message, h as usize, 0); }
}

/// Lays the toolbar and the pane out again.
pub(crate) fn refresh() {
    nav_refresh();
    let bar = ST.with_borrow(|st| st.tab);
    if !bar.is_null() { unsafe { place_edit(bar); InvalidateRect(bar, ptr::null(), 0); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_keeps_what_was_hidden_and_ignores_what_it_does_not_know() {
        assert_eq!(parse(""), 0, "everything is shown by default");
        let bits = 1 << 2 | 1 << HOME | 1 << MAP_DRIVE;
        assert_eq!(write_out(bits), "paste\r\nhome\r\nmap-drive\r\n");
        assert_eq!(parse(&write_out(bits)), bits);
        assert_eq!(parse("something newer\nhome\n"), 1 << HOME);
        assert_eq!(CMD_GLYPHS.len(), HOME);
    }
}
