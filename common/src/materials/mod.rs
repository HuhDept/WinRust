//! Unified materials engine: deferred GPU DLL loader, `GpuDevice` fault circuit breaker,
//! pure-Win32 OS backdrop selector, generational Mica cache (`mica_v1.<gen>.bin`), and render passes.

pub mod aero_colorization;
pub mod backdrop_os;
pub mod device;
pub mod img_header;
pub mod loader;
pub mod mica_cache;
pub mod nine_slice;
pub mod parallax;
pub mod render_passes;
pub mod reveal;
pub mod shadow_cache;
pub mod texture_pack;

pub use aero_colorization::{AeroColorizationParams, RawDwmColorizationParams};
pub use backdrop_os::{BackdropRequest, OsBackdropAction, apply_os_backdrop, select_os_backdrop};
pub use device::{
    DeviceFaultReason, DeviceFaultTracker, FaultAction, GpuDeviceState, RenderFrameGuard,
    ResizePlan, SurfaceComposition,
};
pub use loader::{
    BackdropDlls, LoadedGpuDlls, is_hardware_driver_type, load_backdrop_dlls, load_gpu_dlls,
    max_surface_dim_for_feature_level,
};
pub use mica_cache::{
    MappedMicaCache, MicaCacheError, MicaCacheKey, MicaCacheView, MicaMonitorEntry,
    MicaMonitorRecord, blur_and_dither_bgra_opaque, cache_file_name, decode_mica_cache,
    encode_mica_cache, publish_mica_cache,
};
pub use render_passes::{
    AcrylicOverlayParams, AeroPassParams, ElevationBorderParams, GradientStop, LunaGradientParams,
    LunaVariant, PaintBackend, generate_noise_tile_64, sample_vertical_srgb,
};
pub use parallax::{
    compute_phase_px, parallax_allowed, DEFAULT_PATTERN_PERIOD_PX, FRAME_BUDGET_MS,
    OVER_BUDGET_STREAK_LIMIT, ParallaxBudget, ParallaxContext, REFRACTION_FACTOR,
};
