//! Detects missing WIC AVIF codec errors and offers to open Microsoft's AV1 Video Extension.
use crate::wide;
use std::{
    mem::size_of,
    path::Path,
    ptr::{null, null_mut},
};
use windows::{
    Win32::{
        Foundation::WINCODEC_ERR_COMPONENTNOTFOUND,
        System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
    },
    core::{Error, HRESULT},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::{IDYES, MB_ICONINFORMATION, MB_YESNO, MessageBoxW, SW_SHOWNORMAL},
    },
};

const AV1_STORE_URI: &str = "ms-windows-store://pdp/?productid=9MVZQVXJBQ9V";
const AV1_WEB_URL: &str = "https://apps.microsoft.com/detail/9mvzqvxjbq9v";

pub(crate) enum DecodeErr {
    MissingAvifCodec,
    Other(String),
}

fn is_avif_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("avif"))
}

fn is_missing_avif_codec(path: &Path, code: HRESULT) -> bool {
    is_avif_path(path) && code == WINCODEC_ERR_COMPONENTNOTFOUND
}

pub(crate) fn classify_error(path: &Path, err: &Error) -> DecodeErr {
    if is_missing_avif_codec(path, err.code()) {
        DecodeErr::MissingAvifCodec
    } else {
        DecodeErr::Other(err.message())
    }
}

pub(crate) const fn should_prompt_avif(already_prompted: bool, slideshow_active: bool) -> bool {
    !already_prompted && !slideshow_active
}

/// Asks whether to open Microsoft's free AV1 Video Extension in Microsoft Store (web fallback).
/// Caller must not hold an `APP` borrow because `MessageBoxW` pumps window messages.
pub(crate) fn prompt_avif_codec(hwnd: HWND) {
    let msg = wide(winrust_common::tr!("photoview.avif_codec_prompt"));
    let cap = wide(winrust_common::tr!("photoview.title"));
    let choice = unsafe { MessageBoxW(hwnd, msg.as_ptr(), cap.as_ptr(), MB_YESNO | MB_ICONINFORMATION) };
    if choice == IDYES {
        open_av1_extension();
    }
}

fn open_av1_extension() {
    let _ = std::thread::Builder::new().name("avif-codec-open".into()).spawn(|| {
        struct StaGuard(bool);
        impl Drop for StaGuard {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize() };
                }
            }
        }
        let _com = StaGuard(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() });
        if !shell_open(AV1_STORE_URI, SEE_MASK_FLAG_NO_UI) {
            let _ = shell_open(AV1_WEB_URL, 0);
        }
    });
}

fn shell_open(target: &str, mask: u32) -> bool {
    let verb = wide("open");
    let uri = wide(target);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = mask;
    info.hwnd = null_mut();
    info.lpVerb = verb.as_ptr();
    info.lpFile = uri.as_ptr();
    info.lpParameters = null();
    info.lpDirectory = null();
    info.nShow = SW_SHOWNORMAL;
    unsafe { ShellExecuteExW(&mut info) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_avif_codec_matches_only_avif_and_component_not_found() {
        assert!(is_missing_avif_codec(Path::new("photo.avif"), WINCODEC_ERR_COMPONENTNOTFOUND));
        assert!(is_missing_avif_codec(Path::new("C:\\pics\\IMG_01.AVIF"), WINCODEC_ERR_COMPONENTNOTFOUND));
        assert!(!is_missing_avif_codec(Path::new("photo.png"), WINCODEC_ERR_COMPONENTNOTFOUND));
        assert!(!is_missing_avif_codec(Path::new("photo.avif"), HRESULT(0x8007_0002_u32 as i32)));
        assert!(!is_missing_avif_codec(Path::new("avif"), WINCODEC_ERR_COMPONENTNOTFOUND));
    }

    #[test]
    fn classify_error_preserves_other_errors() {
        let missing = Error::from_hresult(WINCODEC_ERR_COMPONENTNOTFOUND);
        assert!(matches!(classify_error(Path::new("a.avif"), &missing), DecodeErr::MissingAvifCodec));
        match classify_error(Path::new("a.jpg"), &missing) {
            DecodeErr::Other(msg) => assert_eq!(msg, missing.message()),
            DecodeErr::MissingAvifCodec => panic!("expected DecodeErr::Other for non-AVIF path"),
        }
    }

    #[test]
    fn prompt_gating_runs_once_and_skips_slideshows() {
        assert!(should_prompt_avif(false, false));
        assert!(!should_prompt_avif(true, false));
        assert!(!should_prompt_avif(false, true));
        assert!(!should_prompt_avif(true, true));
    }
}
