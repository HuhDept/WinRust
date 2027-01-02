//! Surface composition mode, GPU device fault circuit breaker, and synchronous resize planning.
//!
//! Pure state machines testable with injected timestamps (`u64` ms) without creating a real D3D device.

use super::loader::max_surface_dim_for_feature_level;

/// Sliding window in milliseconds for counting GPU device faults.
pub const FAULT_WINDOW_MS: u64 = 10_000;
/// Fault count within `FAULT_WINDOW_MS` that permanently locks the session to Tier 1 GDI.
pub const FAULT_LOCK_THRESHOLD: usize = 3;

/// DXGI swap-chain format (`DXGI_FORMAT_B8G8R8A8_UNORM`).
pub const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
/// DXGI alpha mode (`DXGI_ALPHA_MODE_PREMULTIPLIED`) required for DirectComposition visuals.
pub const DXGI_ALPHA_MODE_PREMULTIPLIED: u32 = 1;
/// DXGI scaling mode (`DXGI_SCALING_STRETCH`) to avoid resize gutters during flip-model updates.
pub const DXGI_SCALING_STRETCH: u32 = 0;
/// DXGI swap effect (`DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`).
pub const DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL: u32 = 3;

/// Composition strategy chosen per top-level window based on whether it hosts child HWNDs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SurfaceComposition {
    /// 100% Direct2D window without child HWNDs: `WS_EX_NOREDIRECTIONBITMAP` + DirectComposition
    /// swapchain (`B8G8R8A8_UNORM`, `DXGI_ALPHA_MODE_PREMULTIPLIED`), one surface per monitor (FL9.x-safe).
    DCompLayered,
    /// Hybrid window containing child HWNDs: OS DWM frame attributes + opaque Tier 1 GDI client.
    HybridGdiClient,
}

impl SurfaceComposition {
    /// Selects `DCompLayered` only when the window has no child HWNDs.
    pub const fn for_window(has_child_hwnds: bool) -> Self {
        if has_child_hwnds {
            Self::HybridGdiClient
        } else {
            Self::DCompLayered
        }
    }

    /// Returns `true` when the window must be created with `WS_EX_NOREDIRECTIONBITMAP`.
    pub const fn requires_no_redirection_bitmap(self) -> bool {
        matches!(self, Self::DCompLayered)
    }

    /// Returns `true` when the window renders through a DirectComposition swap chain.
    pub const fn uses_dcomp_swapchain(self) -> bool {
        matches!(self, Self::DCompLayered)
    }
}

/// Reason a GPU device or composition target had to be invalidated.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DeviceFaultReason {
    DeviceRemoved,
    DeviceReset,
    RecreateTarget,
    CompositionDeviceInvalid,
}

/// Action returned by `DeviceFaultTracker::record_fault`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FaultAction {
    /// Recreate device-dependent resources under the new generation number.
    Recreate { generation: u64 },
    /// Permanently lock this process session to Tier 1 opaque GDI.
    LockTier1Session,
}

/// Pure sliding-window circuit breaker that prevents infinite GPU recreation loops.
///
/// Three faults within `10_000 ms` lock the session to Tier 1 permanently.
#[derive(Clone, Debug)]
pub struct DeviceFaultTracker {
    generation: u64,
    recent_faults: Vec<u64>,
    locked_tier1: bool,
    last_reason: Option<DeviceFaultReason>,
}

impl Default for DeviceFaultTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceFaultTracker {
    pub const fn new() -> Self {
        Self {
            generation: 1,
            recent_faults: Vec::new(),
            locked_tier1: false,
            last_reason: None,
        }
    }

    /// Returns `true` once the circuit breaker has tripped for the remainder of the session.
    pub const fn is_session_locked_to_tier1(&self) -> bool {
        self.locked_tier1
    }

    /// Current device generation counter (monotonically increasing on each recreation).
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Most recent fault reason recorded, if any.
    pub const fn last_reason(&self) -> Option<DeviceFaultReason> {
        self.last_reason
    }

    /// Records a device fault at `now_ms` and decides whether to recreate or lock to Tier 1.
    pub fn record_fault(&mut self, now_ms: u64, reason: DeviceFaultReason) -> FaultAction {
        self.last_reason = Some(reason);
        if self.locked_tier1 {
            return FaultAction::LockTier1Session;
        }
        let cutoff = now_ms.saturating_sub(FAULT_WINDOW_MS);
        self.recent_faults.retain(|&ts| ts >= cutoff && ts <= now_ms);
        self.recent_faults.push(now_ms);
        if self.recent_faults.len() >= FAULT_LOCK_THRESHOLD {
            self.locked_tier1 = true;
            return FaultAction::LockTier1Session;
        }
        self.generation = self.generation.saturating_add(1);
        FaultAction::Recreate { generation: self.generation }
    }
}

/// Swap-chain resize parameters clamped to the active feature level's texture limit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResizePlan {
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub alpha_mode: u32,
    pub scaling: u32,
    pub swap_effect: u32,
    /// `true` to render + `Present` + `DComp::Commit` synchronously; `false` to paint solid during `WM_ENTERSIZEMOVE`.
    pub sync_present_and_commit: bool,
    pub solid_during_sizemove: bool,
}

/// Active GPU device metadata paired with its fault circuit breaker.
#[derive(Clone, Debug)]
pub struct GpuDeviceState {
    pub generation: u64,
    pub feature_level: u32,
    pub tracker: DeviceFaultTracker,
}

impl GpuDeviceState {
    pub const fn new(feature_level: u32) -> Self {
        Self {
            generation: 1,
            feature_level,
            tracker: DeviceFaultTracker::new(),
        }
    }

    /// Maximum surface width/height permitted on the active D3D feature level.
    pub const fn max_surface_dim(&self) -> u32 {
        max_surface_dim_for_feature_level(self.feature_level)
    }

    /// Returns `true` when GPU faults have permanently locked this session to Tier 1.
    pub const fn is_session_locked_to_tier1(&self) -> bool {
        self.tracker.is_session_locked_to_tier1()
    }

    /// Records a device fault and updates `self.generation` when recreation is allowed.
    pub fn record_fault(&mut self, now_ms: u64, reason: DeviceFaultReason) -> FaultAction {
        let action = self.tracker.record_fault(now_ms, reason);
        self.generation = self.tracker.generation();
        action
    }

    /// Builds a feature-level-safe flip-model resize plan for a `(width, height)` surface.
    pub const fn sync_resize_plan(&self, width: u32, height: u32, in_sizemove: bool) -> ResizePlan {
        let limit = self.max_surface_dim();
        let clamped_w = if width == 0 { 1 } else if width > limit { limit } else { width };
        let clamped_h = if height == 0 { 1 } else if height > limit { limit } else { height };
        let solid = in_sizemove || self.is_session_locked_to_tier1();
        ResizePlan {
            width: clamped_w,
            height: clamped_h,
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alpha_mode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            scaling: DXGI_SCALING_STRETCH,
            swap_effect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            sync_present_and_commit: !solid,
            solid_during_sizemove: solid,
        }
    }
}

/// RAII frame guard enforcing the Direct2D invariant: `EndDraw` is NEVER invoked unless
/// `BeginDraw` succeeded, even on early returns or panics.
pub struct RenderFrameGuard<E: FnOnce()> {
    began: bool,
    end_draw: Option<E>,
}

impl<E: FnOnce()> RenderFrameGuard<E> {
    /// Runs `begin_draw`; only arms `end_draw` when `begin_draw` returns `Ok(())`.
    pub fn try_begin<Err>(begin_draw: impl FnOnce() -> Result<(), Err>, end_draw: E) -> Result<Self, Err> {
        begin_draw()?;
        Ok(Self { began: true, end_draw: Some(end_draw) })
    }

    /// Returns `true` while a matching `EndDraw` call is still pending.
    #[inline]
    pub const fn is_active(&self) -> bool {
        self.began && self.end_draw.is_some()
    }

    /// Finishes the frame explicitly, invoking `EndDraw` at most once.
    pub fn finish(mut self) {
        if self.began
            && let Some(end) = self.end_draw.take()
        {
            self.began = false;
            end();
        }
    }
}

impl<E: FnOnce()> Drop for RenderFrameGuard<E> {
    fn drop(&mut self) {
        if self.began
            && let Some(end) = self.end_draw.take()
        {
            self.began = false;
            end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::loader::{
        D3D_FEATURE_LEVEL_9_1, D3D_FEATURE_LEVEL_9_3, D3D_FEATURE_LEVEL_11_0,
    };

    #[test]
    fn fault_tracker_locks_permanently_on_third_fault_within_ten_seconds() {
        let mut t = DeviceFaultTracker::new();
        assert!(!t.is_session_locked_to_tier1());
        assert_eq!(
            t.record_fault(1_000, DeviceFaultReason::DeviceRemoved),
            FaultAction::Recreate { generation: 2 }
        );
        assert_eq!(
            t.record_fault(5_000, DeviceFaultReason::DeviceReset),
            FaultAction::Recreate { generation: 3 }
        );
        assert!(!t.is_session_locked_to_tier1());
        assert_eq!(
            t.record_fault(10_999, DeviceFaultReason::RecreateTarget),
            FaultAction::LockTier1Session
        );
        assert!(t.is_session_locked_to_tier1());
        // Remains locked even long after the 10 s window passes.
        assert_eq!(
            t.record_fault(999_999, DeviceFaultReason::CompositionDeviceInvalid),
            FaultAction::LockTier1Session
        );
        assert!(t.is_session_locked_to_tier1());
    }

    #[test]
    fn fault_tracker_allows_recreate_when_faults_are_spaced_beyond_ten_seconds() {
        let mut t = DeviceFaultTracker::new();
        assert_eq!(
            t.record_fault(1_000, DeviceFaultReason::DeviceRemoved),
            FaultAction::Recreate { generation: 2 }
        );
        assert_eq!(
            t.record_fault(11_001, DeviceFaultReason::DeviceReset),
            FaultAction::Recreate { generation: 3 }
        );
        assert_eq!(
            t.record_fault(21_002, DeviceFaultReason::RecreateTarget),
            FaultAction::Recreate { generation: 4 }
        );
        assert!(!t.is_session_locked_to_tier1());
    }

    #[test]
    fn resize_plan_clamps_to_feature_level_and_uses_flip_sequential_stretch() {
        let fl91 = GpuDeviceState::new(D3D_FEATURE_LEVEL_9_1);
        let p = fl91.sync_resize_plan(5000, 3000, false);
        assert_eq!((p.width, p.height), (2048, 2048));
        assert_eq!(p.format, DXGI_FORMAT_B8G8R8A8_UNORM);
        assert_eq!(p.alpha_mode, DXGI_ALPHA_MODE_PREMULTIPLIED);
        assert_eq!(p.scaling, DXGI_SCALING_STRETCH);
        assert_eq!(p.swap_effect, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL);
        assert!(p.sync_present_and_commit);
        assert!(!p.solid_during_sizemove);

        let fl93 = GpuDeviceState::new(D3D_FEATURE_LEVEL_9_3);
        let p93 = fl93.sync_resize_plan(6000, 0, true);
        assert_eq!((p93.width, p93.height), (4096, 1));
        assert!(!p93.sync_present_and_commit);
        assert!(p93.solid_during_sizemove);

        let fl11 = GpuDeviceState::new(D3D_FEATURE_LEVEL_11_0);
        assert_eq!(fl11.sync_resize_plan(7680, 4320, false).width, 7680);
    }

    #[test]
    fn surface_composition_distinguishes_dcomp_vs_hybrid_child_hwnds() {
        assert_eq!(SurfaceComposition::for_window(false), SurfaceComposition::DCompLayered);
        assert!(SurfaceComposition::DCompLayered.requires_no_redirection_bitmap());
        assert_eq!(SurfaceComposition::for_window(true), SurfaceComposition::HybridGdiClient);
        assert!(!SurfaceComposition::HybridGdiClient.requires_no_redirection_bitmap());
    }

    #[test]
    fn render_frame_guard_never_calls_end_draw_when_begin_draw_fails() {
        use std::cell::Cell;
        let ended = Cell::new(0u32);
        let failed = RenderFrameGuard::try_begin(|| Err("device lost"), || ended.set(ended.get() + 1));
        assert!(failed.is_err());
        assert_eq!(ended.get(), 0, "EndDraw must never be called after BeginDraw failure");

        {
            let guard = RenderFrameGuard::try_begin::<()>(|| Ok(()), || ended.set(ended.get() + 1)).unwrap();
            assert!(guard.is_active());
            guard.finish();
        }
        assert_eq!(ended.get(), 1, "explicit finish must invoke EndDraw exactly once");

        {
            let _guard = RenderFrameGuard::try_begin::<()>(|| Ok(()), || ended.set(ended.get() + 1)).unwrap();
        }
        assert_eq!(ended.get(), 2, "Drop must invoke EndDraw exactly once on scope exit");
    }
}
