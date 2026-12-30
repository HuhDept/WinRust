//! Flip 3D backend selection with autodetection and manual override.
//! No `SetCloak`.

/// Minimum OS build where WGC borderless mode works without a yellow border.
/// Win10 >= 20348 / Win11 22000+ where `IsBorderRequired = false` works without yellow border.
pub const WGC_BORDERLESS_MIN_BUILD: u32 = 20348;

/// Backend requested by the user or autodetection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flip3dRequestedBackend {
    Auto,
    DwmCascade25D,
    WgcPerspective3D,
}

/// Active backend resolved after autodetection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flip3dActiveBackend {
    DwmCascade25D,
    WgcPerspective3D { yellow_border_warning: bool },
}

/// Environment snapshot used to select the Flip 3D backend.
#[derive(Debug, Clone, Copy)]
pub struct Flip3dEnv {
    pub os_build: u32,
    pub tier2_gpu_hw: bool,
    pub remote_session: bool,
    pub battery_saver: bool,
    pub wgc_init_failed: bool,
}

/// Selects the active Flip 3D backend from the requested mode and environment.
pub fn select_flip3d_backend(
    req: Flip3dRequestedBackend,
    env: &Flip3dEnv,
) -> Flip3dActiveBackend {
    match req {
        Flip3dRequestedBackend::Auto => {
            if env.os_build >= WGC_BORDERLESS_MIN_BUILD
                && env.tier2_gpu_hw
                && !env.remote_session
                && !env.battery_saver
                && !env.wgc_init_failed
            {
                Flip3dActiveBackend::WgcPerspective3D {
                    yellow_border_warning: false,
                }
            } else {
                Flip3dActiveBackend::DwmCascade25D
            }
        }
        Flip3dRequestedBackend::DwmCascade25D => Flip3dActiveBackend::DwmCascade25D,
        Flip3dRequestedBackend::WgcPerspective3D => {
            if env.tier2_gpu_hw && !env.wgc_init_failed {
                Flip3dActiveBackend::WgcPerspective3D {
                    yellow_border_warning: env.os_build < WGC_BORDERLESS_MIN_BUILD,
                }
            } else {
                Flip3dActiveBackend::DwmCascade25D
            }
        }
    }
}
