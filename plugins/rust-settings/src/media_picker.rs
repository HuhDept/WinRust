//! Prefer the shell's thumbnail-capable dialog. Keep the standalone browser for
//! machines without the Windows shell components needed by IFileOpenDialog.
use crate::*;
mod fallback;
use windows::{
    core::{GUID, HRESULT, HSTRING, PCWSTR},
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
        UI::Shell::{self, Common::COMDLG_FILTERSPEC, IFileOpenDialog, IShellItem},
    },
};

#[derive(Clone, Copy)]
pub(super) enum Media { Picture, Video, Folder, StartIcon }

impl Media {
    fn filter(self) -> String {
        match self { Self::Picture => backdrop::image_filter(), Self::StartIcon => topbar_opts::icon_filter(), Self::Video => live::filter(), Self::Folder => String::new() }
    }

    // Separate histories so the last video directory never displaces Pictures.
    fn location(self) -> (GUID, GUID) {
        match self {
            Self::Folder => (Shell::FOLDERID_Profile, GUID::from_u128(0x49e31ea9_aee3_49b2_958e_354895a13a9a)),
            Self::StartIcon => (Shell::FOLDERID_Pictures, GUID::from_u128(0xd3062fa1_4364_4f13_a70b_3ebf95b78569)),
            Self::Picture => (Shell::FOLDERID_Pictures, GUID::from_u128(0xbc734d37_b084_4618_a148_a3a33690d48d)),
            Self::Video => (Shell::FOLDERID_Videos, GUID::from_u128(0xf131f958_d2f4_4a25_878c_3474b28c2ffa)),
        }
    }
}

pub(super) fn choose(owner: HWND, kind: Media) -> Option<String> {
    let filter = kind.filter();
    // The WinRust companion recognizes this owner property and leaves the
    // native dialog alone. Restore it before launching any fallback.
    let marker = windows_sys::core::w!("WinRust.DirectPicker");
    let result = unsafe {
        let marked = GetPropW(owner, marker).is_null() && SetPropW(owner, marker, owner) != 0;
        let result = browse(owner, kind, &filter);
        if marked { RemovePropW(owner, marker); }
        result
    };
    resolve(result, || fallback::choose(owner, kind))
}

fn resolve(result: windows::core::Result<String>, fallback: impl FnOnce() -> Option<String>) -> Option<String> {
    match result {
        Ok(file) => Some(file),
        Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED) => None,
        Err(_) => fallback(),
    }
}

fn browse(owner: HWND, kind: Media, filter: &str) -> windows::core::Result<String> {
    let (folder, history) = kind.location();
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&Shell::FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let common = d.GetOptions()? | Shell::FOS_FORCEFILESYSTEM | Shell::FOS_PATHMUSTEXIST | Shell::FOS_NOCHANGEDIR;
        if matches!(kind, Media::Folder) {
            d.SetOptions(common | Shell::FOS_PICKFOLDERS)?;
        } else {
            let (name, pattern) = filter.split_once('\0').ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG))?;
            let (name, pattern) = (HSTRING::from(name), HSTRING::from(pattern));
            d.SetOptions(common | Shell::FOS_FILEMUSTEXIST | Shell::FOS_FORCEPREVIEWPANEON)?;
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }])?;
        }
        let _ = d.SetClientGuid(&history);
        if let Ok(item) = Shell::SHGetKnownFolderItem::<IShellItem>(&folder, Shell::KF_FLAG_DEFAULT, None) {
            let _ = d.SetDefaultFolder(&item);
        }
        d.Show(Some(windows::Win32::Foundation::HWND(owner)))?;
        let path = d.GetResult()?.GetDisplayName(Shell::SIGDN_FILESYSPATH)?;
        let file = String::from_utf16_lossy(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_types_have_distinct_history_and_one_localized_filter() {
        assert_ne!(Media::Picture.location().1, Media::Video.location().1);
        assert_ne!(Media::Folder.location().1, Media::Picture.location().1);
        assert_ne!(Media::StartIcon.location().1, Media::Picture.location().1);
        assert!(Media::Folder.filter().is_empty());
        for (kind, ext) in [(Media::Picture, "*.jpg"), (Media::Video, "*.mp4"), (Media::StartIcon, "*.ico")] {
            let spec = kind.filter();
            let (name, pattern) = spec.split_once('\0').unwrap();
            assert!(!name.is_empty() && !pattern.contains('\0'));
            assert!(pattern.split(';').any(|s| s == ext));
        }
    }

    #[test]
    fn only_failure_can_open_a_second_dialog() {
        let err = |code| Err(windows::core::Error::from_hresult(HRESULT::from_win32(code)));
        assert_eq!(resolve(err(ERROR_CANCELLED), || panic!()), None);
        assert_eq!(resolve(Ok("image.png".into()), || panic!()).as_deref(), Some("image.png"));
        assert_eq!(resolve(err(ERROR_NOT_SUPPORTED), || Some("fallback".into())).as_deref(), Some("fallback"));
    }
}
