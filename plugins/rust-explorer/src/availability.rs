//! rust-explorer: "Availability status" of cloud files (files on demand).
//!
//! In a cloud sync root (iCloud Photos, iCloud Drive, OneDrive, Yandex Disk and any other Cloud Files API
//! provider) Windows Explorer shows a column with the state of placeholder files. The state comes from the
//! FILE_ATTRIBUTE_* bits the Cloud Files filter driver (cldflt.sys) sets on the file; reading attributes
//! never opens the file data stream, so a cloud-only item is not downloaded.
//!
//! By default Windows disguises locally available placeholders (PHCM_DISGUISE_PLACEHOLDER), stripping
//! FILE_ATTRIBUTE_REPARSE_POINT from hydrated cloud folders and files. Callers that read availability wrap
//! their metadata lookup in `with_exposed_placeholders` (or use `state_at_disguised`), which temporarily sets
//! `PHCM_EXPOSE_PLACEHOLDERS` on the current thread only and restores the previous mode on drop. That keeps
//! every other link/reparse check in the process untouched.
//!
//! States, as the Cloud Files API defines them (CfGetPlaceholderStateFromAttributeTag):
//!   * cloud-only ("Available when online"): Offline | Unpinned | Recall on data access (only metadata is local);
//!   * local ("Available on this device"): Archive | Reparse point (data is here, may return to the cloud);
//!   * pinned ("Always available on this device"): Archive | Reparse point | Pinned (stays on the device).
//!
//! Everything else (ordinary files and folders) has no availability and shows an empty cell.

use std::{fs, os::windows::{fs::{MetadataExt, OpenOptionsExt}, io::AsRawHandle}, path::Path, sync::OnceLock};
use winrust_common::tr;
use windows_sys::{
    Win32::{
        Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        },
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    },
    w,
};

/// `FSCTL_GET_REPARSE_POINT`: read the reparse tag of a link without following it or hydrating a cloud file.
const FSCTL_GET_REPARSE_POINT: u32 = 0x0009_00A8;
const IO_REPARSE_TAG_CLOUD: u32 = 0x9000_001A;
const CLOUD_TAG_MASK: u32 = 0xFFFF_00FF;

/// Thread placeholder compatibility mode that surfaces `FILE_ATTRIBUTE_REPARSE_POINT` on local cloud placeholders.
const PHCM_EXPOSE_PLACEHOLDERS: i8 = 2;

pub(crate) const ATTR_REPARSE_POINT: u32 = 0x0000_0400;
pub(crate) const ATTR_OFFLINE: u32 = 0x0000_1000;
pub(crate) const ATTR_RECALL_ON_OPEN: u32 = 0x0004_0000;
pub(crate) const ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
pub(crate) const ATTR_PINNED: u32 = 0x0008_0000;
pub(crate) const ATTR_UNPINNED: u32 = 0x0010_0000;

const ANY_CLOUD_OR_REPARSE: u32 = ATTR_REPARSE_POINT
    | ATTR_OFFLINE
    | ATTR_RECALL_ON_OPEN
    | ATTR_RECALL_ON_DATA_ACCESS
    | ATTR_PINNED
    | ATTR_UNPINNED;

pub(crate) const NONE: u8 = 0; // ordinary file or folder: the cell is empty
pub(crate) const ONLINE: u8 = 1; // cloud-only: "Available when online"
pub(crate) const LOCAL: u8 = 2; // "Available on this device"
pub(crate) const ALWAYS: u8 = 3; // "Always available on this device"

type SetThreadPlaceholderMode = unsafe extern "system" fn(i8) -> i8;

fn set_thread_placeholder_mode(mode: i8) -> Option<i8> {
    static SET_MODE: OnceLock<Option<SetThreadPlaceholderMode>> = OnceLock::new();
    let func = (*SET_MODE.get_or_init(|| unsafe {
        let ntdll = GetModuleHandleW(w!("ntdll.dll"));
        if ntdll.is_null() { return None; }
        GetProcAddress(ntdll, c"RtlSetThreadPlaceholderCompatibilityMode".as_ptr().cast())
            .map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, SetThreadPlaceholderMode>(f))
    }))?;
    Some(unsafe { func(mode) })
}

/// Returns the mode to restore on drop: `None` on error (`prev < 0`) or if already in `desired`.
fn restore_mode(prev: i8, desired: i8) -> Option<i8> {
    (prev >= 0 && prev != desired).then_some(prev)
}

/// RAII guard that temporarily exposes Cloud Files placeholders on the current thread only.
pub(crate) struct ExposePlaceholders {
    prev: Option<i8>,
}

impl ExposePlaceholders {
    pub(crate) fn enter() -> Self {
        let prev = set_thread_placeholder_mode(PHCM_EXPOSE_PLACEHOLDERS)
            .and_then(|p| restore_mode(p, PHCM_EXPOSE_PLACEHOLDERS));
        Self { prev }
    }
}

impl Drop for ExposePlaceholders {
    fn drop(&mut self) {
        if let Some(prev) = self.prev {
            let _ = set_thread_placeholder_mode(prev);
        }
    }
}

/// Runs `f` with `PHCM_EXPOSE_PLACEHOLDERS` active on the current thread, restoring the previous
/// mode when `f` returns or unwinds.
pub(crate) fn with_exposed_placeholders<T>(f: impl FnOnce() -> T) -> T {
    let _expose = ExposePlaceholders::enter();
    f()
}

/// A cloud placeholder with only the reparse bit is indistinguishable from a symlink, junction or mount point
/// by its attributes alone; those must confirm a cloud reparse tag first. `state_at` does that for a real path.
fn classified(attrs: u32, cloud_reparse: bool) -> u8 {
    let placeholder = attrs & (ATTR_REPARSE_POINT | ATTR_OFFLINE | ATTR_RECALL_ON_DATA_ACCESS | ATTR_RECALL_ON_OPEN) != 0;
    if !placeholder { return NONE; }
    if attrs & ATTR_PINNED != 0 { return ALWAYS; }
    if attrs & (ATTR_OFFLINE | ATTR_RECALL_ON_DATA_ACCESS | ATTR_RECALL_ON_OPEN | ATTR_UNPINNED) != 0 { return ONLINE; }
    if attrs & ATTR_REPARSE_POINT != 0 && !cloud_reparse { return NONE; }
    LOCAL
}

/// The availability state from attributes alone (`std::os::windows::fs::MetadataExt::file_attributes`). A reparse
/// point carrying no cloud-only or pinned bits is reported as none here: it may be an ordinary link or junction.
#[cfg(test)]
pub(crate) fn state(attrs: u32) -> u8 { classified(attrs, false) }

/// Whether `tag` is a Cloud Files placeholder tag (`IO_REPARSE_TAG_CLOUD`, `_CLOUD_1..`, `_CLOUD_ROOT`/`_ON_DEMAND`).
fn is_cloud_tag(tag: u32) -> bool { tag & CLOUD_TAG_MASK == IO_REPARSE_TAG_CLOUD }

/// Reads the reparse tag of `path` without following links or recalling cloud content.
fn cloud_reparse(path: &Path) -> bool {
    let Ok(file) = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(crate::exact::exact(path))
    else { return false };
    let mut buf = [0u8; 16 * 1024];
    let mut got = 0u32;
    let ok = unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            file.as_raw_handle(), FSCTL_GET_REPARSE_POINT, std::ptr::null(), 0,
            buf.as_mut_ptr().cast(), buf.len() as u32, &mut got, std::ptr::null_mut(),
        )
    };
    if ok == 0 || got < 4 { return false; }
    is_cloud_tag(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))
}

/// The availability state for `path`: confirms a cloud reparse tag only for reparse-only placeholder candidates.
/// If the handle or ioctl fails (e.g. access denied), an ordinary local placeholder shows no cell.
pub(crate) fn state_at(path: &Path, attrs: u32) -> u8 {
    let reparse_only = attrs & ATTR_REPARSE_POINT != 0
        && attrs & (ATTR_OFFLINE | ATTR_RECALL_ON_OPEN | ATTR_RECALL_ON_DATA_ACCESS | ATTR_PINNED | ATTR_UNPINNED) == 0;
    classified(attrs, reparse_only && cloud_reparse(path))
}

/// Availability state for `path` when `attrs` came from default (disguised) enumeration.
/// Already-visible cloud or reparse flags are classified directly; otherwise attributes are
/// re-read under `with_exposed_placeholders` so locally available cloud items are detected.
pub(crate) fn state_at_disguised(path: &Path, attrs: u32) -> u8 {
    if attrs & ANY_CLOUD_OR_REPARSE != 0 {
        return state_at(path, attrs);
    }
    with_exposed_placeholders(|| {
        let Ok(m) = crate::exact::symlink_metadata(path) else { return NONE };
        state_at(path, m.file_attributes())
    })
}

/// Resolves `(metadata, availability)` for a path whose link metadata was read inside
/// `with_exposed_placeholders`. Cloud placeholders keep their own metadata and availability;
/// symlinks and other non-cloud reparse points follow their target while keeping `NONE`.
pub(crate) fn resolve_entry(path: &Path, link_meta: Option<fs::Metadata>) -> (Option<fs::Metadata>, u8) {
    let avail = link_meta.as_ref().map_or(NONE, |m| state_at(path, m.file_attributes()));
    let meta = if avail == NONE && link_meta.as_ref().is_none_or(|m| m.is_symlink() || (m.file_attributes() & ATTR_REPARSE_POINT != 0)) {
        crate::exact::metadata(path).ok().or(link_meta)
    } else {
        link_meta
    };
    (meta, avail)
}

/// The column heading, worded as Windows Explorer words it (propsys.dll.mui, "Availability status").
pub(crate) fn label() -> &'static str {
    tr!("rust_explorer.availability_status")
}

/// Whether the column has anything to show: as in Windows Explorer, only where there are cloud files.
pub(crate) fn any(mut states: impl Iterator<Item = u8>) -> bool { states.any(|st| st != NONE) }

/// The heading of the availability column: empty on This PC, whose rows are drives.
pub(crate) fn header(drives: bool) -> &'static str {
    if drives { "" } else { label() }
}

/// The cell text, worded as Windows Explorer words it (propsys.dll.mui, "Availability status").
pub(crate) fn text(st: u8) -> &'static str {
    match st {
        ONLINE => tr!("rust_explorer.available_when_online"),
        LOCAL => tr!("rust_explorer.available_on_this_device"),
        ALWAYS => tr!("rust_explorer.always_available_on_this_device"),
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::{lang, Lang};

    #[test]
    fn the_column_needs_a_cloud_file() {
        assert!(!super::any([NONE, NONE].into_iter()));
        assert!(!super::any(std::iter::empty()));
        assert!(super::any([NONE, ONLINE].into_iter()));
        assert!(super::any([NONE, LOCAL].into_iter()));
    }

    #[test]
    fn states_follow_the_cloud_files_attribute_flags() {
        // iCloud Photos placeholder: Archive | Sparse | Reparse point | Offline | Unpinned | Recall on data access
        assert_eq!(state(0x0050_1620), ONLINE);
        // always available: Archive | Reparse point | Pinned (file and folder)
        assert_eq!(state(0x0008_0420), ALWAYS);
        assert_eq!(state(0x0008_0410), ALWAYS);
        // locally available OneDrive folders and files (#4914): exposed attributes with cloud tag -> LOCAL
        for exposed in [0x0000_0410, 0x0000_0411, 0x0000_0431, 0x0000_0420, 0x0000_0421] {
            assert_eq!(state(exposed), NONE, "0x{exposed:x} needs cloud reparse tag confirmation");
            assert_eq!(classified(exposed, true), LOCAL, "0x{exposed:x} with cloud tag is LOCAL");
        }
        // disguised attributes (PHCM_DISGUISE_PLACEHOLDER) omit FILE_ATTRIBUTE_REPARSE_POINT -> NONE
        for disguised in [0x0000_0010, 0x0000_0011, 0x0000_0031, 0x0000_0020, 0x0000_0021] {
            assert_eq!(classified(disguised, true), NONE, "disguised 0x{disguised:x} has no placeholder bit");
        }
        // cloud-only files remain ONLINE whether exposed or disguised
        assert_eq!(state(0x0040_1620), ONLINE);
        assert_eq!(state(0x0040_0020), ONLINE);
        // a symlink, junction or mount point: Archive | Reparse point with another tag
        assert_eq!(classified(ATTR_REPARSE_POINT, false), NONE);
        // recall on open alone is a cloud-only placeholder too
        assert_eq!(state(ATTR_RECALL_ON_OPEN), ONLINE);
    }

    #[test]
    fn cloud_tags_exclude_other_reparse_points() {
        assert!(is_cloud_tag(IO_REPARSE_TAG_CLOUD));
        assert!(is_cloud_tag(0x9000_101A)); // IO_REPARSE_TAG_CLOUD_1 / _CLOUD_ROOT
        assert!(is_cloud_tag(0x9000_601A)); // OneDrive hydrated folder/file tag (#4914)
        assert!(is_cloud_tag(0x9000_E01A)); // OneDrive hydrated folder/file tag (#4914)
        assert!(is_cloud_tag(0x9000_A01A)); // IO_REPARSE_TAG_CLOUD_A
        assert!(is_cloud_tag(0x9000_301A)); // IO_REPARSE_TAG_CLOUD_ROOT_ON_DEMAND
        assert!(!is_cloud_tag(0xA000_000C)); // IO_REPARSE_TAG_SYMLINK
        assert!(!is_cloud_tag(0xA000_0003)); // IO_REPARSE_TAG_MOUNT_POINT
        assert!(!is_cloud_tag(0x9000_001C)); // IO_REPARSE_TAG_PROJFS
        assert!(!is_cloud_tag(0x9000_001B));
    }

    #[test]
    fn restore_mode_handles_nesting_and_errors() {
        assert_eq!(restore_mode(0, PHCM_EXPOSE_PLACEHOLDERS), Some(0));
        assert_eq!(restore_mode(1, PHCM_EXPOSE_PLACEHOLDERS), Some(1));
        assert_eq!(restore_mode(PHCM_EXPOSE_PLACEHOLDERS, PHCM_EXPOSE_PLACEHOLDERS), None);
        assert_eq!(restore_mode(-1, PHCM_EXPOSE_PLACEHOLDERS), None);
        assert_eq!(restore_mode(-2, PHCM_EXPOSE_PLACEHOLDERS), None);
    }

    #[test]
    fn expose_placeholders_guard_restores_thread_mode_and_supports_nesting() {
        let Some(initial) = set_thread_placeholder_mode(0) else { return };
        let _ = set_thread_placeholder_mode(initial);
        {
            let _outer = ExposePlaceholders::enter();
            assert_eq!(set_thread_placeholder_mode(PHCM_EXPOSE_PLACEHOLDERS), Some(PHCM_EXPOSE_PLACEHOLDERS));
            {
                let _inner = ExposePlaceholders::enter();
                assert_eq!(set_thread_placeholder_mode(PHCM_EXPOSE_PLACEHOLDERS), Some(PHCM_EXPOSE_PLACEHOLDERS));
            }
            // inner drop must leave outer exposed mode active
            assert_eq!(set_thread_placeholder_mode(PHCM_EXPOSE_PLACEHOLDERS), Some(PHCM_EXPOSE_PLACEHOLDERS));
        }
        // outer drop restores the exact previous mode
        let after = set_thread_placeholder_mode(initial).unwrap();
        assert_eq!(after, initial);
    }

    #[test]
    fn state_at_disguised_returns_none_for_ordinary_local_dir() {
        let dir = std::env::temp_dir();
        assert_eq!(state_at_disguised(&dir, 0x10), NONE);
    }

    #[test]
    fn texts_follow_the_state_and_match_the_language() {
        assert_eq!(text(NONE), "");
        assert!(!label().is_empty());
        assert!(header(true).is_empty() && !header(false).is_empty(), "no availability heading on This PC");
        for st in [ONLINE, LOCAL, ALWAYS] {
            assert!(!text(st).is_empty());
        }
        if matches!(lang!(), Lang::Ru) {
            assert_eq!(text(ONLINE), "Доступно: когда подключен к сети");
            assert_eq!(text(LOCAL), "Доступно на этом устройстве");
            assert_eq!(text(ALWAYS), "Всегда доступно на этом устройстве");
        }
    }
}
