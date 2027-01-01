//! Share submenu: Windows 11 ModernSharing, the program that syncs the files (OneDrive), auto-detected apps (Telegram, LocalSend), and `share.txt` targets.
mod cloud;
mod config;
mod system;

pub use config::{CustomTarget, expand_placeholders, ext_matches, load_config};
use config::{detect_localsend, detect_telegram, is_batch_target, open_config_file};
use system::show_system_share;

use std::{path::PathBuf, process::Command, ptr};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::{CreatePopupMenu, HMENU, SW_SHOWNORMAL}},
};
use winrust_common::{tr, trf};
use crate::{menu, w, warn};

pub const MENU_SHARE_BASE: u32 = 0x9100;
const MENU_SHARE_MAX: u32 = 0x91FF;


#[derive(Clone, Debug)]
pub enum ShareKind {
    SystemShare,
    Cloud(cloud::Cloud),
    Telegram(PathBuf),
    LocalSend(PathBuf),
    Custom(CustomTarget),
    OpenConfig,
}

#[derive(Clone, Debug)]
pub struct ShareEntry {
    pub id: u32,
    pub glyph: &'static str,
    pub label: String,
    pub kind: ShareKind,
    pub sep_before: bool,
}

pub fn build_entries(paths: &[PathBuf]) -> Vec<ShareEntry> {
    let cfg = load_config();
    let mut out = Vec::new();
    let mut next_id = MENU_SHARE_BASE;
    let mut push = |glyph: &'static str, label: String, kind: ShareKind, sep_before: bool| {
        if next_id <= MENU_SHARE_MAX {
            out.push(ShareEntry { id: next_id, glyph, label, kind, sep_before });
            next_id += 1;
        }
    };

    push(
        "\u{E72D}",
        tr!("rust_explorer.windows_share").into(),
        ShareKind::SystemShare,
        false,
    );

    if !paths.is_empty() && paths.iter().all(|p| p.is_file()) {
        if let Some(c) = cloud::detect(paths) { push("\u{E753}", c.name.clone(), ShareKind::Cloud(c), false); }
        if let Some(tg) = detect_telegram() { push("\u{E724}", "Telegram".into(), ShareKind::Telegram(tg), false); }
    }
    if let Some(ls) = detect_localsend() { push("\u{E701}", "LocalSend".into(), ShareKind::LocalSend(ls), false); }

    let mut first_custom = true;
    for target in cfg.targets {
        if !ext_matches(&target.exts, paths) { continue; }
        push("\u{E8A7}", target.label.clone(), ShareKind::Custom(target), first_custom);
        first_custom = false;
    }
    push(
        "\u{E713}",
        tr!("rust_explorer.edit_3").into(),
        ShareKind::OpenConfig,
        true,
    );
    out
}

pub unsafe fn append_submenu(parent_menu: HMENU, paths: &[PathBuf]) -> Vec<ShareEntry> {
    let entries = build_entries(paths);
    if entries.is_empty() { return entries; }
    let sub = unsafe { CreatePopupMenu() };
    for e in &entries {
        if e.sep_before { unsafe { menu::sep(sub) }; }
        unsafe { menu::item(sub, e.id as usize, e.glyph, &e.label, false) };
    }
    let lbl = tr!("rust_explorer.share");
    unsafe { menu::submenu(parent_menu, "\u{E72D}", lbl, sub) };
    entries
}

pub fn is_share_id(id: u32) -> bool { (MENU_SHARE_BASE..=MENU_SHARE_MAX).contains(&id) }

pub fn execute(h: HWND, id: u32, entries: &[ShareEntry], paths: &[PathBuf]) -> bool {
    let Some(entry) = entries.iter().find(|e| e.id == id) else { return false };
    match &entry.kind {
        ShareKind::SystemShare => {
            if let Err(e) = show_system_share(h, paths) {
                let msg = trf!("rust_explorer.couldn_t_open_windows_share", e);
                warn(h, &msg);
            }
        }
        ShareKind::Cloud(c) => {
            if let Err(e) = cloud::show(h, c, paths) { warn(h, &format!("{}: {e}", c.name)); }
        }
        ShareKind::Telegram(exe) => {
            let mut cmd = Command::new(exe);
            cmd.arg("-sendpath");
            for p in paths { cmd.arg(p); }
            if let Some(dir) = exe.parent() { cmd.current_dir(dir); }
            let _ = cmd.spawn();
        }
        ShareKind::LocalSend(exe) => {
            let mut cmd = Command::new(exe);
            for p in paths { cmd.arg(p); }
            let _ = cmd.spawn();
        }
        ShareKind::Custom(target) => {
            let args = expand_placeholders(&target.args, paths, is_batch_target(&target.exe));
            let cwd = paths.first().and_then(|p| p.parent()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let (verb_w, exe_w, args_w, cwd_w) = (w("open"), w(&target.exe), w(&args), w(&cwd));
            unsafe {
                ShellExecuteW(
                    h, verb_w.as_ptr(), exe_w.as_ptr(),
                    if args.is_empty() { ptr::null() } else { args_w.as_ptr() },
                    if cwd.is_empty() { ptr::null() } else { cwd_w.as_ptr() },
                    SW_SHOWNORMAL,
                );
            }
        }
        ShareKind::OpenConfig => open_config_file(h),
    }
    true
}

