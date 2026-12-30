//! Flip 3D module: autodetection + manual backend selector, card layout.
//! Re-exports and unit tests.

mod backend;
mod layout;

pub use backend::{
    select_flip3d_backend, Flip3dActiveBackend, Flip3dEnv, Flip3dRequestedBackend,
    WGC_BORDERLESS_MIN_BUILD,
};
pub use layout::{compute_flip3d_slots, FlipCardPlacement, MAX_VISIBLE_CARDS};

#[cfg(test)]
mod tests {
    use super::*;

    fn env(os_build: u32, tier2_gpu_hw: bool) -> Flip3dEnv {
        Flip3dEnv {
            os_build,
            tier2_gpu_hw,
            remote_session: false,
            battery_saver: false,
            wgc_init_failed: false,
        }
    }

    #[test]
    fn auto_win10_ltsc_17763_uses_dwm_cascade() {
        let env = env(17763, true);
        assert_eq!(
            select_flip3d_backend(Flip3dRequestedBackend::Auto, &env),
            Flip3dActiveBackend::DwmCascade25D
        );
    }

    #[test]
    fn auto_win10_19044_uses_dwm_cascade() {
        let env = env(19044, true);
        assert_eq!(
            select_flip3d_backend(Flip3dRequestedBackend::Auto, &env),
            Flip3dActiveBackend::DwmCascade25D
        );
    }

    #[test]
    fn auto_win11_22621_with_gpu_uses_wgc_no_warning() {
        let env = env(22621, true);
        assert_eq!(
            select_flip3d_backend(Flip3dRequestedBackend::Auto, &env),
            Flip3dActiveBackend::WgcPerspective3D {
                yellow_border_warning: false,
            }
        );
    }

    #[test]
    fn auto_win11_26100_with_gpu_uses_wgc_no_warning() {
        let env = env(26100, true);
        assert_eq!(
            select_flip3d_backend(Flip3dRequestedBackend::Auto, &env),
            Flip3dActiveBackend::WgcPerspective3D {
                yellow_border_warning: false,
            }
        );
    }

    #[test]
    fn auto_wgc_init_failed_falls_back_to_dwm() {
        let mut env = env(22621, true);
        env.wgc_init_failed = true;
        assert_eq!(
            select_flip3d_backend(Flip3dRequestedBackend::Auto, &env),
            Flip3dActiveBackend::DwmCascade25D
        );
    }

    #[test]
    fn forced_wgc_on_17763_yellow_border_warning() {
        let env = env(17763, true);
        assert_eq!(
            select_flip3d_backend(Flip3dRequestedBackend::WgcPerspective3D, &env),
            Flip3dActiveBackend::WgcPerspective3D {
                yellow_border_warning: true,
            }
        );
    }

    #[test]
    fn forced_wgc_no_gpu_falls_back_to_dwm() {
        let env = env(22621, false);
        assert_eq!(
            select_flip3d_backend(Flip3dRequestedBackend::WgcPerspective3D, &env),
            Flip3dActiveBackend::DwmCascade25D
        );
    }

    #[test]
    fn compute_flip3d_slots_returns_max_nine_recycled() {
        let backend = Flip3dActiveBackend::WgcPerspective3D {
            yellow_border_warning: false,
        };
        let slots = compute_flip3d_slots(20, 5, 1920, 1080, backend);
        assert_eq!(slots.len(), MAX_VISIBLE_CARDS);
        let expected_indices: Vec<usize> = (0..9).map(|o| (5 + o) % 20).collect();
        let actual: Vec<usize> = slots.iter().map(|s| s.window_index).collect();
        assert_eq!(actual, expected_indices);
        for (i, s) in slots.iter().enumerate() {
            assert_eq!(s.slot, i);
            assert_eq!(s.skew_deg, 22.0);
        }
    }

    #[test]
    fn compute_flip3d_slots_dwm_cascade_zero_skew() {
        let slots = compute_flip3d_slots(3, 0, 1920, 1080, Flip3dActiveBackend::DwmCascade25D);
        assert_eq!(slots.len(), 3);
        for s in &slots {
            assert_eq!(s.skew_deg, 0.0);
        }
    }
}
