//! Lightweight native Win32 settings dialog for `.rhai` script mods.
//! Reads optional `// @setting key | label | kind | options` metadata from the mod file plus current values from
//! `%APPDATA%\WinRust\mods\settings\<name>.ini`, renders theme-matched toggles, enum cyclers, numeric steppers, and
//! live hex colour swatches, and writes changes back while immediately reloading mods (`load_mods`).

use super::*;
use std::path::PathBuf;
use windows_sys::Win32::Graphics::GdiPlus::{CombineModeReplace, GdipSetClipRectI};
use winrust_common::mods::parts::parse_color;

const WW: i32 = 580;
const WH: i32 = 640;
const TITLE_H: i32 = 46;
const SIDE: i32 = 24;
const UPDATE_BADGE_R: (i32, i32, i32, i32) = (WW - 274, 10, WW - 52, TITLE_H - 10);
const SEARCH_R: (i32, i32, i32, i32) = (SIDE, 54, WW - SIDE - 12, 84);
const LIST_TOP: i32 = 94;
const FOOT_H: i32 = 58;
const ROW_H: i32 = 44;
const ROW_GAP: i32 = 6;

const F_TITLE: usize = 0;
const F_BODY: usize = 1;
const F_SMALL: usize = 2;
const F_BOLD: usize = 3;

const SWATCH_PRESETS: [&str; 12] = [
    "#30D158", "#FFD60A", "#FF9F0A", "#FF453A",
    "#38BDF8", "#0A84FF", "#00F5D4", "#9B5DE5",
    "#F15BB5", "#80ED99", "#FFAD60", "#FFFFFF",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FieldKind {
    Bool,
    Enum(Vec<String>),
    Int(i64, i64),
    Color,
    Font,
    Action,
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RowItem {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    pub value: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Close,
    UpdateBadge,
    Search,
    RowControl(usize),
    Minus(usize),
    Plus(usize),
    Swatch(usize),
    Save,
    OpenIni,
    Reset,
    GitHub,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum UpdateStatus {
    Checking,
    UpToDate,
    Available(String),
    Updating,
    Offline,
}

static UPDATE_STATUS: std::sync::Mutex<(String, UpdateStatus)> = std::sync::Mutex::new((String::new(), UpdateStatus::Checking));

pub(crate) fn byteon_update_available() -> Option<String> {
    match UPDATE_STATUS.lock().ok()?.1.clone() {
        UpdateStatus::Available(v) => Some(v),
        _ => None,
    }
}

pub(crate) fn refresh_update_status_async(hw: isize) {
    let cur_ver = winrust_common::mods::dir()
        .and_then(|d| fs::read_to_string(d.join("byteon-stats.rhai")).ok())
        .and_then(|s| script::header(&s, "version").map(|v| v.trim().trim_start_matches('v').trim_start_matches('V').to_string()))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "2.4.0".to_string());
    spawn_update_check(hw, cur_ver);
}

fn parse_semver(s: &str) -> Option<(u32, u32, u32)> {
    let clean = s.trim().trim_start_matches('v').trim_start_matches('V');
    let core = clean.split(|c: char| !c.is_ascii_digit() && c != '.').next()?;
    let mut it = core.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let patch = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn parse_latest_version(body: &str) -> Option<String> {
    if let Some(v) = script::header(body, "version") {
        let v = v.trim().trim_start_matches('v').trim_start_matches('V');
        if parse_semver(v).is_some() {
            return Some(v.to_string());
        }
    }
    for line in body.lines().take(20) {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("## v").or_else(|| t.strip_prefix("## V")) {
            let ver = rest.split_whitespace().next().unwrap_or("").trim();
            if parse_semver(ver).is_some() {
                return Some(ver.to_string());
            }
        }
    }
    None
}

fn spawn_update_check(hw: isize, current_ver: String) {
    if let Ok(mut st) = UPDATE_STATUS.lock() {
        *st = (current_ver.clone(), UpdateStatus::Checking);
    }
    std::thread::spawn(move || {
        let remote = winrust_common::mods::fetch("https://raw.githubusercontent.com/alimul-avro/ByteOn-WinRust/main/mods/byteon-stats.rhai")
            .and_then(|s| parse_latest_version(&s))
            .or_else(|| {
                winrust_common::mods::fetch("https://raw.githubusercontent.com/alimul-avro/ByteOn-WinRust/main/CHANGELOG.md")
                    .and_then(|s| parse_latest_version(&s))
            });
        let next = match remote {
            Some(latest) if is_newer_version(&latest, &current_ver) => UpdateStatus::Available(latest),
            Some(_) => UpdateStatus::UpToDate,
            None => UpdateStatus::Offline,
        };
        if let Ok(mut st) = UPDATE_STATUS.lock() {
            *st = (current_ver, next);
        }
        let h = hw as HWND;
        unsafe {
            if !h.is_null() && IsWindow(h) != 0 {
                InvalidateRect(h, null(), 0);
            }
        }
    });
}

pub(crate) fn launch_byteon_updater() {
    launch_byteon_updater_mode(false);
}

fn launch_byteon_updater_mode(silent: bool) {
    if !silent {
        if let Ok(mut st) = UPDATE_STATUS.lock() {
            st.1 = UpdateStatus::Updating;
        }
        island_flash_update("net", 0x0A84FF, "Downloading ByteOn update…");
    }
    std::thread::spawn(move || {
        // Always try to refresh Update.ps1 from ByteOn-WinRust main so older PCs never run a stale updater
        let local_updater = std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("ByteOn-WinRust").join("Update.ps1"));
        if let Some(ref dst) = local_updater {
            if let Some(fresh) = winrust_common::mods::fetch(
                "https://raw.githubusercontent.com/alimul-avro/ByteOn-WinRust/main/scripts/update.ps1",
            ) {
                if fresh.contains("ByteOn-WinRust") {
                    if let Some(parent) = dst.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ = fs::write(dst, fresh);
                }
            }
        }
        let candidates = [
            local_updater,
            Some(PathBuf::from(r"D:\Projects\ByteOn-WinRust\scripts\update.ps1")),
        ];
        for c in candidates.into_iter().flatten() {
            if c.is_file() {
                let extra = if silent { " -Silent" } else { "" };
                let args = format!("-NoProfile -ExecutionPolicy Bypass -File \"{}\"{}", c.display(), extra);
                let show = if silent { SW_SHOWMINNOACTIVE } else { SW_SHOWNORMAL };
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("powershell.exe").as_ptr(), wide(&args).as_ptr(), null(), show);
                }
                return;
            }
        }
        if !silent {
            unsafe {
                ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("https://github.com/alimul-avro/ByteOn-WinRust/releases/latest").as_ptr(), null(), null(), SW_SHOWNORMAL);
            }
        }
    });
}

fn island_flash_update(icon: &str, accent_rgb: u32, text: &str) {
    let seq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_millis() as u64);
    let _ = winrust_common::mods::write_island_alert(&winrust_common::mods::IslandAlert {
        seq,
        icon: icon.to_string(),
        accent_rgb,
        level: -1,
        ms: 3600,
        text: text.to_string(),
    });
}

fn read_auto_update_enabled() -> bool {
    let Some(dir) = winrust_common::mods::dir() else { return true };
    let ini = dir.join("settings").join("byteon-stats.ini");
    let Ok(txt) = fs::read_to_string(&ini) else { return true };
    for line in txt.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("auto_update") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let v = val.trim().to_ascii_lowercase();
                if matches!(v.as_str(), "false" | "0" | "no" | "off") {
                    return false;
                }
            }
        }
    }
    true
}

fn is_standalone_per_user_install() -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return false };
    let Ok(exe) = std::env::current_exe() else { return false };
    let base = PathBuf::from(local).join("ByteOn-WinRust");
    exe.starts_with(&base) && base.join("Update.ps1").is_file()
}

/// Starts a single lightweight background thread that checks for ByteOn-WinRust updates on startup
/// (after 15s) and every 4 hours, notifying via the Dynamic Island and auto-updating when enabled.
pub fn start_background_updater() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(15));
            let mut last_handled = String::new();
            loop {
                if let Some(mods_dir) = winrust_common::mods::dir() {
                    let mod_path = mods_dir.join("byteon-stats.rhai");
                    if let Ok(local_src) = fs::read_to_string(&mod_path) {
                        let current_ver = script::header(&local_src, "version")
                            .map(|v| v.trim().trim_start_matches('v').trim_start_matches('V').to_string())
                            .filter(|v| !v.is_empty())
                            .unwrap_or_else(|| "2.4.0".to_string());
                        if let Some(remote_src) = winrust_common::mods::fetch(
                            "https://raw.githubusercontent.com/alimul-avro/ByteOn-WinRust/main/mods/byteon-stats.rhai",
                        ) {
                            if let Some(latest_ver) = parse_latest_version(&remote_src) {
                                let is_newer = is_newer_version(&latest_ver, &current_ver);
                                if let Ok(mut st) = UPDATE_STATUS.lock() {
                                    *st = (
                                        current_ver.clone(),
                                        if is_newer { UpdateStatus::Available(latest_ver.clone()) } else { UpdateStatus::UpToDate },
                                    );
                                }
                                if is_newer && last_handled != latest_ver {
                                    last_handled = latest_ver.clone();
                                    if read_auto_update_enabled() {
                                        if is_standalone_per_user_install() {
                                            // Per-user standalone install: zero UAC, full verified bundle auto-update
                                            island_flash_update("net", 0x0A84FF, &format!("Updating ByteOn to v{latest_ver}…"));
                                            launch_byteon_updater_mode(true);
                                        } else {
                                            // System-wide install: auto-update the .rhai mod silently without UAC popup
                                            if script::header(&remote_src, "name").is_some()
                                                && winrust_common::mods::install("byteon-stats.rhai", &remote_src).is_ok()
                                            {
                                                island_flash_update("charging", 0x34C759, &format!("Updated ByteOn to v{latest_ver}"));
                                            } else {
                                                island_flash_update("net", 0x0A84FF, &format!("Update available: v{latest_ver}"));
                                            }
                                        }
                                    } else {
                                        island_flash_update("net", 0x0A84FF, &format!("Update available: v{latest_ver}"));
                                    }
                                }
                            }
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(4 * 3600));
            }
        });
    });
}

#[derive(Default)]
struct WinState {
    hwnd: isize,
    main: isize,
    scale: f32,
    fonts: Vec<isize>,
    title: String,
    version: String,
    ini_path: PathBuf,
    rows: Vec<RowItem>,
    undo: Vec<Vec<RowItem>>,
    filter: String,
    searching: bool,
    scroll: i32,
    bar: store_scroll::Bar,
    hover: Option<Hit>,
    editing: Option<usize>,
    selected: Option<usize>,
    pending_high: Option<u16>,
    dirty: bool,
    auto_apply: bool,
    saved_at: Option<std::time::Instant>,
}

thread_local! {
    static MS: RefCell<WinState> = RefCell::new(WinState::default());
    static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() };
}

fn ms<R>(f: impl FnOnce(&mut WinState) -> R) -> R {
    MS.with(|s| f(&mut s.borrow_mut()))
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

fn hex_to_rgb(s: &str) -> Option<Rgb> {
    let c = parse_color(s)?;
    Some((((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8))
}

/// Parses `// @setting key | label | kind | options` lines from a `.rhai` source file.
pub(crate) fn parse_schema(src: &str) -> Vec<(String, String, FieldKind)> {
    let mut out = Vec::new();
    for line in src.lines() {
        let s = line.trim();
        let Some(rest) = s.strip_prefix("//").map(str::trim).and_then(|r| r.strip_prefix("@setting ")) else {
            continue;
        };
        let parts: Vec<&str> = rest.split('|').map(str::trim).collect();
        if parts.is_empty() || parts[0].is_empty() {
            continue;
        }
        let key = parts[0].to_string();
        let label = parts.get(1).filter(|l| !l.is_empty()).map_or_else(|| key.replace('_', " "), |l| (*l).to_string());
        let kind_str = parts.get(2).copied().unwrap_or("text").to_ascii_lowercase();
        let opts = parts.get(3).copied().unwrap_or("");
        let kind = match kind_str.as_str() {
            "bool" => FieldKind::Bool,
            "color" => FieldKind::Color,
            "enum" => {
                let choices: Vec<String> = opts.split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_string).collect();
                if choices.is_empty() { FieldKind::Text } else { FieldKind::Enum(choices) }
            }
            "int" => {
                let (lo, hi) = opts
                    .split_once("..")
                    .and_then(|(a, b)| Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?)))
                    .unwrap_or((0, 100));
                FieldKind::Int(lo, hi)
            }
            _ => FieldKind::Text,
        };
        out.push((key, label, kind));
    }
    out
}

fn infer_kind(val: &str) -> FieldKind {
    let t = val.trim();
    if t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false") {
        FieldKind::Bool
    } else if t.starts_with('#') && (t.len() == 7 || t.len() == 4) && parse_color(t).is_some() {
        FieldKind::Color
    } else if t.parse::<i64>().is_ok() {
        FieldKind::Int(0, 10000)
    } else {
        FieldKind::Text
    }
}

/// Combines optional `@setting` metadata from `.rhai` with live `key = value` entries from `.ini`.
pub(crate) fn load_rows(rhai_src: &str, ini_src: &str) -> Vec<RowItem> {
    let mut kv: Vec<(String, String)> = Vec::new();
    for l in ini_src.lines() {
        let l = l.trim_start_matches('\u{FEFF}');
        if l.trim_start().starts_with(['#', ';']) {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            kv.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let schema = parse_schema(rhai_src);
    let mut rows = Vec::new();
    let mut used = Vec::new();
    for (key, label, kind) in schema {
        if let Some((_, val)) = kv.iter().find(|(k, _)| k == &key) {
            rows.push(RowItem { key: key.clone(), label, kind, value: val.clone() });
            used.push(key);
        }
    }
    for (k, v) in kv {
        if used.iter().any(|u| u == &k) {
            continue;
        }
        let kind = infer_kind(&v);
        let label = k.replace('_', " ");
        rows.push(RowItem { key: k, label, kind, value: v });
    }
    rows
}

/// Updates `key = value` lines inside an existing INI text while keeping all comments and unknown lines intact.
pub(crate) fn update_ini(old: &str, rows: &[RowItem], header_comment: &str) -> String {
    let base = if old.is_empty() { header_comment } else { old };
    let mut remaining: Vec<(&str, &str)> = rows.iter().map(|r| (r.key.as_str(), r.value.as_str())).collect();
    let mut out = String::new();
    for line in base.split_inclusive('\n') {
        let trimmed = line.trim_start_matches('\u{FEFF}');
        if !trimmed.trim_start().starts_with(['#', ';']) {
            if let Some((k, _)) = trimmed.split_once('=') {
                let k = k.trim();
                if let Some(pos) = remaining.iter().position(|(rk, _)| *rk == k) {
                    let (rk, rv) = remaining.remove(pos);
                    out.push_str(&format!("{rk} = {}\n", rv.replace(['\r', '\n'], " ")));
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for (k, v) in remaining {
        out.push_str(&format!("{k} = {}\n", v.replace(['\r', '\n'], " ")));
    }
    out
}

fn palette_dots(name: &str) -> Option<[Rgb; 4]> {
    let hexes = match name {
        "traffic" => ["#30D158", "#FFD60A", "#FF9F0A", "#FF453A"],
        "cyber" => ["#00F5D4", "#00BBF9", "#9B5DE5", "#F15BB5"],
        "ocean" => ["#2EC4B6", "#3A86FF", "#8338EC", "#FF006E"],
        "pastel" => ["#80ED99", "#FFE66D", "#FFAD60", "#FF6B6B"],
        "sunset" => ["#FFD166", "#F78C6B", "#EF476F", "#D90429"],
        "nord" => ["#A3BE8C", "#EBCB8B", "#D08770", "#BF616A"],
        "dracula" => ["#50FA7B", "#F1FA8C", "#FFB86C", "#FF5555"],
        "catppuccin" => ["#A6E3A1", "#F9E2AF", "#FAB387", "#F38BA8"],
        "solarized" => ["#859900", "#B58900", "#CB4B16", "#DC322F"],
        "high_contrast" => ["#00FF66", "#FFFF00", "#FF8800", "#FF2222"],
        "heat" => ["#3B82F6", "#14B8A6", "#FACC15", "#EF4444"],
        "colorblind" => ["#0072B2", "#56B4E9", "#E69F00", "#D55E00"],
        "emerald" => ["#10B981", "#34D399", "#FBBF24", "#EF4444"],
        "crimson" => ["#F4A261", "#E76F51", "#E63946", "#9D0208"],
        "gruvbox" => ["#B8BB26", "#FABD2F", "#FE8019", "#FB4934"],
        "tokyo_night" => ["#9ECE6A", "#E0AF68", "#FF9E64", "#F7768E"],
        "rose_pine" => ["#9CCFD8", "#F6C177", "#EA9A97", "#EB6F92"],
        "monokai" => ["#A6E22E", "#E6DB74", "#FD971F", "#F92672"],
        "one_dark" => ["#98C379", "#E5C07B", "#D19A66", "#E06C75"],
        "everforest" => ["#A7C080", "#DBBC7F", "#E69875", "#E67E80"],
        "aura" => ["#61FFCA", "#FFCA85", "#FF8F40", "#FF6767"],
        "synthwave" => ["#36F9F6", "#FEDE5D", "#FF8B39", "#FE4450"],
        "kanagawa" => ["#76946A", "#DCA561", "#FFA066", "#C34043"],
        "nightfox" => ["#81B29A", "#DBC074", "#F4A261", "#C94F6D"],
        "ayu" => ["#7FD962", "#FFB454", "#F29668", "#F07178"],
        "horizon" => ["#27D797", "#FAC29A", "#F09383", "#E95678"],
        "material" => ["#C3E88D", "#FFCB6B", "#F78C6C", "#F07178"],
        _ => return None,
    };
    Some([hex_to_rgb(hexes[0])?, hex_to_rgb(hexes[1])?, hex_to_rgb(hexes[2])?, hex_to_rgb(hexes[3])?])
}

fn row_rect(k: usize, scroll: i32) -> (i32, i32, i32, i32) {
    let t = LIST_TOP + k as i32 * (ROW_H + ROW_GAP) - scroll;
    (SIDE, t, WW - SIDE - 12, t + ROW_H)
}

fn max_scroll(n: usize) -> i32 {
    (n as i32 * (ROW_H + ROW_GAP) - ROW_GAP + 8 - (WH - FOOT_H - LIST_TOP)).max(0)
}

fn view(n: usize) -> store_scroll::View {
    store_scroll::View { width: WW, side: 12, top: LIST_TOP, bottom: WH - FOOT_H - 6, max: max_scroll(n), step: 56, pos: ms(|s| s.scroll) }
}

fn visible_indices(rows: &[RowItem], filter: &str) -> Vec<usize> {
    let q = filter.trim().to_ascii_lowercase();
    if q.is_empty() {
        return (0..rows.len()).collect();
    }
    rows.iter()
        .enumerate()
        .filter(|(_, r)| r.label.to_ascii_lowercase().contains(&q) || r.key.to_ascii_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

fn push_undo(s: &mut WinState) {
    if s.undo.len() >= 32 {
        s.undo.remove(0);
    }
    s.undo.push(s.rows.clone());
}

fn hits() -> Vec<((i32, i32, i32, i32), Hit)> {
    let mut v = vec![((WW - 44, 0, WW, TITLE_H), Hit::Close), (UPDATE_BADGE_R, Hit::UpdateBadge), (SEARCH_R, Hit::Search)];
    let (scroll, rows, vis) = ms(|s| (s.scroll, s.rows.clone(), visible_indices(&s.rows, &s.filter)));
    for (slot, k) in vis.into_iter().enumerate() {
        let row = &rows[k];
        let r = row_rect(slot, scroll);
        if r.3 < LIST_TOP || r.1 > WH - FOOT_H {
            continue;
        }
        match &row.kind {
            FieldKind::Bool => v.push(((r.2 - 58, r.1 + 9, r.2 - 12, r.3 - 9), Hit::RowControl(k))),
            FieldKind::Enum(_) => v.push(((r.2 - 168, r.1 + 7, r.2 - 12, r.3 - 7), Hit::RowControl(k))),
            FieldKind::Int(_, _) => {
                v.push(((r.2 - 134, r.1 + 7, r.2 - 104, r.3 - 7), Hit::Minus(k)));
                v.push(((r.2 - 100, r.1 + 7, r.2 - 46, r.3 - 7), Hit::RowControl(k)));
                v.push(((r.2 - 42, r.1 + 7, r.2 - 12, r.3 - 7), Hit::Plus(k)));
            }
            FieldKind::Color => {
                v.push(((r.2 - 150, r.1 + 9, r.2 - 122, r.3 - 9), Hit::Swatch(k)));
                v.push(((r.2 - 116, r.1 + 7, r.2 - 12, r.3 - 7), Hit::RowControl(k)));
            }
            FieldKind::Font => v.push(((r.2 - 196, r.1 + 7, r.2 - 12, r.3 - 7), Hit::RowControl(k))),
            FieldKind::Action => v.push(((r.2 - 146, r.1 + 7, r.2 - 12, r.3 - 7), Hit::RowControl(k))),
            FieldKind::Text => v.push(((r.2 - 168, r.1 + 7, r.2 - 12, r.3 - 7), Hit::RowControl(k))),
        }
    }
    v.push(((SIDE, WH - FOOT_H + 11, SIDE + 90, WH - 11), Hit::OpenIni));
    v.push(((SIDE + 98, WH - FOOT_H + 11, SIDE + 174, WH - 11), Hit::Reset));
    v.push(((SIDE + 182, WH - FOOT_H + 11, SIDE + 276, WH - 11), Hit::GitHub));
    v.push(((WW - SIDE - 140, WH - FOOT_H + 11, WW - SIDE, WH - 11), Hit::Save));
    v
}

fn hit_at(x: i32, y: i32) -> Option<Hit> {
    let sc = ms(|s| s.scale);
    let (x, y) = ((x as f32 / sc) as i32, (y as f32 / sc) as i32);
    let in_list = (LIST_TOP..WH - FOOT_H).contains(&y);
    hits()
        .into_iter()
        .rev()
        .find(|((l, t, r, b), h)| {
            x >= *l
                && x < *r
                && y >= *t
                && y < *b
                && (in_list || matches!(h, Hit::Close | Hit::UpdateBadge | Hit::Search | Hit::Save | Hit::OpenIni | Hit::Reset | Hit::GitHub))
        })
        .map(|(_, h)| h)
}

/// Opens the native Mod Settings GUI for `byteon-stats` (or the first `.rhai` mod with settings), falling back to the Mod Store.
pub unsafe fn open_default(main: HWND) {
    if let Some(dir) = winrust_common::mods::dir() {
        let preferred = dir.join("byteon-stats.rhai");
        if preferred.is_file() {
            let ctx = script::Ctx { name: "byteon-stats".into(), dir };
            open(main, &ctx);
            return;
        }
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rhai")) {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        let ctx = script::Ctx { name: stem.to_string(), dir: dir.clone() };
                        if ctx.settings_file().is_file() {
                            open(main, &ctx);
                            return;
                        }
                    }
                }
            }
        }
    }
    store_win::open(main);
}

const TOPBAR_OPT_KEYS: [(&str, &str, &str); 3] = [
    ("__topbar_show_bar", "Show on Taskbar", "topbar-no-bar-mod-widgets.txt"),
    ("__topbar_show_island_mini", "Show in Dynamic Island (idle)", "topbar-no-island-mod-compact.txt"),
    ("__topbar_show_island_open", "Show in Dynamic Island (expanded)", "topbar-no-island-mod-expanded.txt"),
];

const GLOBAL_FONT_KEY: &str = "__global_ui_font";
const AUTO_APPLY_KEY: &str = "__auto_apply";
const PRESET_KEY: &str = "__preset";
const ISLAND_MAX_W_KEY: &str = "__island_max_w";
const ISLAND_MAX_W_FILE: &str = "topbar-island-mod-max-width.txt";
const TOPBAR_FONT_PCT_KEYS: [(&str, &str, &str); 2] = [
    ("__topbar_font_pct", "Taskbar font size (%)", "topbar-font-percent.txt"),
    ("__island_font_pct", "Dynamic Island font size (%)", "topbar-island-font-percent.txt"),
];

fn appdata_opt_path(file: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(file))
}

fn read_topbar_show_opt(file: &str) -> bool {
    let hidden = appdata_opt_path(file)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    hidden == 0
}

fn write_topbar_show_opt(file: &str, show: bool) {
    let Some(p) = appdata_opt_path(file) else { return };
    if show {
        let _ = fs::remove_file(p);
    } else {
        let _ = fs::write(p, "1");
    }
}

fn read_topbar_pct_opt(file: &str) -> u32 {
    let v = appdata_opt_path(file)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    if v == 0 { 100 } else { v.clamp(70, 180) }
}

fn write_topbar_pct_opt(file: &str, pct: u32) {
    let Some(p) = appdata_opt_path(file) else { return };
    let v = pct.clamp(70, 180);
    if v == 100 {
        let _ = fs::remove_file(p);
    } else {
        let _ = fs::write(p, v.to_string());
    }
}

unsafe fn pick_rgb_color(owner: HWND, current: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW};
    static mut CUSTOM: [u32; 16] = [0x0058D130, 0x000AD6FF, 0x000A9FFF, 0x003A45FF, 0x00F8BD38, 0x00D4F500, 0x00E55D9B, 0x00B55BF1, 0, 0, 0, 0, 0, 0, 0, 0];
    let init = parse_color(current).map(|c| ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)).unwrap_or(0x0058D130);
    let mut cc: CHOOSECOLORW = zeroed();
    cc.lStructSize = size_of::<CHOOSECOLORW>() as u32;
    cc.hwndOwner = owner;
    cc.rgbResult = init;
    cc.lpCustColors = std::ptr::addr_of_mut!(CUSTOM) as *mut u32;
    cc.Flags = CC_FULLOPEN | CC_RGBINIT;
    if ChooseColorW(&mut cc) == 0 {
        return None;
    }
    let (r, g, b) = (cc.rgbResult & 0xFF, (cc.rgbResult >> 8) & 0xFF, (cc.rgbResult >> 16) & 0xFF);
    Some(format!("#{r:02X}{g:02X}{b:02X}"))
}

fn apply_preset_rows(rows: &mut [RowItem], preset: &str) {
    let pairs: &[(&str, &str)] = match preset {
        "Gamer" => &[
            ("show_cpu", "true"), ("show_ram", "true"), ("show_gpu", "true"), ("show_vram", "true"),
            ("show_net", "true"), ("show_battery", "false"), ("view_mode", "icons"), ("compact_labels", "true"),
            ("palette", "cyber"), ("color_smooth", "true"), ("cpu_style", "graph"), ("ram_style", "meter"),
            ("gpu_style", "graph"), ("gpu_idle_hide", "false"), ("vram_style", "ring"), ("net_unit", "Mb/s"),
            ("net_hide_idle", "false"), ("sustained_warn_sec", "30"),
        ],
        "Minimal" => &[
            ("show_cpu", "true"), ("show_ram", "true"), ("show_gpu", "false"), ("show_vram", "false"),
            ("show_net", "false"), ("show_battery", "true"), ("view_mode", "compact"), ("compact_labels", "true"),
            ("palette", "nord"), ("color_smooth", "true"), ("cpu_style", "meter"), ("ram_style", "meter"),
            ("battery_low", "20"), ("charge_limit_alert", "80"),
        ],
        "Laptop" => &[
            ("show_cpu", "true"), ("show_ram", "true"), ("show_gpu", "true"), ("show_vram", "false"),
            ("show_net", "true"), ("show_battery", "true"), ("view_mode", "icons"), ("compact_labels", "true"),
            ("palette", "catppuccin"), ("color_smooth", "true"), ("gpu_idle_hide", "true"),
            ("net_hide_idle", "true"), ("net_show_zero", "false"), ("eco_on_battery", "true"),
            ("battery_low", "20"), ("charge_limit_alert", "80"),
        ],
        _ => return,
    };
    for &(k, v) in pairs {
        if let Some(r) = rows.iter_mut().find(|r| r.key == k) {
            r.value = v.to_string();
        }
    }
}

unsafe fn pick_global_font(owner: HWND, current: &str) -> Option<String> {
    use windows_sys::Win32::{
        Graphics::Gdi::LOGFONTW,
        UI::Controls::Dialogs::{CF_INITTOLOGFONTSTRUCT, CF_SCREENFONTS, CHOOSEFONTW, ChooseFontW},
    };
    let mut lf: LOGFONTW = zeroed();
    lf.lfHeight = -16;
    lf.lfWeight = 400;
    let seed = if current.is_empty() || current.eq_ignore_ascii_case("Default") { ui_face() } else { current };
    for (dst, src) in lf.lfFaceName.iter_mut().zip(seed.encode_utf16()) {
        *dst = src;
    }
    let mut cf: CHOOSEFONTW = zeroed();
    cf.lStructSize = size_of::<CHOOSEFONTW>() as u32;
    cf.hwndOwner = owner;
    cf.lpLogFont = &mut lf;
    cf.Flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT;
    if ChooseFontW(&mut cf) == 0 {
        return None;
    }
    let end = lf.lfFaceName.iter().position(|&c| c == 0).unwrap_or(lf.lfFaceName.len());
    let name = String::from_utf16_lossy(&lf.lfFaceName[..end]).trim().to_string();
    (!name.is_empty()).then_some(name)
}

const INSTALL_TOPBAR_KEY: &str = "__install_topbar";
const REVERT_TOPBAR_KEY: &str = "__revert_topbar";
const RESTART_LAUNCHER_KEY: &str = "__restart_launcher";
const DEV_TOPBAR_PATH: &str = r"D:\Projects\WinRust\target\debug\topbar.exe";
const INSTALLED_TOPBAR_PATH: &str = r"C:\Program Files\topbar\topbar.exe";
const INSTALL_SCRIPT_PATH: &str = r"D:\Projects\ByteOn-WinRust\scripts\install_winrust_dev.ps1";

fn topbar_size_info() -> Option<(bool, String)> {
    let dev = fs::metadata(DEV_TOPBAR_PATH).ok()?;
    let Ok(inst) = fs::metadata(INSTALLED_TOPBAR_PATH) else {
        return Some((true, format!("Taskbar update available ({:.1} MB, UAC)", dev.len() as f64 / 1_048_576.0)));
    };
    let mut needs = dev.len() != inst.len();
    if let (Ok(d), Ok(i)) = (dev.modified(), inst.modified()) {
        if d > i + std::time::Duration::from_secs(2) {
            needs = true;
        }
    }
    let label = if needs {
        format!("Taskbar update ({:.1} vs {:.1} MB, UAC)", dev.len() as f64 / 1_048_576.0, inst.len() as f64 / 1_048_576.0)
    } else {
        format!("Taskbar binary up to date ({:.1} MB)", inst.len() as f64 / 1_048_576.0)
    };
    Some((needs, label))
}

unsafe fn launch_install_topbar_script(owner: HWND, revert: bool) {
    let extra = if revert { " -Revert" } else { "" };
    let args = format!("-ExecutionPolicy Bypass -File \"{INSTALL_SCRIPT_PATH}\"{extra}");
    ShellExecuteW(owner, wide("runas").as_ptr(), wide("powershell.exe").as_ptr(), wide(&args).as_ptr(), null(), SW_SHOWNORMAL);
}

unsafe fn notify_topbar_reload(hint: usize) {
    let hw = FindWindowW(wide("topbar").as_ptr(), null());
    if hw.is_null() {
        return;
    }
    let msg = RegisterWindowMessageW(wide("WinRustReloadBarOpts").as_ptr());
    if msg != 0 {
        PostMessageW(hw, msg, hint, 0);
    }
}

/// Opens the native Mod Settings GUI for `ctx`. If the mod has no settings yet, falls back to Notepad.
pub unsafe fn open(main: HWND, ctx: &script::Ctx) {
    let ini = ctx.settings_file();
    let rhai_path = ctx.dir.join(format!("{}.rhai", ctx.name));
    let rhai_src = fs::read_to_string(&rhai_path).unwrap_or_default();
    let ini_src = fs::read_to_string(&ini).unwrap_or_default();
    let mut rows = Vec::new();
    if let Some((needs_update, label)) = topbar_size_info() {
        rows.push(RowItem {
            key: INSTALL_TOPBAR_KEY.to_string(),
            label,
            kind: FieldKind::Action,
            value: if needs_update { "Install Update" } else { "Reinstall" }.to_string(),
        });
        rows.push(RowItem {
            key: REVERT_TOPBAR_KEY.to_string(),
            label: "Restore stock WinRust taskbar (UAC)".to_string(),
            kind: FieldKind::Action,
            value: "Revert to Stock".to_string(),
        });
    }
    rows.push(RowItem {
        key: RESTART_LAUNCHER_KEY.to_string(),
        label: "Reload launcher process".to_string(),
        kind: FieldKind::Action,
        value: "Restart Launcher".to_string(),
    });
    rows.push(RowItem {
        key: AUTO_APPLY_KEY.to_string(),
        label: "Live Auto-Apply (apply on every click)".to_string(),
        kind: FieldKind::Bool,
        value: "true".to_string(),
    });
    rows.push(RowItem {
        key: PRESET_KEY.to_string(),
        label: "Quick preset (Gamer / Minimal / Laptop)".to_string(),
        kind: FieldKind::Enum(vec!["Custom".into(), "Gamer".into(), "Minimal".into(), "Laptop".into()]),
        value: "Custom".to_string(),
    });
    for (key, label, opt_file) in TOPBAR_OPT_KEYS {
        rows.push(RowItem {
            key: key.to_string(),
            label: label.to_string(),
            kind: FieldKind::Bool,
            value: if read_topbar_show_opt(opt_file) { "true" } else { "false" }.into(),
        });
    }
    rows.push(RowItem {
        key: GLOBAL_FONT_KEY.to_string(),
        label: "Global UI font (right-click resets)".to_string(),
        kind: FieldKind::Font,
        value: winrust_common::style::custom_ui_font().unwrap_or_else(|| "Default".to_string()),
    });
    for (key, label, opt_file) in TOPBAR_FONT_PCT_KEYS {
        rows.push(RowItem {
            key: key.to_string(),
            label: label.to_string(),
            kind: FieldKind::Int(70, 180),
            value: read_topbar_pct_opt(opt_file).to_string(),
        });
    }
    let cur_max_w = appdata_opt_path(ISLAND_MAX_W_FILE)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    rows.push(RowItem {
        key: ISLAND_MAX_W_KEY.to_string(),
        label: "Minimized island max width (px)".to_string(),
        kind: FieldKind::Enum(vec!["400".into(), "680".into(), "960".into(), "1200".into()]),
        value: if cur_max_w == 0 { "680".into() } else { cur_max_w.to_string() },
    });
    let mod_rows = load_rows(&rhai_src, &ini_src);
    if mod_rows.is_empty() {
        ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&crate::run::past_alias("notepad.exe")).as_ptr(), wide(&format!("\"{}\"", ini.display())).as_ptr(), null(), SW_SHOWNORMAL);
        return;
    }
    rows.extend(mod_rows);
    let title_name = script::header(&rhai_src, "name").unwrap_or(&ctx.name).to_string();
    let current_ver = script::header(&rhai_src, "version")
        .map(|v| v.trim().trim_start_matches('v').trim_start_matches('V').to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "2.3.1".to_string());
    let old = ms(|s| s.hwnd) as HWND;
    if !old.is_null() && IsWindow(old) != 0 {
        ms(|s| {
            s.title = title_name;
            s.version = current_ver.clone();
            s.ini_path = ini;
            s.rows = rows;
            s.scroll = 0;
            s.editing = None;
            s.dirty = false;
        });
        spawn_update_check(old as isize, current_ver);
        ShowWindow(old, SW_RESTORE);
        winrust_common::fg::force(old);
        InvalidateRect(old, null(), 0);
        return;
    }
    static CLASS: std::sync::Once = std::sync::Once::new();
    let cls = wide("rs_mod_settings");
    CLASS.call_once(|| {
        RegisterClassW(&WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(proc_),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
        });
    });
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY), &mut mi);
    let wa = mi.rcWork;
    let scale = store_scroll::fit(st(|s| s.scale), (WW, WH), &wa);
    let (w, h) = (((WW as f32 * scale) as i32).min(wa.right - wa.left), ((WH as f32 * scale) as i32).min(wa.bottom - wa.top));
    let display_title = if title_name == "ByteOn Stats" { "ByteOnStats Settings".to_string() } else { format!("{title_name} — Settings") };
    let wtitle = wide(&display_title);
    let hw = CreateWindowExW(
        WS_EX_APPWINDOW,
        cls.as_ptr(),
        wtitle.as_ptr(),
        WS_POPUP | WS_SYSMENU,
        wa.left + (wa.right - wa.left - w) / 2,
        wa.top + (wa.bottom - wa.top - h) / 2,
        w,
        h,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if hw.is_null() {
        return;
    }
    ms(|s| {
        *s = WinState {
            hwnd: hw as isize,
            main: main as isize,
            scale,
            title: title_name,
            version: current_ver.clone(),
            ini_path: ini,
            rows,
            auto_apply: true,
            ..Default::default()
        };
    });
    spawn_update_check(hw as isize, current_ver);
    restyle(hw);
    ShowWindow(hw, SW_SHOW);
    winrust_common::fg::force(hw);
}

unsafe fn restyle(h: HWND) {
    let sc = ms(|s| s.scale);
    let font = |px: i32, weight: i32, face: &str| {
        CreateFontW(-((px as f32 * sc).round() as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, wide(face).as_ptr()) as isize
    };
    let face = ui_face();
    let fonts = vec![font(18, 700, face), font(13, 400, face), font(12, 400, face), font(13, 600, face)];
    for f in ms(|s| std::mem::replace(&mut s.fonts, fonts)) {
        DeleteObject(f as _);
    }
    let (round, dark, border) = (if style().square() { 1i32 } else { 2i32 }, !style().light() as i32, rgb(c_border()) as i32);
    DwmSetWindowAttribute(h, 33, &round as *const _ as _, 4);
    DwmSetWindowAttribute(h, 20, &dark as *const _ as _, 4);
    DwmSetWindowAttribute(h, 34, &border as *const _ as _, 4);
}

unsafe fn save_and_reload() {
    let (ini, rows, main, hw) = ms(|s| (s.ini_path.clone(), s.rows.clone(), s.main as HWND, s.hwnd as HWND));
    let mut topbar_changed = false;
    let mut font_changed = false;
    let mut mod_rows = Vec::new();
    for r in &rows {
        if r.key == AUTO_APPLY_KEY || r.key == PRESET_KEY || r.key == INSTALL_TOPBAR_KEY || r.key == REVERT_TOPBAR_KEY || r.key == RESTART_LAUNCHER_KEY {
            continue;
        }
        if let Some((_, _, opt_file)) = TOPBAR_OPT_KEYS.iter().find(|(k, _, _)| *k == r.key) {
            let show = r.value.trim().eq_ignore_ascii_case("true");
            write_topbar_show_opt(opt_file, show);
            topbar_changed = true;
        } else if r.key == GLOBAL_FONT_KEY {
            let face = if r.value.trim().is_empty() || r.value.trim().eq_ignore_ascii_case("Default") { "" } else { r.value.trim() };
            let cur = winrust_common::style::custom_ui_font().unwrap_or_default();
            if cur != face {
                let _ = winrust_common::style::set_custom_ui_font(face);
                winrust_common::style::reload();
                font_changed = true;
                topbar_changed = true;
            }
        } else if r.key == ISLAND_MAX_W_KEY {
            let v = r.value.trim().parse::<u32>().unwrap_or(680);
            if let Some(p) = appdata_opt_path(ISLAND_MAX_W_FILE) {
                if v == 680 {
                    let _ = fs::remove_file(p);
                } else {
                    let _ = fs::write(p, v.to_string());
                }
            }
            topbar_changed = true;
        } else if let Some((_, _, opt_file)) = TOPBAR_FONT_PCT_KEYS.iter().find(|(k, _, _)| *k == r.key) {
            let pct = r.value.trim().parse::<u32>().unwrap_or(100).clamp(70, 180);
            write_topbar_pct_opt(opt_file, pct);
            topbar_changed = true;
        } else {
            mod_rows.push(r.clone());
        }
    }
    let old = fs::read_to_string(&ini).unwrap_or_default();
    let name = ini.file_stem().and_then(|s| s.to_str()).unwrap_or("mod");
    let head = format!("# {name}: change the values, the mod reads them the next time it uses them\n");
    let body = update_ini(&old, &mod_rows, &head);
    if let Some(parent) = ini.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&ini, body);
    ms(|s| {
        s.dirty = false;
        s.editing = None;
        s.saved_at = Some(std::time::Instant::now());
    });
    if !main.is_null() && IsWindow(main) != 0 {
        // Force reload even if NTFS mtime resolution matched the previous second
        st(|s| s.scripts.clear());
        load_mods(main);
    }
    if font_changed && !hw.is_null() && IsWindow(hw) != 0 {
        restyle(hw);
    }
    if topbar_changed {
        notify_topbar_reload(if font_changed { 2 } else { 0 });
    }
}

unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc0 = BeginPaint(h, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let dc = FRAME.with(|f| f.get(dc0, rc.right, rc.bottom));
    if dc.is_null() {
        EndPaint(h, &ps);
        return;
    }
    draw(dc, rc.right, rc.bottom);
    FRAME.with(|f| f.show(dc0, &rc));
    EndPaint(h, &ps);
}

unsafe fn draw(dc: HDC, w: i32, hgt: i32) {
    let (sc, fonts, title, rows, filter, searching, scroll, hover, editing, selected, dirty) = ms(|s| {
        (s.scale, s.fonts.clone(), s.title.clone(), s.rows.clone(), s.filter.clone(), s.searching, s.scroll, s.hover, s.editing, s.selected, s.dirty)
    });
    let vis = visible_indices(&rows, &filter);
    let smooth_on = rows.iter().find(|r| r.key == "color_smooth").is_none_or(|r| r.value.trim().eq_ignore_ascii_case("true"));
    if fonts.len() < 4 {
        return;
    }
    let p = |v: i32| (v as f32 * sc).round() as i32;
    let rect = |(l, t, r, b): (i32, i32, i32, i32)| RECT { left: p(l), top: p(t), right: p(r), bottom: p(b) };
    let (bg, txt, dim, acc, line) = (c_bg(), c_text(), c_dim(), c_accent(), c_border());
    let card_bg = mix(bg, line, 0.36);
    SetBkMode(dc, TRANSPARENT as i32);
    fill(dc, 0, 0, w, hgt, bg);

    // 1. Scrollable list shapes (GDI+ first, clipped, then GdipDeleteGraphics before GDI text)
    let saved = SaveDC(dc);
    IntersectClipRect(dc, 0, p(LIST_TOP - 2), w, p(WH - FOOT_H));
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetClipRectI(g, 0, p(LIST_TOP - 2), w, p(WH - FOOT_H) - p(LIST_TOP - 2), CombineModeReplace);
    let rr = |g: *mut GpGraphics, (l, t, r, b): (i32, i32, i32, i32), rad: i32, c: Rgb| {
        round_rect(g, p(l) as f32, p(t) as f32, (p(r) - p(l)) as f32, (p(b) - p(t)) as f32, p(rad) as f32, c)
    };

    for (slot, &k) in vis.iter().enumerate() {
        let row = &rows[k];
        let r = row_rect(slot, scroll);
        if r.3 < LIST_TOP - 2 || r.1 > WH - FOOT_H {
            continue;
        }
        if selected == Some(k) {
            rr(g, (r.0 - 2, r.1 - 2, r.2 + 2, r.3 + 2), 11, mix(bg, acc, 0.55));
        }
        rr(g, r, 10, card_bg);
        match &row.kind {
            FieldKind::Bool => {
                let on = row.value.trim().eq_ignore_ascii_case("true");
                let tr = (r.2 - 58, r.1 + 10, r.2 - 12, r.3 - 10);
                rr(g, tr, 12, if on { acc } else { mix(card_bg, txt, 0.16) });
                let knob = if on { (tr.2 - 21, tr.1 + 3, tr.2 - 3, tr.3 - 3) } else { (tr.0 + 3, tr.1 + 3, tr.0 + 21, tr.3 - 3) };
                rr(g, knob, 9, (255, 255, 255));
            }
            FieldKind::Enum(_) => {
                let br = (r.2 - 168, r.1 + 7, r.2 - 12, r.3 - 7);
                let hot = hover == Some(Hit::RowControl(k));
                rr(g, br, 8, if hot { mix(card_bg, acc, 0.28) } else { mix(card_bg, txt, 0.1) });
                if let Some(dots) = (row.key == "palette").then(|| palette_dots(&row.value)).flatten() {
                    if smooth_on {
                        let gx0 = br.0 - 62;
                        for seg in 0..18 {
                            let u = seg as f32 / 17.0 * 3.0;
                            let idx = (u.floor() as usize).min(2);
                            let c = mix(dots[idx], dots[idx + 1], u - idx as f32);
                            rr(g, (gx0 + seg * 3, r.1 + 18, gx0 + seg * 3 + 4, r.1 + 26), 2, c);
                        }
                    } else {
                        for (di, c) in dots.iter().enumerate() {
                            let dx = br.0 - 58 + di as i32 * 13;
                            rr(g, (dx, r.1 + 17, dx + 10, r.1 + 27), 5, *c);
                        }
                    }
                }
            }
            FieldKind::Int(_, _) => {
                let mr = (r.2 - 134, r.1 + 7, r.2 - 104, r.3 - 7);
                let vr = (r.2 - 100, r.1 + 7, r.2 - 46, r.3 - 7);
                let pr = (r.2 - 42, r.1 + 7, r.2 - 12, r.3 - 7);
                rr(g, mr, 8, if hover == Some(Hit::Minus(k)) { mix(card_bg, acc, 0.28) } else { mix(card_bg, txt, 0.1) });
                rr(g, vr, 8, if editing == Some(k) { mix(bg, acc, 0.22) } else { mix(bg, line, 0.4) });
                rr(g, pr, 8, if hover == Some(Hit::Plus(k)) { mix(card_bg, acc, 0.28) } else { mix(card_bg, txt, 0.1) });
            }
            FieldKind::Color => {
                let sr = (r.2 - 150, r.1 + 9, r.2 - 122, r.3 - 9);
                let tr = (r.2 - 116, r.1 + 7, r.2 - 12, r.3 - 7);
                let valid = row.value.trim().is_empty() || parse_color(&row.value).is_some();
                let sw = hex_to_rgb(&row.value).unwrap_or(dim);
                rr(g, sr, 7, sw);
                if !valid {
                    rr(g, (tr.0 - 2, tr.1 - 2, tr.2 + 2, tr.3 + 2), 9, (220, 68, 68));
                }
                rr(g, tr, 8, if editing == Some(k) { mix(bg, acc, 0.22) } else { mix(bg, line, 0.4) });
            }
            FieldKind::Font => {
                let br = (r.2 - 196, r.1 + 7, r.2 - 12, r.3 - 7);
                let hot = hover == Some(Hit::RowControl(k));
                rr(g, br, 8, if hot { mix(card_bg, acc, 0.28) } else { mix(card_bg, txt, 0.1) });
            }
            FieldKind::Action => {
                let br = (r.2 - 146, r.1 + 7, r.2 - 12, r.3 - 7);
                let hot = hover == Some(Hit::RowControl(k));
                let urgent = row.value.starts_with("Install");
                let c = if urgent {
                    if hot { mix(acc, txt, 0.18) } else { acc }
                } else if hot {
                    mix(card_bg, acc, 0.28)
                } else {
                    mix(card_bg, txt, 0.1)
                };
                rr(g, br, 8, c);
            }
            FieldKind::Text => {
                let tr = (r.2 - 168, r.1 + 7, r.2 - 12, r.3 - 7);
                rr(g, tr, 8, if editing == Some(k) { mix(bg, acc, 0.22) } else { mix(bg, line, 0.4) });
            }
        }
    }
    if let Some((ty, tb)) = view(vis.len()).thumb() {
        round_rect(g, p(WW - 9) as f32, p(ty) as f32, p(5) as f32, (p(tb) - p(ty)) as f32, p(3) as f32, mix(dim, txt, 0.3));
    }
    GdipDeleteGraphics(g);

    // 2. Scrollable row labels & values (GDI text after GdipDeleteGraphics)
    for (slot, &k) in vis.iter().enumerate() {
        let row = &rows[k];
        let r = row_rect(slot, scroll);
        if r.3 < LIST_TOP - 2 || r.1 > WH - FOOT_H {
            continue;
        }
        let label_r = if row.key == "palette" { r.2 - 236 } else if matches!(row.kind, FieldKind::Font) { r.2 - 206 } else { r.2 - 178 };
        text(dc, fonts[F_BODY], txt, rect((r.0 + 14, r.1, label_r, r.3)), &row.label, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        match &row.kind {
            FieldKind::Bool => {}
            FieldKind::Enum(_) => {
                let br = (r.2 - 168, r.1 + 7, r.2 - 12, r.3 - 7);
                text(dc, fonts[F_BOLD], txt, rect(br), &format!("‹  {}  ›", row.value), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            }
            FieldKind::Int(_, _) => {
                let mr = (r.2 - 134, r.1 + 7, r.2 - 104, r.3 - 7);
                let vr = (r.2 - 100, r.1 + 7, r.2 - 46, r.3 - 7);
                let pr = (r.2 - 42, r.1 + 7, r.2 - 12, r.3 - 7);
                text(dc, fonts[F_BOLD], txt, rect(mr), "−", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                let disp = if editing == Some(k) { format!("{}|", row.value) } else { row.value.clone() };
                text(dc, fonts[F_BOLD], txt, rect(vr), &disp, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                text(dc, fonts[F_BOLD], txt, rect(pr), "+", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            }
            FieldKind::Color => {
                let tr = (r.2 - 116, r.1 + 7, r.2 - 12, r.3 - 7);
                let disp = if editing == Some(k) { format!("{}|", row.value) } else { row.value.clone() };
                text(dc, fonts[F_SMALL], txt, rect(tr), &disp, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            }
            FieldKind::Font => {
                let br = (r.2 - 196, r.1 + 7, r.2 - 12, r.3 - 7);
                let disp = if row.value.trim().is_empty() { "Default".to_string() } else { row.value.clone() };
                text(dc, fonts[F_BOLD], txt, rect((br.0 + 8, br.1, br.2 - 8, br.3)), &disp, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
            }
            FieldKind::Action => {
                let br = (r.2 - 146, r.1 + 7, r.2 - 12, r.3 - 7);
                let urgent = row.value.starts_with("Install");
                let fg = if urgent && !style().light() { (255, 255, 255) } else { txt };
                text(dc, fonts[F_BOLD], fg, rect(br), &row.value, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            }
            FieldKind::Text => {
                let tr = (r.2 - 168, r.1 + 7, r.2 - 12, r.3 - 7);
                let disp = if editing == Some(k) { format!("{}|", row.value) } else { row.value.clone() };
                text(dc, fonts[F_SMALL], txt, rect(tr), &disp, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            }
        }
    }
    RestoreDC(dc, saved);

    // 3. Header + live Ctrl+F search bar (painted cleanly over the clip boundary)
    fill(dc, 0, 0, w, p(LIST_TOP - 2), bg);
    let close_r = (WW - 44, 0, WW, TITLE_H);
    if hover == Some(Hit::Close) {
        fill(dc, p(close_r.0), p(close_r.1), p(close_r.2), p(close_r.3), (0xC4, 0x2B, 0x1C));
    }
    let header_title = if title == "ByteOn Stats" { "ByteOnStats Settings".to_string() } else { format!("{title} — Settings") };
    text(dc, fonts[F_TITLE], txt, rect((SIDE, 0, UPDATE_BADGE_R.0 - 8, TITLE_H)), &header_title, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    let cur_ver = ms(|s| s.version.clone());
    let upd_status = UPDATE_STATUS.lock().ok().map(|s| s.1.clone()).unwrap_or(UpdateStatus::Offline);
    let (badge_txt, badge_bg, badge_fg) = match &upd_status {
        UpdateStatus::Checking => (format!("v{cur_ver} · Checking…"), card_bg, dim),
        UpdateStatus::UpToDate => (
            format!("v{cur_ver} · Up to date"),
            if hover == Some(Hit::UpdateBadge) { mix(card_bg, (48, 209, 88), 0.22) } else { mix(card_bg, (48, 209, 88), 0.12) },
            (48, 209, 88),
        ),
        UpdateStatus::Available(latest) => (
            format!("v{cur_ver} → v{latest} Update ↗"),
            if hover == Some(Hit::UpdateBadge) { mix((10, 132, 255), txt, 0.18) } else { (10, 132, 255) },
            (255, 255, 255),
        ),
        UpdateStatus::Updating => (
            format!("v{cur_ver} · Updating…"),
            (10, 132, 255),
            (255, 255, 255),
        ),
        UpdateStatus::Offline => (
            format!("v{cur_ver} · Check update"),
            if hover == Some(Hit::UpdateBadge) { mix(card_bg, txt, 0.14) } else { card_bg },
            dim,
        ),
    };
    let mut gb: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut gb);
    GdipSetSmoothingMode(gb, SmoothingModeAntiAlias);
    rr(gb, UPDATE_BADGE_R, 12, badge_bg);
    GdipDeleteGraphics(gb);
    text(dc, fonts[F_SMALL], badge_fg, rect(UPDATE_BADGE_R), &badge_txt, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
    text(dc, fonts[F_BODY], if hover == Some(Hit::Close) { (255, 255, 255) } else { dim }, rect(close_r), "✕", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    fill(dc, 0, p(TITLE_H), w, p(TITLE_H) + 1, line);
    let mut gs: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut gs);
    GdipSetSmoothingMode(gs, SmoothingModeAntiAlias);
    let sbg = if searching { mix(bg, acc, 0.22) } else { card_bg };
    rr(gs, SEARCH_R, 8, sbg);
    GdipDeleteGraphics(gs);
    let search_disp = if filter.is_empty() && !searching {
        "Search settings… (Ctrl+F · Ctrl+Z Undo · Ctrl+S Save)".to_string()
    } else if searching {
        format!("{filter}|")
    } else {
        filter.clone()
    };
    let search_col = if filter.is_empty() && !searching { dim } else { txt };
    text(dc, fonts[F_SMALL], search_col, rect((SEARCH_R.0 + 12, SEARCH_R.1, SEARCH_R.2 - 12, SEARCH_R.3)), &search_disp, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);

    // 4. Footer
    fill(dc, 0, p(WH - FOOT_H), w, hgt, bg);
    fill(dc, 0, p(WH - FOOT_H), w, p(WH - FOOT_H) + 1, line);
    let ini_btn = (SIDE, WH - FOOT_H + 11, SIDE + 90, WH - 11);
    let reset_btn = (SIDE + 98, WH - FOOT_H + 11, SIDE + 174, WH - 11);
    let gh_btn = (SIDE + 182, WH - FOOT_H + 11, SIDE + 276, WH - 11);
    let save_btn = (WW - SIDE - 140, WH - FOOT_H + 11, WW - SIDE, WH - 11);
    let mut g2: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g2);
    GdipSetSmoothingMode(g2, SmoothingModeAntiAlias);
    rr(g2, ini_btn, 10, if hover == Some(Hit::OpenIni) { mix(card_bg, txt, 0.14) } else { card_bg });
    rr(g2, reset_btn, 10, if hover == Some(Hit::Reset) { (0x9E, 0x2B, 0x25) } else { card_bg });
    rr(g2, gh_btn, 10, if hover == Some(Hit::GitHub) { mix(card_bg, acc, 0.25) } else { card_bg });
    rr(g2, save_btn, 10, if hover == Some(Hit::Save) { mix(acc, txt, 0.18) } else { acc });
    GdipDeleteGraphics(g2);

    text(dc, fonts[F_BOLD], txt, rect(ini_btn), "Open INI", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    text(dc, fonts[F_BOLD], if hover == Some(Hit::Reset) { (255, 255, 255) } else { txt }, rect(reset_btn), "Reset", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    text(dc, fonts[F_BOLD], txt, rect(gh_btn), "GitHub ↗", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    let save_txt = if style().light() { bg } else { (255, 255, 255) };
    let saved_flash = ms(|s| s.saved_at.is_some_and(|t| t.elapsed().as_millis() < 2000));
    let save_lbl = if dirty { "Save & Apply *" } else if saved_flash { "✓ Saved!" } else { "Save & Apply" };
    text(dc, fonts[F_BOLD], save_txt, rect(save_btn), save_lbl, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
}

unsafe fn handle_click(h: HWND, hit: Option<Hit>, right: bool) {
    match hit {
        Some(Hit::Close) => _ = DestroyWindow(h),
        Some(Hit::UpdateBadge) => {
            let status = UPDATE_STATUS.lock().ok().map(|s| s.1.clone()).unwrap_or(UpdateStatus::Offline);
            if matches!(status, UpdateStatus::Available(_)) {
                launch_byteon_updater();
                InvalidateRect(h, null(), 0);
            } else if !matches!(status, UpdateStatus::Updating) {
                let ver = ms(|s| s.version.clone());
                spawn_update_check(h as isize, ver);
                InvalidateRect(h, null(), 0);
            }
        }
        Some(Hit::Search) => {
            ms(|s| {
                s.searching = true;
                s.editing = None;
            });
            InvalidateRect(h, null(), 0);
        }
        Some(Hit::OpenIni) => {
            let ini = ms(|s| s.ini_path.clone());
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&crate::run::past_alias("notepad.exe")).as_ptr(), wide(&format!("\"{}\"", ini.display())).as_ptr(), null(), SW_SHOWNORMAL);
        }
        Some(Hit::Reset) => {
            let (ini, main) = ms(|s| (s.ini_path.clone(), s.main as HWND));
            for (_, _, opt_file) in TOPBAR_OPT_KEYS {
                write_topbar_show_opt(opt_file, true);
            }
            for (_, _, opt_file) in TOPBAR_FONT_PCT_KEYS {
                write_topbar_pct_opt(opt_file, 100);
            }
            let _ = fs::remove_file(&ini);
            if !main.is_null() && IsWindow(main) != 0 {
                st(|s| s.scripts.clear());
                load_mods(main);
            }
            notify_topbar_reload(0);
            if let Some(stem) = ini.file_stem().and_then(|s| s.to_str()) {
                if let Some(dir) = ini.parent().and_then(|p| p.parent()) {
                    let ctx = script::Ctx { name: stem.to_string(), dir: dir.to_path_buf() };
                    open(main, &ctx);
                    return;
                }
            }
            InvalidateRect(h, null(), 0);
        }
        Some(Hit::GitHub) => {
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("https://github.com/alimul-avro/ByteOn-WinRust").as_ptr(), null(), null(), SW_SHOWNORMAL);
        }
        Some(Hit::Save) => {
            save_and_reload();
            InvalidateRect(h, null(), 0);
        }
        Some(Hit::RowControl(k)) => {
            let act_key = ms(|s| s.rows.get(k).map(|r| r.key.clone()).unwrap_or_default());
            if act_key == INSTALL_TOPBAR_KEY {
                launch_install_topbar_script(h, false);
                return;
            }
            if act_key == REVERT_TOPBAR_KEY {
                launch_install_topbar_script(h, true);
                return;
            }
            if act_key == RESTART_LAUNCHER_KEY {
                if let Ok(exe) = std::env::current_exe() {
                    let s = exe.to_string_lossy().to_string();
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("explorer.exe").as_ptr(), wide(&format!("\"{s}\"")).as_ptr(), null(), SW_SHOWNORMAL);
                    let _ = DestroyWindow(h);
                    std::process::exit(0);
                }
                return;
            }
            let is_font = ms(|s| s.rows.get(k).is_some_and(|r| matches!(r.kind, FieldKind::Font)));
            if is_font {
                if right {
                    ms(|s| {
                        if let Some(row) = s.rows.get_mut(k) {
                            row.value = "Default".to_string();
                            s.editing = None;
                            s.dirty = true;
                        }
                    });
                } else {
                    let cur = ms(|s| s.rows.get(k).map(|r| r.value.clone()).unwrap_or_default());
                    if let Some(picked) = pick_global_font(h, &cur) {
                        ms(|s| {
                            if let Some(row) = s.rows.get_mut(k) {
                                row.value = picked;
                                s.editing = None;
                                s.dirty = true;
                            }
                        });
                    }
                }
                if ms(|s| s.auto_apply && s.dirty) {
                    save_and_reload();
                }
                InvalidateRect(h, null(), 0);
                return;
            }
            let mut should_auto = false;
            ms(|s| {
                s.searching = false;
                s.selected = Some(k);
                let Some(row_kind) = s.rows.get(k).map(|r| (r.key.clone(), r.kind.clone())) else { return };
                match &row_kind.1 {
                    FieldKind::Bool => {
                        if row_kind.0 != AUTO_APPLY_KEY {
                            push_undo(s);
                        }
                        let row = &mut s.rows[k];
                        let on = row.value.trim().eq_ignore_ascii_case("true");
                        let next_on = !on;
                        row.value = if next_on { "true" } else { "false" }.into();
                        if row.key == AUTO_APPLY_KEY {
                            s.auto_apply = next_on;
                        } else {
                            s.dirty = true;
                            should_auto = s.auto_apply;
                        }
                        s.editing = None;
                    }
                    FieldKind::Enum(opts) => {
                        push_undo(s);
                        let row = &mut s.rows[k];
                        let idx = opts.iter().position(|o| o == &row.value).unwrap_or(0);
                        let next = if right { (idx + opts.len() - 1) % opts.len() } else { (idx + 1) % opts.len() };
                        let chosen = opts[next].clone();
                        let is_preset = row.key == PRESET_KEY;
                        row.value = chosen.clone();
                        if is_preset && chosen != "Custom" {
                            apply_preset_rows(&mut s.rows, &chosen);
                        }
                        s.editing = None;
                        s.dirty = true;
                        should_auto = s.auto_apply;
                    }
                    FieldKind::Int(_, _) | FieldKind::Color | FieldKind::Text => {
                        s.editing = Some(k);
                    }
                    FieldKind::Font | FieldKind::Action => {}
                }
            });
            if should_auto {
                save_and_reload();
            }
            InvalidateRect(h, null(), 0);
        }
        Some(Hit::Minus(k)) => {
            let should_auto = ms(|s| {
                s.selected = Some(k);
                if let Some(row) = s.rows.get_mut(k) {
                    if let FieldKind::Int(lo, hi) = row.kind {
                        let step = if hi >= 1000 { 10 } else if hi <= 10 { 1 } else { 5 };
                        let v = row.value.trim().parse::<i64>().unwrap_or(lo).saturating_sub(step).clamp(lo, hi);
                        row.value = v.to_string();
                        s.dirty = true;
                        return s.auto_apply;
                    }
                }
                false
            });
            if should_auto {
                save_and_reload();
            }
            InvalidateRect(h, null(), 0);
        }
        Some(Hit::Plus(k)) => {
            let should_auto = ms(|s| {
                s.selected = Some(k);
                if let Some(row) = s.rows.get_mut(k) {
                    if let FieldKind::Int(lo, hi) = row.kind {
                        let step = if hi >= 1000 { 10 } else if hi <= 10 { 1 } else { 5 };
                        let v = row.value.trim().parse::<i64>().unwrap_or(lo).saturating_add(step).clamp(lo, hi);
                        row.value = v.to_string();
                        s.dirty = true;
                        return s.auto_apply;
                    }
                }
                false
            });
            if should_auto {
                save_and_reload();
            }
            InvalidateRect(h, null(), 0);
        }
        Some(Hit::Swatch(k)) => {
            let mut should_auto = false;
            if right {
                ms(|s| {
                    if let Some(row) = s.rows.get_mut(k) {
                        let cur = SWATCH_PRESETS.iter().position(|c| c.eq_ignore_ascii_case(row.value.trim())).unwrap_or(0);
                        let next = (cur + 1) % SWATCH_PRESETS.len();
                        row.value = SWATCH_PRESETS[next].to_string();
                        s.editing = None;
                        s.dirty = true;
                        should_auto = s.auto_apply;
                    }
                });
            } else {
                let cur = ms(|s| s.rows.get(k).map(|r| r.value.clone()).unwrap_or_default());
                if let Some(picked) = pick_rgb_color(h, &cur) {
                    ms(|s| {
                        if let Some(row) = s.rows.get_mut(k) {
                            row.value = picked;
                            s.editing = None;
                            s.dirty = true;
                            should_auto = s.auto_apply;
                        }
                    });
                }
            }
            if should_auto {
                save_and_reload();
            }
            InvalidateRect(h, null(), 0);
        }
        None => {
            ms(|s| {
                s.editing = None;
                s.searching = false;
            });
            InvalidateRect(h, null(), 0);
        }
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == winrust_common::style::msg() {
        winrust_common::style::reload();
        restyle(h);
        InvalidateRect(h, null(), 0);
        return 0;
    }
    let is_nav = m == WM_KEYDOWN && ms(|s| s.editing.is_none() && !s.searching) && matches!(wp as u16, VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_SPACE);
    if !is_nav {
        let bar = matches!(m, WM_MOUSEWHEEL | WM_KEYDOWN | WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED)
            .then(|| ms(|s| (s.bar, s.scale, visible_indices(&s.rows, &s.filter).len())));
        if let Some((bar, sc, n)) = bar && bar.message(h, &view(n), sc, m, wp, lp, |b, pos| ms(|s| (s.bar, s.scroll) = (b, pos))) {
            return 0;
        }
    }
    let pos = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match m {
        WM_ACTIVATE => {
            if (wp & 0xFFFF) != 0 {
                if let Some((needs_update, want_lbl)) = topbar_size_info() {
                    let changed = ms(|s| {
                        let Some(r) = s.rows.iter_mut().find(|r| r.key == INSTALL_TOPBAR_KEY) else { return false };
                        let want_val = if needs_update { "Install Update" } else { "Reinstall" };
                        if r.label != want_lbl || r.value != want_val {
                            r.label = want_lbl;
                            r.value = want_val.to_string();
                            true
                        } else {
                            false
                        }
                    });
                    if changed {
                        InvalidateRect(h, null(), 0);
                    }
                }
            }
            0
        }
        WM_NCHITTEST => {
            let mut pt = POINT { x: pos().0, y: pos().1 };
            ScreenToClient(h, &mut pt);
            let top = (pt.y as f32) < TITLE_H as f32 * ms(|s| s.scale);
            if top && !matches!(hit_at(pt.x, pt.y), Some(Hit::Close | Hit::UpdateBadge)) { HTCAPTION as isize } else { HTCLIENT as isize }
        }
        WM_MOUSEMOVE => {
            let hv = hit_at(pos().0, pos().1);
            if ms(|s| std::mem::replace(&mut s.hover, hv)) != hv {
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
            let hand = ms(|s| s.hover.is_some());
            SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
            1
        }
        WM_LBUTTONUP => {
            handle_click(h, hit_at(pos().0, pos().1), false);
            0
        }
        WM_KEYDOWN if is_nav => {
            match wp as u16 {
                VK_UP | VK_DOWN => {
                    ms(|s| {
                        if s.rows.is_empty() { return; }
                        let cur = s.selected.unwrap_or(0);
                        let next = if wp as u16 == VK_UP { cur.saturating_sub(1) } else { (cur + 1).min(s.rows.len() - 1) };
                        s.selected = Some(next);
                        let top = next as i32 * (ROW_H + ROW_GAP);
                        let vis_h = WH - FOOT_H - LIST_TOP - 8;
                        if top < s.scroll {
                            s.scroll = top;
                        } else if top + ROW_H > s.scroll + vis_h {
                            s.scroll = (top + ROW_H - vis_h).min(max_scroll(s.rows.len()));
                        }
                    });
                    InvalidateRect(h, null(), 0);
                }
                VK_SPACE => {
                    if let Some(k) = ms(|s| s.selected) {
                        handle_click(h, Some(Hit::RowControl(k)), false);
                    }
                }
                VK_LEFT => {
                    if let Some(k) = ms(|s| s.selected) {
                        let is_int = ms(|s| s.rows.get(k).is_some_and(|r| matches!(r.kind, FieldKind::Int(_, _))));
                        handle_click(h, Some(if is_int { Hit::Minus(k) } else { Hit::RowControl(k) }), true);
                    }
                }
                VK_RIGHT => {
                    if let Some(k) = ms(|s| s.selected) {
                        let is_int = ms(|s| s.rows.get(k).is_some_and(|r| matches!(r.kind, FieldKind::Int(_, _))));
                        handle_click(h, Some(if is_int { Hit::Plus(k) } else { Hit::RowControl(k) }), false);
                    }
                }
                _ => {}
            }
            0
        }
        WM_RBUTTONUP => {
            handle_click(h, hit_at(pos().0, pos().1), true);
            0
        }
        WM_CHAR => {
            let ch = wp as u32;
            if ch == 6 {
                // Ctrl+F: focus live search bar
                ms(|s| {
                    s.searching = true;
                    s.editing = None;
                });
                InvalidateRect(h, null(), 0);
                return 0;
            }
            if ch == 26 {
                // Ctrl+Z: Undo last row change
                let undone = ms(|s| {
                    let Some(prev) = s.undo.pop() else { return None };
                    s.rows = prev;
                    s.dirty = true;
                    Some(s.auto_apply)
                });
                if let Some(auto) = undone {
                    if auto {
                        save_and_reload();
                    }
                    InvalidateRect(h, null(), 0);
                }
                return 0;
            }
            if ch == 19 {
                // Ctrl+S: Save & Apply immediately
                save_and_reload();
                InvalidateRect(h, null(), 0);
                return 0;
            }
            if ch == 27 {
                // Esc: clear search, stop editing, or close
                let handled = ms(|s| {
                    if s.searching || !s.filter.is_empty() {
                        s.searching = false;
                        s.filter.clear();
                        s.scroll = 0;
                        true
                    } else {
                        s.editing.take().is_some()
                    }
                });
                if handled {
                    InvalidateRect(h, null(), 0);
                } else {
                    let _ = DestroyWindow(h);
                }
                return 0;
            }
            if ch == 13 {
                // Enter: finish field/search edit or Save & Apply
                if ms(|s| s.searching || s.editing.take().is_some()) {
                    ms(|s| s.searching = false);
                    InvalidateRect(h, null(), 0);
                } else {
                    save_and_reload();
                    InvalidateRect(h, null(), 0);
                }
                return 0;
            }
            let edited = ms(|s| {
                if s.searching {
                    let _ = store_input::edit(&mut s.filter, &mut s.pending_high, ch);
                    s.scroll = 0;
                    return true;
                }
                let Some(idx) = s.editing else { return false };
                let Some(row) = s.rows.get_mut(idx) else { return false };
                let _ = store_input::edit(&mut row.value, &mut s.pending_high, ch);
                s.dirty = true;
                true
            });
            if edited {
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint(h);
            0
        }
        WM_DESTROY => {
            for f in ms(|s| std::mem::take(&mut s.fonts)) {
                DeleteObject(f as _);
            }
            ms(|s| s.hwnd = 0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_schema_merges_ini_and_preserves_comments() {
        let rhai = "\
// @setting show_gpu | Show GPU | bool |
// @setting palette  | Palette  | enum | traffic,cyber,mono
// @setting warn     | Warn %   | int  | 0..100
// @setting c_low    | Low hex  | color|
";
        let ini = "# user comment\nshow_gpu = true\npalette = traffic\nwarn = 85\nc_low = #30D158\nextra = 12\n";
        let mut rows = load_rows(rhai, ini);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].kind, FieldKind::Bool);
        assert_eq!(rows[1].kind, FieldKind::Enum(vec!["traffic".into(), "cyber".into(), "mono".into()]));
        assert_eq!(rows[2].kind, FieldKind::Int(0, 100));
        assert_eq!(rows[3].kind, FieldKind::Color);
        assert_eq!(rows[4].key, "extra");
        assert_eq!(rows[4].kind, FieldKind::Int(0, 10000));

        rows[1].value = "cyber".into();
        let saved = update_ini(ini, &rows, "# head\n");
        assert!(saved.starts_with("# user comment\n"));
        assert!(saved.contains("palette = cyber\n"));
        assert!(saved.contains("extra = 12\n"));
    }

    #[test]
    fn handles_bom_crlf_malformed_ini_and_presets() {
        let rhai = "\
// @setting show_gpu | Show GPU | bool |
// @setting palette  | Palette  | enum | traffic,cyber,nord
// @setting warn     | Warn %   | int  | 0..100
";
        let ini = "\u{FEFF}# comment\r\nbroken_line_no_equals\r\nshow_gpu = true\r\npalette = traffic\r\nwarn = 85\r\n";
        let mut rows = load_rows(rhai, ini);
        assert_eq!(rows.len(), 3);
        apply_preset_rows(&mut rows, "Minimal");
        assert_eq!(rows[0].value, "false");
        assert_eq!(rows[1].value, "nord");
        let saved = update_ini("", &rows, "# fresh\n");
        assert!(saved.starts_with("# fresh\n"));
        assert!(saved.contains("show_gpu = false\n"));
        assert!(saved.contains("palette = nord\n"));
    }

    #[test]
    fn semver_comparison_and_header_parsing() {
        assert!(is_newer_version("2.3.1", "2.3.0"));
        assert!(is_newer_version("v2.10.0", "2.3.1"));
        assert!(!is_newer_version("2.3.1", "2.3.1"));
        assert!(!is_newer_version("2.2.9", "2.3.0"));
        assert_eq!(parse_latest_version("// name: ByteOn Stats\n// version: 2.4.0\n").as_deref(), Some("2.4.0"));
        assert_eq!(parse_latest_version("# Changelog\n\n## v2.3.1 — 2026-12-31\n").as_deref(), Some("2.3.1"));
    }
}
