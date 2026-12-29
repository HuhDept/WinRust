//! View > 3D previews. The master switch preserves the individual choices.
use super::Kind;
use crate::{menu, place_file, t, w, warn};
use std::{fs, io, sync::{OnceLock, atomic::{AtomicU32, Ordering::Relaxed}}};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

const MASTER: usize = crate::viewmode::SHORTCUT_ARROWS + 1;
pub(crate) const LAST: usize = MASTER + FORMATS.len();
const DISABLED: u32 = 1 << 31;
static OFF: AtomicU32 = AtomicU32::new(0);

// File-format names double as stable preference keys; never store menu positions.
const FORMATS: &[(Kind, &str, &str)] = &[
    (Kind::Blender, "blend", "Blender (.blend, .blend1…)"),
    (Kind::Fbx, "fbx", "Autodesk FBX"),
    (Kind::Obj, "obj", "Wavefront OBJ"),
    (Kind::Gltf, "gltf", "glTF / GLB / VRM"),
    (Kind::Stl, "stl", "STL"),
    (Kind::Mmd, "mmd", "MikuMikuDance (PMX / PMD)"),
    (Kind::Motion, "bvh", "Biovision BVH"),
    (Kind::Usd, "usd", "USD / USDA / USDC (.thumbs)"),
];

fn bit(kind: Kind) -> u32 { 1 << kind as u32 }
fn active(off: u32, kind: Kind) -> bool { off & (DISABLED | bit(kind)) == 0 }
pub(super) fn enabled(kind: Kind) -> bool { active(OFF.load(Relaxed), kind) }

fn decode(text: &str) -> u32 {
    let mut off = 0;
    for key in text.split_whitespace() {
        if key == "all" { off |= DISABLED; }
        if let Some(&(kind, _, _)) = FORMATS.iter().find(|(_, k, _)| *k == key) { off |= bit(kind); }
    }
    off
}

fn encode(off: u32) -> String {
    let mut text = String::new();
    if off & DISABLED != 0 { text.push_str("all\n"); }
    for &(kind, key, _) in FORMATS {
        if off & bit(kind) != 0 { text.push_str(key); text.push('\n'); }
    }
    text
}

fn read() -> io::Result<u32> {
    match fs::read_to_string(place_file().with_file_name("model-previews-off.txt")) {
        Ok(text) => Ok(decode(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

pub(crate) fn init() { OFF.store(read().unwrap_or_default(), Relaxed); }

pub(crate) fn changed_msg() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("WinRustModelPreviewsChanged").as_ptr()) })
}

pub(crate) fn reload(h: HWND) {
    let Ok(off) = read() else { return };
    if OFF.swap(off, Relaxed) == off { return; }
    crate::icons_only::apply(h);
}

fn toggle(mask: u32) -> io::Result<()> {
    let value = read()? ^ mask;
    let path = place_file().with_file_name("model-previews-off.txt");
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    if let Some(dir) = path.parent() { fs::create_dir_all(dir)?; }
    fs::write(&temp, encode(value))?;
    fs::rename(&temp, path)
}

pub(crate) fn command(h: HWND, id: usize) -> bool {
    let mask = if id == MASTER { DISABLED }
        else if let Some(&(kind, _, _)) = id.checked_sub(MASTER + 1).and_then(|i| FORMATS.get(i)) { bit(kind) }
        else { return false };
    if let Err(e) = toggle(mask) { warn(h, &e.to_string()); return true; }
    reload(h);
    let msg = changed_msg();
    if msg != 0 { unsafe { PostMessageW(HWND_BROADCAST, msg, h as usize, 0); } }
    true
}

pub(crate) unsafe fn append(parent: HMENU) { unsafe {
    let off = OFF.load(Relaxed);
    let menu = CreatePopupMenu();
    menu::item(menu, MASTER, "\u{E7B3}", t!("Показывать 3D-миниатюры", "Show 3D previews", ar: "إظهار معاينات ثلاثية الأبعاد", pl: "Pokaż podgląd 3D", ja: "3D プレビューを表示", pt: "Mostrar prévias 3D", zh: "显示 3D 预览", cs: "Zobrazit 3D náhledy", es: "Mostrar vistas previas 3D", de: "3D-Vorschauen anzeigen", fr: "Afficher les aperçus 3D", tr: "3B önizlemeleri göster", tw: "顯示 3D 預覽", ko: "3D 미리 보기 표시", uk: "Показувати 3D-мініатюри"), off & DISABLED == 0);
    menu::sep(menu);
    for (i, &(kind, _, label)) in FORMATS.iter().enumerate() {
        menu::item(menu, MASTER + 1 + i, "", label, off & bit(kind) == 0);
    }
    menu::submenu(parent, "\u{F158}", t!("3D-миниатюры", "3D previews", ar: "معاينات ثلاثية الأبعاد", pl: "Podgląd 3D", ja: "3D プレビュー", pt: "Prévias 3D", zh: "3D 预览", cs: "3D náhledy", es: "Vistas previas 3D", de: "3D-Vorschauen", fr: "Aperçus 3D", tr: "3B önizlemeler", tw: "3D 預覽", ko: "3D 미리 보기", uk: "3D-мініатюри"), menu);
}}

#[cfg(test)]
#[test]
fn switching_everything_off_preserves_individual_preferences() {
    let off = decode("obj\nblend\nunknown\n");
    assert!(active(off, Kind::Fbx) && !active(off, Kind::Obj));
    let saved = decode(&encode(off ^ DISABLED));
    for &(kind, _, _) in FORMATS { assert!(!active(saved, kind)); }
    assert_eq!(saved ^ DISABLED, off);
    for &(kind, _, _) in FORMATS { assert_eq!(decode(&encode(bit(kind))), bit(kind)); }
}
