//! Internal WinRT interfaces used by the packaged context-menu catalog.

use std::ffi::c_void;
use windows::core::{GUID, HRESULT, HSTRING, Interface};

#[windows::core::interface("104c1aff-f09f-5aa1-945f-78737ee0fe45")]
pub(super) unsafe trait IFileExplorerAppExtensionStatics: windows::core::IUnknown {
    pub(super) fn get_iids(&self, count: *mut u32, iids: *mut *mut GUID) -> HRESULT;
    pub(super) fn get_runtime_class_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_trust_level(&self, out: *mut i32) -> HRESULT;
    pub(super) fn get_extensions(&self, item_type: *mut c_void, flags: u32, extensions: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_all_extensions(&self, flags: u32, extensions: *mut *mut c_void) -> HRESULT;
}

#[windows::core::interface("66c23d78-8e71-51ef-a184-ed7b6e6cdc90")]
pub(super) unsafe trait IFileExplorerAppExtension: windows::core::IUnknown {
    pub(super) fn get_iids(&self, count: *mut u32, iids: *mut *mut GUID) -> HRESULT;
    pub(super) fn get_runtime_class_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_trust_level(&self, out: *mut i32) -> HRESULT;
    pub(super) fn get_display_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_package_full_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_logo(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_verbs(&self, flags: u32, verbs: *mut *mut c_void) -> HRESULT;
}

#[windows::core::interface("eb16945b-3a5d-5a8a-b666-8dfe27e5c818")]
pub(super) unsafe trait IFileExplorerAppExtension2: windows::core::IUnknown {
    pub(super) fn get_iids(&self, count: *mut u32, iids: *mut *mut GUID) -> HRESULT;
    pub(super) fn get_runtime_class_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_trust_level(&self, out: *mut i32) -> HRESULT;
    pub(super) fn get_display_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_package_full_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_logo(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_is_l1_default(&self, out: *mut u8) -> HRESULT;
    pub(super) fn get_verbs(&self, flags: u32, verbs: *mut *mut c_void) -> HRESULT;
}

#[windows::core::interface("08ed2b5c-6ee2-5c20-b0e1-a1c0c739f17e")]
pub(super) unsafe trait IFileExplorerAppExtensionVectorView: windows::core::IUnknown {
    pub(super) fn get_iids(&self, count: *mut u32, iids: *mut *mut GUID) -> HRESULT;
    pub(super) fn get_runtime_class_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_trust_level(&self, out: *mut i32) -> HRESULT;
    pub(super) fn get_at(&self, index: u32, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_size(&self, out: *mut u32) -> HRESULT;
}

#[windows::core::interface("0e5f24ed-9bc4-5b7b-9ddb-46150318f868")]
pub(super) unsafe trait IFileExplorerAppExtensionVectorView2: windows::core::IUnknown {
    pub(super) fn get_iids(&self, count: *mut u32, iids: *mut *mut GUID) -> HRESULT;
    pub(super) fn get_runtime_class_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_trust_level(&self, out: *mut i32) -> HRESULT;
    pub(super) fn get_at(&self, index: u32, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_size(&self, out: *mut u32) -> HRESULT;
}

#[windows::core::interface("a79c3578-c5c8-5b61-afc7-8da842914434")]
pub(super) unsafe trait IPropertySetVectorView: windows::core::IUnknown {
    pub(super) fn get_iids(&self, count: *mut u32, iids: *mut *mut GUID) -> HRESULT;
    pub(super) fn get_runtime_class_name(&self, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_trust_level(&self, out: *mut i32) -> HRESULT;
    pub(super) fn get_at(&self, index: u32, out: *mut *mut c_void) -> HRESULT;
    pub(super) fn get_size(&self, out: *mut u32) -> HRESULT;
}

pub(super) unsafe fn from_raw<T: Interface>(ptr: *mut c_void) -> Option<T> {
    (!ptr.is_null()).then(|| unsafe { std::mem::transmute_copy(&ptr) })
}

pub(super) unsafe fn take_hstring(ptr: *mut c_void) -> Option<HSTRING> {
    (!ptr.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, HSTRING>(&ptr) })
}

pub(super) fn hstring_raw(s: &HSTRING) -> *mut c_void {
    unsafe { std::mem::transmute_copy::<HSTRING, *mut c_void>(s) }
}

