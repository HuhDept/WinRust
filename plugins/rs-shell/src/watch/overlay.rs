//! Steady-state handle set for `overlay.rs::overlay_watch()`.

use super::{
    ProcHandle, RegWatch, StopEvent, open_pid,
    plan::{OverlayWaitInput, TargetState, WaitOutcome, overlay_wait_ms},
    sync_window_handle, wait_handles,
};

/// Which supervised process handle signaled during `OverlayWatch::wait`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OverlayWake {
    pub(crate) bar_exited: bool,
    pub(crate) desk_exited: bool,
    pub(crate) rt_exited: bool,
}

/// Holds the RAII handles watched by steady-state `overlay_watch()`.
pub(crate) struct OverlayWatch {
    stop: Option<StopEvent>,
    reg: Option<RegWatch>,
    bar: Option<ProcHandle>,
    desk: Option<ProcHandle>,
    rt: Option<ProcHandle>,
}

impl OverlayWatch {
    pub(crate) fn new() -> Self {
        Self { stop: StopEvent::new(), reg: RegWatch::open_night_light(), bar: None, desk: None, rt: None }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn wait(
        &mut self,
        want_bar: bool,
        want_desk: bool,
        want_rt: bool,
        stray_explorer_watch: bool,
        explorer_lent: bool,
        native_retry_ms: Option<u32>,
        desk_rest_ms: Option<u32>,
        bar_misses: u32,
        desk_misses: u32,
    ) -> OverlayWake {
        let bar_state = if want_bar {
            Some(sync_window_handle(&mut self.bar, crate::shell::bar_hwnd()))
        } else {
            self.bar = None;
            None
        };
        let desk_state = if want_desk {
            Some(sync_window_handle(&mut self.desk, crate::overlay_boot::desktop_window()))
        } else {
            self.desk = None;
            None
        };
        let rt_state = if want_rt {
            Some(sync_runtime_handle(&mut self.rt))
        } else {
            self.rt = None;
            None
        };
        if self.reg.is_none() {
            self.reg = RegWatch::open_night_light();
        }
        let mut extra = Vec::with_capacity(4);
        let bar_idx = self.bar.as_ref().map(|h| { extra.push(h.raw()); extra.len() });
        let desk_idx = self.desk.as_ref().map(|h| { extra.push(h.raw()); extra.len() });
        let rt_idx = self.rt.as_ref().map(|h| { extra.push(h.raw()); extra.len() });
        let reg_idx = self.reg.as_ref().map(|r| { extra.push(r.raw()); extra.len() });

        let timeout_ms = overlay_wait_ms(&OverlayWaitInput {
            bar: bar_state,
            desktop: desk_state,
            runtime: rt_state,
            stray_explorer_watch,
            explorer_lent,
            native_retry_ms,
            desk_rest_ms,
            night_light_ms: crate::schedule::ms_until_next_change(),
            bar_misses,
            desk_misses,
        });
        let mut wake = OverlayWake::default();
        if let WaitOutcome::Signaled(idx) = wait_handles(self.stop.as_ref(), &extra, timeout_ms) {
            if Some(idx) == bar_idx { self.bar = None; wake.bar_exited = true; }
            if Some(idx) == desk_idx { self.desk = None; wake.desk_exited = true; }
            if Some(idx) == rt_idx { self.rt = None; wake.rt_exited = true; }
            if Some(idx) == reg_idx && !self.reg.as_ref().is_some_and(RegWatch::arm) {
                self.reg = RegWatch::open_night_light();
            }
        }
        wake
    }
}

fn sync_runtime_handle(slot: &mut Option<ProcHandle>) -> TargetState {
    if slot.is_some() {
        return TargetState::Handle;
    }
    let Some(pid) = winrust_common::proc::pids("ShellAppRuntime.exe").into_iter().find(|&p| crate::autostart::same_session(p)) else {
        return TargetState::Missing;
    };
    *slot = open_pid(pid);
    if slot.is_some() { TargetState::Handle } else { TargetState::Fallback }
}
