//! Exercise the installer callbacks without linking the elevated launcher.
#![cfg(windows)]
#![allow(dead_code, unused_imports)]
#[macro_use]
extern crate winrust_common;
use std::{fs, path::{Path, PathBuf}, sync::atomic::Ordering::Relaxed};

use winrust_common::install::owned;
#[path = "../src/install/put.rs"] mod copy;
#[path = "../src/install/wintools_links.rs"] mod wintools_links;
use copy::staging;
#[path = "../src/update/swap.rs"] mod update;
#[path = "../src/install/tools/mod.rs"] mod tools;
#[path = "../src/voice_plugin.rs"] mod voice_plugin;
use copy::put;
use tools::*;

// Minimal host for the production registration.
struct Tr(&'static str, &'static str, &'static str, &'static str, &'static str);
const APPS: u8 = 2;
type Action = fn() -> Result<(), String>;
struct Plugin {
    name: &'static str, title: Tr, desc: Tr, warn: Tr, group: u8,
    installed: fn() -> bool, actions: Option<(Action, Action)>,
    settings: bool, bulk: bool, glyph: &'static str,
}

fn program_files() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("voice-{}-{:?}", std::process::id(), std::thread::current().id()))
}

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); }
}

mod i18n {
    pub use winrust_common::{adaptive_brightness, ipv4_backup, reg, tables, terminal, wintools};
    pub mod install {
        use super::super::*;
        pub fn component_exe_paths(id: &str) -> Vec<PathBuf> {
            let root = winrust_common::launch::program_files_dir();
            winrust_common::install::component_exe_paths(id).iter().map(|p| {
                let relative = p.strip_prefix(&root).unwrap();
                assert_eq!(relative, Path::new(r"voice-input\voice-input.exe"));
                program_files().join(relative)
            }).collect()
        }
    }
    pub mod proc {
        use super::super::*;
        pub fn kill_exe(p: &Path) { assert_eq!(p, program_files().join("voice-input/voice-input.exe")); }
    }
}

fn with_payload<T>(need: &[&str], f: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    assert_eq!(need, ["voice-input.exe"]);
    f(&program_files())
}

fn start_lnk(label: &str) -> PathBuf {
    assert_eq!(label, "WinRust Voice Input");
    program_files().join("shortcut.lnk")
}

fn shortcut(link: &Path, target: &Path, args: &str) -> Result<(), String> {
    assert!(args.is_empty());
    fs::write(link, target.to_str().unwrap()).map_err(|e| e.to_string())
}

// Stand in for the shell's shortcut target comparison. Never execute PowerShell.
fn run(program: &str, args: &[&str]) -> Result<(), String> {
    assert_eq!(program, "powershell");
    let link = start_lnk("WinRust Voice Input");
    let target = fs::read_to_string(link).unwrap();
    let script = args.last().unwrap();
    if script.contains(&format!("TargetPath -ne '{}'", target.replace('\'', "''"))) {
        Ok(())
    } else {
        Err("different shortcut target".into())
    }
}

fn soft(_: &str, result: Result<(), String>) { result.unwrap(); }

// Unrelated tool callbacks in the shared module must never reach these adapters.
fn cfg_path() -> PathBuf { unreachable!() }
fn out(_: &str, _: &[&str]) -> Result<String, String> { unreachable!() }
fn reg_dword(_: &str, _: &str) -> Option<u32> { unreachable!() }
fn reg_str(_: &str, _: &str) -> Option<String> { unreachable!() }
fn reg_add_none(_: &str, _: &str) -> Result<(), String> { unreachable!() }
fn reg_add_dword(_: &str, _: &str, _: u32) -> Result<(), String> { unreachable!() }
fn reg_add_str(_: &str, _: &str, _: &str) -> Result<(), String> { unreachable!() }
fn reg_del_val(_: &str, _: &str) -> Result<(), String> { unreachable!() }
fn reg_del_tree(_: &str) -> Result<(), String> { unreachable!() }

#[test]
fn voice_input_lifecycle_registered_install_and_removal() {
    let root = program_files();
    fs::create_dir(&root).unwrap();
    let _fixture = Fixture(root.clone());
    let plugin = voice_plugin::VOICE_PLUGIN;
    assert_eq!(plugin.name, "voice-input");
    assert_eq!(plugin.group, APPS);
    let (install, uninstall) = plugin.actions.unwrap();
    let dir = root.join("voice-input");
    let exe = dir.join("voice-input.exe");
    let link = root.join("shortcut.lnk");
    fs::write(root.join("voice-input.exe"), b"fixture").unwrap();
    assert!(!(plugin.installed)());
    install().unwrap();
    assert!((plugin.installed)());
    assert_eq!(fs::read(&exe).unwrap(), b"fixture");
    assert_eq!(fs::read_to_string(&link).unwrap(), exe.to_str().unwrap());
    assert_eq!(fs::read(dir.join("LICENSE.txt")).unwrap(),
        concat!(include_str!("../plugins/voice-input/LICENSE.txt"), "\n", include_str!("../plugins/voice-input/WHISPER-NOTICES.txt")).as_bytes());
    uninstall().unwrap();
    assert!(!dir.exists());
    assert!(!link.exists());
    assert!(!(plugin.installed)());
    uninstall().unwrap();
}

#[test]
fn voice_input_lifecycle_preserves_unowned_files_and_retargeted_link() {
    let root = program_files();
    fs::create_dir(&root).unwrap();
    let _fixture = Fixture(root.clone());
    let dir = root.join("voice-input");
    fs::create_dir(&dir).unwrap();
    let notes = dir.join("notes.txt");
    fs::write(&notes, "keep").unwrap();
    fs::write(root.join("voice-input.exe"), b"fixture").unwrap();
    let (install, uninstall) = voice_plugin::VOICE_PLUGIN.actions.unwrap();
    install().unwrap();
    let license = dir.join("LICENSE.txt");
    let link = root.join("shortcut.lnk");
    fs::write(&license, "replacement").unwrap();
    fs::write(&link, "other.exe").unwrap();
    uninstall().unwrap();
    uninstall().unwrap();
    assert!(!dir.join("voice-input.exe").exists());
    assert_eq!(fs::read_to_string(notes).unwrap(), "keep");
    assert_eq!(fs::read_to_string(link).unwrap(), "other.exe");
    assert!(license.is_file(), "a replacement license must survive");
    assert_eq!(fs::read_to_string(license).unwrap(), "replacement");
}
