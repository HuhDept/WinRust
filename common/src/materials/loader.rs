//! Deferred System32-only loader for D3D11, D2D 1.1, DirectComposition, DWM, and User32 backdrop APIs.
//!
//! Uses `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)` + `GetProcAddress` behind `OnceLock`
//! so GPU DLLs are never loaded on HDD startup, RDP, Tier 1 GDI, or non-UI binaries.
//! Hardware-only (`D3D_DRIVER_TYPE_HARDWARE`); WARP is explicitly forbidden.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HMODULE, HWND};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

/// Direct3D driver type for hardware adapters. WARP (`D3D_DRIVER_TYPE_WARP = 5`) is forbidden.
pub const D3D_DRIVER_TYPE_HARDWARE: u32 = 1;

/// Direct3D feature levels supported by the Tier 2 hardware pipeline (highest to lowest).
pub const D3D_FEATURE_LEVEL_11_1: u32 = 0xB100;
pub const D3D_FEATURE_LEVEL_11_0: u32 = 0xB000;
pub const D3D_FEATURE_LEVEL_10_1: u32 = 0xA100;
pub const D3D_FEATURE_LEVEL_10_0: u32 = 0xA000;
pub const D3D_FEATURE_LEVEL_9_3: u32 = 0x9300;
pub const D3D_FEATURE_LEVEL_9_2: u32 = 0x9200;
pub const D3D_FEATURE_LEVEL_9_1: u32 = 0x9100;

/// Ordered hardware feature-level probe list (`11_0` down to `9_1`, never WARP).
pub const HARDWARE_FEATURE_LEVELS: [u32; 6] = [
    D3D_FEATURE_LEVEL_11_0,
    D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_9_3,
    D3D_FEATURE_LEVEL_9_2,
    D3D_FEATURE_LEVEL_9_1,
];

/// `ID2D1Factory1` IID (`{bb12d362-daee-4b9a-aa1d-14ba401cfa1f}`): Direct2D 1.1 is required.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

pub const IID_ID2D1_FACTORY1: Guid = Guid {
    data1: 0xBB12_D362,
    data2: 0xDAEE,
    data3: 0x4B9A,
    data4: [0xAA, 0x1D, 0x14, 0xBA, 0x40, 0x1C, 0xFA, 0x1F],
};

/// `D2D1_FACTORY_TYPE_SINGLE_THREADED`.
pub const D2D1_FACTORY_TYPE_SINGLE_THREADED: u32 = 0;

/// `D3D11CreateDevice` entry point signature.
pub type FnD3D11CreateDevice = unsafe extern "system" fn(
    adapter: *mut c_void,
    driver_type: u32,
    software: HMODULE,
    flags: u32,
    feature_levels: *const u32,
    feature_levels_count: u32,
    sdk_version: u32,
    device: *mut *mut c_void,
    feature_level: *mut u32,
    immediate_context: *mut *mut c_void,
) -> i32;

/// `D2D1CreateFactory` entry point signature (invoked with `IID_ID2D1_FACTORY1` only).
pub type FnD2D1CreateFactory = unsafe extern "system" fn(
    factory_type: u32,
    riid: *const Guid,
    factory_options: *const c_void,
    factory: *mut *mut c_void,
) -> i32;

/// `DCompositionCreateDevice` entry point signature.
pub type FnDCompositionCreateDevice = unsafe extern "system" fn(
    dxgi_device: *mut c_void,
    iid: *const Guid,
    dcomposition_device: *mut *mut c_void,
) -> i32;

/// `DwmSetWindowAttribute` entry point signature.
pub type FnDwmSetWindowAttribute = unsafe extern "system" fn(
    hwnd: HWND,
    attribute: u32,
    value: *const c_void,
    value_size: u32,
) -> i32;

/// `SetWindowCompositionAttribute` entry point signature (`user32.dll`).
pub type FnSetWindowCompositionAttribute = unsafe extern "system" fn(
    hwnd: HWND,
    data: *mut c_void,
) -> i32;

/// Full set of lazily resolved GPU + composition entry points for Tier 2 hardware rendering.
pub struct LoadedGpuDlls {
    pub d3d11_create_device: FnD3D11CreateDevice,
    pub d2d1_create_factory: FnD2D1CreateFactory,
    pub dcomposition_create_device: FnDCompositionCreateDevice,
    pub dwm_set_window_attribute: FnDwmSetWindowAttribute,
    pub set_window_composition_attribute: Option<FnSetWindowCompositionAttribute>,
}

/// Lightweight backdrop-only entry points (`dwmapi.dll` + `user32.dll`) that do not pull in D3D/D2D/DComp.
pub struct BackdropDlls {
    pub dwm_set_window_attribute: Option<FnDwmSetWindowAttribute>,
    pub set_window_composition_attribute: Option<FnSetWindowCompositionAttribute>,
}

static GPU_DLLS: OnceLock<Option<LoadedGpuDlls>> = OnceLock::new();
static BACKDROP_DLLS: OnceLock<BackdropDlls> = OnceLock::new();

fn load_system32(dll: &str) -> HMODULE {
    let wide: Vec<u16> = dll.encode_utf16().chain([0]).collect();
    unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

unsafe fn proc_addr<T>(module: HMODULE, symbol: &[u8]) -> Option<T> {
    if module.is_null() {
        return None;
    }
    let raw = unsafe { GetProcAddress(module, symbol.as_ptr()) }?;
    Some(unsafe { std::mem::transmute_copy(&raw) })
}

/// Lazily loads `d3d11.dll`, `d2d1.dll`, `dcomp.dll`, `dwmapi.dll`, and `user32.dll` from System32.
///
/// Returns `None` if any required hardware composition DLL or symbol is missing.
pub fn load_gpu_dlls() -> Option<&'static LoadedGpuDlls> {
    GPU_DLLS
        .get_or_init(|| unsafe {
            let d3d11 = load_system32("d3d11.dll");
            let d2d1 = load_system32("d2d1.dll");
            let dcomp = load_system32("dcomp.dll");
            let dwmapi = load_system32("dwmapi.dll");
            let user32 = load_system32("user32.dll");
            Some(LoadedGpuDlls {
                d3d11_create_device: proc_addr(d3d11, b"D3D11CreateDevice\0")?,
                d2d1_create_factory: proc_addr(d2d1, b"D2D1CreateFactory\0")?,
                dcomposition_create_device: proc_addr(dcomp, b"DCompositionCreateDevice\0")?,
                dwm_set_window_attribute: proc_addr(dwmapi, b"DwmSetWindowAttribute\0")?,
                set_window_composition_attribute: proc_addr(user32, b"SetWindowCompositionAttribute\0"),
            })
        })
        .as_ref()
}

/// Lazily loads only `dwmapi.dll` and `user32.dll` backdrop symbols without touching D3D11/D2D/DComp.
pub fn load_backdrop_dlls() -> &'static BackdropDlls {
    BACKDROP_DLLS.get_or_init(|| unsafe {
        let dwmapi = load_system32("dwmapi.dll");
        let user32 = load_system32("user32.dll");
        BackdropDlls {
            dwm_set_window_attribute: proc_addr(dwmapi, b"DwmSetWindowAttribute\0"),
            set_window_composition_attribute: proc_addr(user32, b"SetWindowCompositionAttribute\0"),
        }
    })
}

/// Returns `true` only for `D3D_DRIVER_TYPE_HARDWARE` (WARP and reference drivers are rejected).
pub const fn is_hardware_driver_type(driver_type: u32) -> bool {
    driver_type == D3D_DRIVER_TYPE_HARDWARE
}

/// Maximum 2D texture/surface dimension guaranteed by a Direct3D feature level.
///
/// - Feature Level 9.1 / 9.2 (or unknown lower): `2048`
/// - Feature Level 9.3: `4096`
/// - Feature Level 10.0 / 10.1: `8192`
/// - Feature Level 11.0+: `16384`
pub const fn max_surface_dim_for_feature_level(fl: u32) -> u32 {
    if fl >= D3D_FEATURE_LEVEL_11_0 {
        16384
    } else if fl >= D3D_FEATURE_LEVEL_10_0 {
        8192
    } else if fl >= D3D_FEATURE_LEVEL_9_3 {
        4096
    } else {
        2048
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_surface_dim_matches_d3d_feature_levels() {
        assert_eq!(max_surface_dim_for_feature_level(D3D_FEATURE_LEVEL_9_1), 2048);
        assert_eq!(max_surface_dim_for_feature_level(D3D_FEATURE_LEVEL_9_2), 2048);
        assert_eq!(max_surface_dim_for_feature_level(D3D_FEATURE_LEVEL_9_3), 4096);
        assert_eq!(max_surface_dim_for_feature_level(D3D_FEATURE_LEVEL_10_0), 8192);
        assert_eq!(max_surface_dim_for_feature_level(D3D_FEATURE_LEVEL_10_1), 8192);
        assert_eq!(max_surface_dim_for_feature_level(D3D_FEATURE_LEVEL_11_0), 16384);
        assert_eq!(max_surface_dim_for_feature_level(D3D_FEATURE_LEVEL_11_1), 16384);
    }

    #[test]
    fn hardware_driver_type_rejects_warp() {
        const D3D_DRIVER_TYPE_WARP: u32 = 5;
        assert!(is_hardware_driver_type(D3D_DRIVER_TYPE_HARDWARE));
        assert!(!is_hardware_driver_type(D3D_DRIVER_TYPE_WARP));
        assert!(!is_hardware_driver_type(0));
    }

    #[test]
    fn backdrop_dlls_resolve_from_system32() {
        let dlls = load_backdrop_dlls();
        assert!(dlls.dwm_set_window_attribute.is_some());
    }
}
