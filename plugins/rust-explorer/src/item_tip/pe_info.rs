//! PE version-resource reader for `.exe` and `.dll` hover tooltips.
//! Pure guards, translation fallback, `VS_FIXEDFILEINFO` formatting, and dedup are panic-free and unit-tested.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{
    ffi::c_void,
    os::windows::fs::MetadataExt,
    path::{Component, Path, Prefix},
    ptr,
};
use windows_sys::Win32::{
    Globalization::GetUserDefaultUILanguage,
    Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_VER_GET_LOCALISED,
        GetDriveTypeW, GetFileVersionInfoExW, GetFileVersionInfoSizeExW, GetFileVersionInfoSizeW,
        GetFileVersionInfoW, VS_FFI_SIGNATURE, VS_FIXEDFILEINFO, VerQueryValueW,
    },
};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_RAMDISK: u32 = 6;
const MAX_VER_INFO_BYTES: u32 = 4 * 1024 * 1024;
const MAX_TRANSLATIONS: usize = 16;
const MAX_FIELD_CHARS: usize = 160;
const FALLBACK_LANGS: [(u16, u16); 3] = [
    (0x0409, 0x04B0), // en-US Unicode
    (0x0409, 0x04E4), // en-US Windows-1252
    (0x0000, 0x04B0), // language-neutral Unicode
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PeField { Description, Company, Product, Version }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeVersionInfo {
    pub(super) description: String,
    pub(super) company: String,
    pub(super) product: String,
    pub(super) file_version: String,
}

impl PeVersionInfo {
    pub(super) fn is_empty(&self) -> bool {
        self.description.is_empty() && self.company.is_empty()
            && self.product.is_empty() && self.file_version.is_empty()
    }

    /// Concise, non-empty metadata rows in Windows Explorer order, omitting `ProductName`
    /// when it duplicates `CompanyName` or `FileDescription` (Unicode case-insensitive).
    pub(super) fn display_fields(&self) -> Vec<(PeField, &str)> {
        let (desc, company) = (self.description.trim(), self.company.trim());
        let (product, version) = (self.product.trim(), self.file_version.trim());
        let mut out = Vec::with_capacity(4);
        if !desc.is_empty() { out.push((PeField::Description, desc)); }
        if !company.is_empty() { out.push((PeField::Company, company)); }
        if !product.is_empty() {
            let p_low = product.to_lowercase();
            let dup = (!company.is_empty() && p_low == company.to_lowercase())
                || (!desc.is_empty() && p_low == desc.to_lowercase());
            if !dup { out.push((PeField::Product, product)); }
        }
        if !version.is_empty() { out.push((PeField::Version, version)); }
        out
    }
}

pub(super) fn is_pe_ext(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("dll"))
}

pub(super) fn is_unc_path(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(pre))
        if matches!(pre.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
}

/// Fast UI-thread gate: checks only in-memory row state and path syntax (no disk or network I/O).
pub(super) fn is_pe_candidate(
    path: &Path, is_dir: bool, avail: u8, in_zip: bool, portable: bool, virtual_view: bool,
) -> bool {
    !is_dir && !in_zip && !portable && !virtual_view
        && avail != crate::availability::ONLINE && is_pe_ext(path) && !is_unc_path(path)
}

pub(super) fn is_local_drive_type(drive_type: u32) -> bool {
    matches!(drive_type, DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK)
}

/// Root string (`X:\`) for `GetDriveTypeW`, handling verbatim `\\?\X:\...` paths and rejecting UNC/devices.
pub(super) fn drive_root_w(path: &Path) -> Option<[u16; 4]> {
    let letter = winrust_common::storage::drive_letter_for_path(path)?;
    Some([letter as u16, b':' as u16, b'\\' as u16, 0])
}

fn is_local_drive_path(path: &Path) -> bool {
    drive_root_w(path).is_some_and(|root| is_local_drive_type(unsafe { GetDriveTypeW(root.as_ptr()) }))
}

/// Skips directories, offline/cloud-only/unpinned placeholders, and all reparse points
/// (symlinks, junctions, AppExecLinks, cloud placeholders) so reads never hydrate, redirect, or stall.
pub(super) fn is_local_regular_attrs(attrs: u32) -> bool {
    const SKIP: u32 = FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        | crate::availability::ATTR_UNPINNED | FILE_ATTRIBUTE_REPARSE_POINT;
    attrs & SKIP == 0
}

fn is_disallowed_char(c: char) -> bool {
    // Reject control chars, U+FFFD, bidi overrides/isolates (spoofing risk), and BOM.
    c.is_control() || c == '\u{FFFD}'
        || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

pub(super) fn clean_ver_string(raw: &[u16]) -> Option<String> {
    let end = raw.iter().position(|&u| u == 0).unwrap_or(raw.len());
    let s = String::from_utf16_lossy(&raw[..end]);
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed.chars().any(is_disallowed_char) { return None; }
    if trimmed.chars().count() <= MAX_FIELD_CHARS { return Some(trimmed.to_string()); }
    let mut out: String = trimmed.chars().take(MAX_FIELD_CHARS - 1).collect();
    out.push('\u{2026}');
    Some(out)
}

fn decode_u16_string(bytes: &[u8]) -> Option<String> {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_ne_bytes([c[0], c[1]])).collect();
    clean_ver_string(&units)
}

pub(super) fn prioritize_lang(langs: Vec<(u16, u16)>, ui_lang: u16) -> Vec<(u16, u16)> {
    if ui_lang == 0 || langs.len() <= 1 { return langs; }
    let primary = ui_lang & 0x03FF;
    let (mut exact, mut same_primary, mut rest) = (Vec::new(), Vec::new(), Vec::new());
    for pair in langs {
        if pair.0 == ui_lang { exact.push(pair); }
        else if (pair.0 & 0x03FF) == primary { same_primary.push(pair); }
        else { rest.push(pair); }
    }
    exact.extend(same_primary);
    exact.extend(rest);
    exact
}

pub(super) fn parse_translations(bytes: &[u8]) -> Vec<(u16, u16)> {
    let mut out = Vec::with_capacity(FALLBACK_LANGS.len() + 2);
    for chunk in bytes.chunks_exact(4).take(MAX_TRANSLATIONS) {
        let pair = (u16::from_ne_bytes([chunk[0], chunk[1]]), u16::from_ne_bytes([chunk[2], chunk[3]]));
        if !out.contains(&pair) { out.push(pair); }
    }
    for pair in FALLBACK_LANGS {
        if !out.contains(&pair) { out.push(pair); }
    }
    out
}

pub(super) fn format_fixed_version(info: &VS_FIXEDFILEINFO) -> Option<String> {
    if info.dwSignature != VS_FFI_SIGNATURE as u32 { return None; }
    let (major, minor) = (info.dwFileVersionMS >> 16, info.dwFileVersionMS & 0xFFFF);
    let (build, rev) = (info.dwFileVersionLS >> 16, info.dwFileVersionLS & 0xFFFF);
    if (major | minor | build | rev) == 0 { return None; }
    Some(format!("{major}.{minor}.{build}.{rev}"))
}

fn fixed_version_from_bytes(raw: &[u8]) -> Option<String> {
    if raw.len() < size_of::<VS_FIXEDFILEINFO>() { return None; }
    let fixed = unsafe { ptr::read_unaligned(raw.as_ptr().cast::<VS_FIXEDFILEINFO>()) };
    format_fixed_version(&fixed)
}

fn resolve_file_version(str_ver: Option<String>, fixed_raw: Option<&[u8]>) -> String {
    str_ver.filter(|s| !s.trim().is_empty())
        .or_else(|| fixed_raw.and_then(fixed_version_from_bytes))
        .unwrap_or_default()
}

fn buf_slice(buf: &[u8], ptr: *const c_void, byte_len: usize) -> Option<&[u8]> {
    if ptr.is_null() { return None; }
    let start = buf.as_ptr() as usize;
    let end = start.checked_add(buf.len())?;
    let p = ptr as usize;
    if p < start || p.checked_add(byte_len)? > end { return None; }
    buf.get(p - start..p - start + byte_len)
}

unsafe fn query_raw<'a>(buf_bytes: &'a [u8], subblock: &str, unit_bytes: usize) -> Option<&'a [u8]> {
    let q = crate::w(subblock);
    let (mut p, mut len) = (ptr::null_mut(), 0u32);
    if VerQueryValueW(buf_bytes.as_ptr().cast(), q.as_ptr(), &mut p, &mut len) == 0 || len == 0 {
        return None;
    }
    buf_slice(buf_bytes, p, (len as usize).checked_mul(unit_bytes)?)
}

unsafe fn query_version_bytes(path: &Path) -> Option<Vec<u32>> {
    // Handles both odd trailing-dot/reserved names (`exact`) and paths >= 248 chars (`\\?\`).
    let wide = crate::jobs::long_path(path);
    let mut handle = 0u32;
    let ex_size = GetFileVersionInfoSizeExW(FILE_VER_GET_LOCALISED, wide.as_ptr(), &mut handle);
    if (1..=MAX_VER_INFO_BYTES).contains(&ex_size) {
        let mut buf = vec![0u32; (ex_size as usize).div_ceil(4)];
        if GetFileVersionInfoExW(FILE_VER_GET_LOCALISED, wide.as_ptr(), 0, ex_size, buf.as_mut_ptr().cast()) != 0 {
            return Some(buf);
        }
    }
    handle = 0;
    let size = GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle);
    if !(1..=MAX_VER_INFO_BYTES).contains(&size) { return None; }
    let mut buf = vec![0u32; (size as usize).div_ceil(4)];
    (GetFileVersionInfoW(wide.as_ptr(), 0, size, buf.as_mut_ptr().cast()) != 0).then_some(buf)
}

fn parse_version_block(buf: &[u32], ui_lang: u16) -> Option<PeVersionInfo> {
    let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), buf.len() * 4) };
    let langs = unsafe { query_raw(bytes, r"\VarFileInfo\Translation", 1) }
        .map(parse_translations)
        .unwrap_or_else(|| FALLBACK_LANGS.to_vec());
    let langs = prioritize_lang(langs, ui_lang);
    let field = |name: &str| -> Option<String> {
        for &(lang, cp) in &langs {
            let sub = format!(r"\StringFileInfo\{lang:04x}{cp:04x}\{name}");
            if let Some(raw) = unsafe { query_raw(bytes, &sub, 2) }
                && let Some(val) = decode_u16_string(raw)
            {
                return Some(val);
            }
        }
        None
    };
    let fixed_raw = unsafe { query_raw(bytes, r"\", 1) };
    let info = PeVersionInfo {
        description: field("FileDescription").unwrap_or_default(),
        company: field("CompanyName").unwrap_or_default(),
        product: field("ProductName").unwrap_or_default(),
        file_version: resolve_file_version(field("FileVersion"), fixed_raw),
    };
    (!info.is_empty()).then_some(info)
}

/// Reads PE version metadata for a local regular `.exe` or `.dll` file.
/// Call from the background worker thread, never synchronously on the UI thread.
pub(super) fn read_pe_version(path: &Path) -> Option<PeVersionInfo> {
    if !is_pe_ext(path) || is_unc_path(path) || !is_local_drive_path(path) { return None; }
    let meta = crate::exact::symlink_metadata(path).ok()?;
    if !meta.is_file() || !is_local_regular_attrs(meta.file_attributes()) { return None; }
    let buf = unsafe { query_version_bytes(path)? };
    parse_version_block(&buf, unsafe { GetUserDefaultUILanguage() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_check_accepts_only_exe_and_dll() {
        assert!(is_pe_ext(Path::new("notepad.exe")));
        assert!(is_pe_ext(Path::new("KERNEL32.DLL")));
        assert!(is_pe_ext(Path::new(r"C:\Apps\tool.Exe")));
        assert!(!is_pe_ext(Path::new("readme.txt")));
        assert!(!is_pe_ext(Path::new("exe")));
        assert!(!is_pe_ext(Path::new("setup.exe.zip")));
        assert!(!is_pe_ext(Path::new("archive.msi")));
    }

    #[test]
    fn drive_root_and_remote_guards_handle_verbatim_unc_and_devices() {
        assert_eq!(drive_root_w(Path::new(r"C:\Windows\System32\notepad.exe")), Some([b'C' as u16, b':' as u16, b'\\' as u16, 0]));
        assert_eq!(drive_root_w(Path::new(r"\\?\d:\tools\app.dll")), Some([b'D' as u16, b':' as u16, b'\\' as u16, 0]));
        assert_eq!(drive_root_w(Path::new("e:/bin/x.exe")), Some([b'E' as u16, b':' as u16, b'\\' as u16, 0]));
        assert_eq!(drive_root_w(Path::new(r"\\server\share\app.exe")), None);
        assert_eq!(drive_root_w(Path::new(r"\\?\UNC\server\share\lib.dll")), None);
        assert_eq!(drive_root_w(Path::new(r"\\.\PhysicalDrive0")), None);
        assert_eq!(drive_root_w(Path::new(r"rel\app.exe")), None);

        assert!(is_unc_path(Path::new(r"\\server\share\app.exe")));
        assert!(is_unc_path(Path::new(r"\\?\UNC\server\share\lib.dll")));
        assert!(!is_unc_path(Path::new(r"\\?\C:\Windows\System32\kernel32.dll")));

        assert!(is_local_drive_type(DRIVE_FIXED));
        assert!(is_local_drive_type(DRIVE_REMOVABLE));
        assert!(is_local_drive_type(DRIVE_RAMDISK));
        for skip in [0, 1, 4, 5] { assert!(!is_local_drive_type(skip)); }
    }

    #[test]
    fn attrs_guard_skips_offline_cloud_unpinned_reparse_and_dirs() {
        assert!(is_local_regular_attrs(0x20));
        assert!(is_local_regular_attrs(0x80));
        for bad in [
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_OPEN,
            FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, crate::availability::ATTR_UNPINNED, FILE_ATTRIBUTE_REPARSE_POINT,
        ] {
            assert!(!is_local_regular_attrs(bad), "attr {bad:#x} must be skipped");
        }
    }

    #[test]
    fn pe_candidate_skips_virtual_zip_portable_and_online_rows() {
        let exe = Path::new(r"C:\Windows\System32\notepad.exe");
        assert!(is_pe_candidate(exe, false, crate::availability::NONE, false, false, false));
        assert!(!is_pe_candidate(exe, true, crate::availability::NONE, false, false, false));
        assert!(!is_pe_candidate(exe, false, crate::availability::ONLINE, false, false, false));
        assert!(!is_pe_candidate(exe, false, crate::availability::NONE, true, false, false));
        assert!(!is_pe_candidate(exe, false, crate::availability::NONE, false, true, false));
        assert!(!is_pe_candidate(exe, false, crate::availability::NONE, false, false, true));
        assert!(!is_pe_candidate(Path::new(r"\\srv\s\a.exe"), false, crate::availability::NONE, false, false, false));
        assert!(!is_pe_candidate(Path::new(r"C:\a.txt"), false, crate::availability::NONE, false, false, false));
    }

    #[test]
    fn clean_ver_string_trims_nuls_rejects_control_and_bidi_chars_and_bounds_odd_buffers() {
        let good: Vec<u16> = "  Microsoft Corp \0garbage".encode_utf16().collect();
        assert_eq!(clean_ver_string(&good).as_deref(), Some("Microsoft Corp"));
        let unterminated: Vec<u16> = "NoNull".encode_utf16().collect();
        assert_eq!(clean_ver_string(&unterminated).as_deref(), Some("NoNull"));
        for bad in ["   \0", "bad\nline\0", "bad\rline\0", "bad\tline\0", "bad\u{FFFD}text\0", "spoof\u{202E}exe\0", "iso\u{2066}x\0", "\u{FEFF}bom\0"] {
            let u: Vec<u16> = bad.encode_utf16().collect();
            assert_eq!(clean_ver_string(&u), None, "expected rejection for {bad:?}");
        }
        let mut odd_bytes: Vec<u8> = "Ok".encode_utf16().flat_map(u16::to_ne_bytes).collect();
        odd_bytes.push(0x41); // trailing odd byte must be ignored safely
        assert_eq!(decode_u16_string(&odd_bytes).as_deref(), Some("Ok"));
        let long: Vec<u16> = "a".repeat(MAX_FIELD_CHARS + 20).encode_utf16().collect();
        let trimmed = clean_ver_string(&long).unwrap();
        assert_eq!(trimmed.chars().count(), MAX_FIELD_CHARS);
        assert!(trimmed.ends_with('\u{2026}'));
    }

    #[test]
    fn parse_translations_dedups_ignores_truncated_bytes_and_prioritizes_ui_lang() {
        let mut raw = Vec::new();
        for (l, cp) in [(0x0407u16, 0x04B0u16), (0x0409, 0x04B0), (0x0407, 0x04B0), (0x0809, 0x04B0)] {
            raw.extend_from_slice(&l.to_ne_bytes());
            raw.extend_from_slice(&cp.to_ne_bytes());
        }
        raw.extend_from_slice(&[0x19, 0x04]); // truncated half-entry ignored
        let got = parse_translations(&raw);
        assert_eq!(got, vec![(0x0407, 0x04B0), (0x0409, 0x04B0), (0x0809, 0x04B0), (0x0409, 0x04E4), (0x0000, 0x04B0)]);
        let pri = prioritize_lang(got, 0x0809);
        assert_eq!(pri[0], (0x0809, 0x04B0), "exact UI lang first");
        assert_eq!(pri[1], (0x0409, 0x04B0), "same primary lang next");
        assert_eq!(pri[2], (0x0409, 0x04E4), "same primary fallback next");
        assert_eq!(pri[3], (0x0407, 0x04B0));
    }

    #[test]
    fn whitespace_file_version_falls_back_to_fixed_file_info_and_rejects_truncated() {
        let info = VS_FIXEDFILEINFO {
            dwSignature: VS_FFI_SIGNATURE as u32,
            dwFileVersionMS: 10 << 16,
            dwFileVersionLS: (26100 << 16) | 42,
            ..Default::default()
        };
        let bytes = unsafe { std::slice::from_raw_parts((&info as *const VS_FIXEDFILEINFO).cast::<u8>(), size_of::<VS_FIXEDFILEINFO>()) };
        assert_eq!(resolve_file_version(Some("   ".into()), Some(bytes)), "10.0.26100.42");
        assert_eq!(resolve_file_version(None, Some(&bytes[..bytes.len() - 1])), "");
        assert_eq!(resolve_file_version(Some("2.0.1".into()), Some(bytes)), "2.0.1");

        let mut zero = info;
        zero.dwFileVersionMS = 0;
        zero.dwFileVersionLS = 0;
        assert_eq!(format_fixed_version(&zero), None);
        zero.dwSignature = 0x1234_5678;
        zero.dwFileVersionMS = 1 << 16;
        assert_eq!(format_fixed_version(&zero), None);
    }

    #[test]
    fn display_fields_omits_blank_and_unicode_duplicate_values() {
        let dup_company = PeVersionInfo {
            description: "Tool App".into(), company: "  Фирма Альфа  ".into(),
            product: "фирма альфа".into(), file_version: "1.2.3.4".into(),
        };
        assert_eq!(dup_company.display_fields(), vec![
            (PeField::Description, "Tool App"), (PeField::Company, "Фирма Альфа"), (PeField::Version, "1.2.3.4"),
        ]);
        let dup_desc = PeVersionInfo {
            description: "7-Zip".into(), company: "Igor Pavlov".into(), product: "7-zip".into(), file_version: "24.09".into(),
        };
        assert_eq!(dup_desc.display_fields(), vec![
            (PeField::Description, "7-Zip"), (PeField::Company, "Igor Pavlov"), (PeField::Version, "24.09"),
        ]);
        let distinct = PeVersionInfo {
            description: "Windows NT BASE API Client DLL".into(), company: "Microsoft Corporation".into(),
            product: "Microsoft Windows".into(), file_version: String::new(),
        };
        assert_eq!(distinct.display_fields(), vec![
            (PeField::Description, "Windows NT BASE API Client DLL"),
            (PeField::Company, "Microsoft Corporation"),
            (PeField::Product, "Microsoft Windows"),
        ]);
    }

    #[test]
    fn reads_real_system_binaries_and_rejects_corrupt_or_zero_byte_dlls() {
        for bin in [r"C:\Windows\System32\kernel32.dll", r"C:\Windows\System32\notepad.exe", r"C:\Windows\System32\cmd.exe"] {
            let p = Path::new(bin);
            if !p.exists() { continue; }
            let info = read_pe_version(p).unwrap_or_else(|| panic!("{bin} should carry version metadata"));
            assert!(!info.description.is_empty(), "{bin}: {info:?}");
            assert!(info.company.to_lowercase().contains("microsoft"), "{bin}: {info:?}");
            assert!(!info.file_version.is_empty(), "{bin}: {info:?}");
        }
        assert!(read_pe_version(Path::new(r"C:\Windows\System32\no_such_file.dll")).is_none());

        let base = std::env::temp_dir().join(format!("winrust-pe-tip-{}", std::process::id()));
        let cases: &[(&str, &[u8])] = &[
            ("txt", b"not a pe"),
            ("empty.dll", b""),
            ("corrupt.dll", b"not valid pe bytes at all"),
            ("trunc.dll", b"MZ\x90\x00\x03\x00"),
        ];
        for (suffix, data) in cases {
            let tmp = base.with_extension(suffix);
            let _ = std::fs::write(&tmp, data);
            assert!(read_pe_version(&tmp).is_none(), "{suffix} must yield None");
            let _ = std::fs::remove_file(&tmp);
        }
    }
}
