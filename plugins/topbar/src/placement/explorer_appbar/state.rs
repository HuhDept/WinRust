//! Pure slot tracking, wire packing, geometry clamping, and busy-backoff rules for direct
//! Explorer AppBar IPC (`placement/explorer_appbar.rs`).

use super::*;

pub(crate) const APPBAR_DATA_V2_SIZE: u32 = 0x28;
pub(crate) const TIMEOUT_MS: u32 = 300;
pub(crate) const STATE_TIMEOUT_MS: u32 = 150;
pub(crate) const BUSY_COOLDOWN_MS: u64 = 2_000;
pub(crate) const FALLBACK_AFTER_TIMEOUTS: u32 = 3;

/// Timeout for direct `ABM_GETSTATE` / `ABM_SETSTATE` IPC. `ABM_SETSTATE` writes `StuckRects3`
/// and broadcasts `SPI_SETWORKAREA` synchronously, and forced startup/restore reads must not
/// prematurely fail, so both use the full 300 ms budget; only periodic `ABM_GETSTATE` polls use 150 ms.
pub(crate) fn taskbar_state_timeout_ms(is_set: bool, force: bool) -> u32 {
    if is_set || force { TIMEOUT_MS } else { STATE_TIMEOUT_MS }
}

/// Result of attempting to synchronize a bar strip directly with Explorer's `Shell_TrayWnd`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncResult {
    /// Explorer accepted `ABM_SETPOS` (or cached position was already intact) with this applied bar rect.
    Applied([i32; 4]),
    /// Explorer's `Shell_TrayWnd` is absent (e.g. `rs-shell`); caller should apply `SPI_SETWORKAREA`.
    NoExplorer,
    /// Explorer timed out transiently or is in busy cooldown. Registration is preserved without
    /// sending `ABM_REMOVE`, and the caller skips `SPI_SETWORKAREA` to avoid fighting Explorer.
    TimedOut,
    /// Explorer stayed unresponsive across `FALLBACK_AFTER_TIMEOUTS` consecutive cooldown cycles.
    /// Registration is still preserved (no `ABM_REMOVE`), and the caller may apply non-destructive
    /// `SPI_SETWORKAREA` fallback until Explorer responds again.
    HungFallback,
    /// Explorer explicitly rejected registration/positioning (or shared memory alloc failed).
    Rejected,
}

impl SyncResult {
    /// True when the caller should skip raw `SPI_SETWORKAREA` (Explorer accepted it or had only a transient stall).
    pub(crate) fn skips_spi(self) -> bool {
        matches!(self, Self::Applied(_) | Self::TimedOut)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BarSlot {
    pub(super) hwnd: isize,
    pub(super) mon: [i32; 4],
    pub(super) last_pos: Option<(u32, [i32; 4])>,
}

#[derive(Default)]
pub(super) struct Slots {
    pub(super) tray: isize,
    pub(super) bars: Vec<BarSlot>,
    pub(super) busy_until: u64,
    pub(super) consecutive_timeouts: u32,
}

impl Slots {
    pub(super) fn sync_tray(&mut self, tray: isize) {
        if self.tray != tray {
            self.tray = tray;
            self.bars.clear();
            self.busy_until = 0;
            self.consecutive_timeouts = 0;
        }
    }

    pub(super) fn is_busy(&self, now: u64) -> bool {
        now < self.busy_until
    }

    pub(super) fn note_timeout(&mut self, now: u64) {
        self.busy_until = now.saturating_add(BUSY_COOLDOWN_MS);
        self.consecutive_timeouts = self.consecutive_timeouts.saturating_add(1);
    }

    pub(super) fn note_responsive(&mut self) {
        self.busy_until = 0;
        self.consecutive_timeouts = 0;
    }

    pub(super) fn allows_spi_fallback(&self) -> bool {
        self.consecutive_timeouts >= FALLBACK_AFTER_TIMEOUTS
    }

    pub(super) fn timeout_result(&self) -> SyncResult {
        if self.allows_spi_fallback() { SyncResult::HungFallback } else { SyncResult::TimedOut }
    }

    pub(super) fn has(&self, hwnd: isize) -> bool {
        self.bars.iter().any(|b| b.hwnd == hwnd)
    }

    pub(super) fn insert(&mut self, hwnd: isize, mon: [i32; 4]) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) {
            slot.mon = mon;
        } else {
            self.bars.push(BarSlot { hwnd, mon, last_pos: None });
        }
    }

    pub(super) fn last_pos(&self, hwnd: isize) -> Option<(u32, [i32; 4])> {
        self.bars.iter().find(|b| b.hwnd == hwnd).and_then(|b| b.last_pos)
    }

    pub(super) fn set_pos(&mut self, hwnd: isize, mon: [i32; 4], pos: (u32, [i32; 4])) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) {
            slot.mon = mon;
            slot.last_pos = Some(pos);
        }
    }

    pub(super) fn invalidate_pos(&mut self, hwnd: isize) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) {
            slot.last_pos = None;
        }
    }

    pub(super) fn remove(&mut self, hwnd: isize) -> bool {
        let before = self.bars.len();
        self.bars.retain(|b| b.hwnd != hwnd);
        self.bars.len() != before
    }

    pub(super) fn tracks_hwnd(&self, hwnd: isize) -> bool {
        self.bars.iter().any(|b| b.hwnd == hwnd)
    }

    pub(super) fn tracks_monitor(&self, mon: [i32; 4]) -> bool {
        self.bars.iter().any(|b| b.mon == mon)
    }

    #[cfg(test)]
    pub(super) fn manages_hwnd(&self, hwnd: isize) -> bool {
        self.bars.iter().any(|b| b.hwnd == hwnd && b.last_pos.is_some())
    }

    #[cfg(test)]
    pub(super) fn manages_monitor(&self, mon: [i32; 4]) -> bool {
        self.bars.iter().any(|b| b.mon == mon && b.last_pos.is_some())
    }
}

pub(crate) fn edge_code(edge: workarea::Edge) -> u32 {
    match edge {
        workarea::Edge::Left => ABE_LEFT,
        workarea::Edge::Top => ABE_TOP,
        workarea::Edge::Right => ABE_RIGHT,
        workarea::Edge::Bottom => ABE_BOTTOM,
    }
}

/// Work area on `mon` excluding the applied AppBar strip `rc` on `edge`.
pub(crate) fn work_excluding_bar([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, rc: [i32; 4]) -> [i32; 4] {
    match edge {
        workarea::Edge::Left => [rc[2], my, mr, mb],
        workarea::Edge::Right => [mx, my, rc[0], mb],
        workarea::Edge::Top => [mx, rc[3], mr, mb],
        workarea::Edge::Bottom => [mx, my, mr, rc[1]],
    }
}

/// True when `cur_work` still respects every edge that `own_work` carved out of `mon`
/// (third-party AppBars may shrink `cur_work` further without counting as drift).
pub(crate) fn strip_intact(mon: [i32; 4], own_work: [i32; 4], cur_work: [i32; 4]) -> bool {
    (own_work[0] <= mon[0] || cur_work[0] >= own_work[0])
        && (own_work[1] <= mon[1] || cur_work[1] >= own_work[1])
        && (own_work[2] >= mon[2] || cur_work[2] <= own_work[2])
        && (own_work[3] >= mon[3] || cur_work[3] <= own_work[3])
}

/// Initial requested AppBar strip rectangle on `mon` for `edge` and thickness `strip`.
pub(crate) fn edge_rect([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, strip: i32) -> [i32; 4] {
    let s = strip.max(0);
    match edge {
        workarea::Edge::Left => [mx, my, (mx + s).min(mr), mb],
        workarea::Edge::Right => [(mr - s).max(mx), my, mr, mb],
        workarea::Edge::Top => [mx, my, mr, (my + s).min(mb)],
        workarea::Edge::Bottom => [mx, (mb - s).max(my), mr, mb],
    }
}

/// Applies `sane_edge` clamping to Explorer's `ABM_QUERYPOS` reply and restores exact `strip` thickness.
pub(crate) fn clamp_queried_rect([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, strip: i32, q: [i32; 4]) -> [i32; 4] {
    let (cx, cy, s) = ((mr - mx).max(0), (mb - my).max(0), strip.max(0));
    match edge {
        workarea::Edge::Left => { let l = mx + sane_edge(q[0] - mx, cx); [l, my, (l + s).min(mr), mb] }
        workarea::Edge::Right => { let r = mr - sane_edge(mr - q[2], cx); [(r - s).max(mx), my, r, mb] }
        workarea::Edge::Top => { let t = my + sane_edge(q[1] - my, cy); [mx, t, mr, (t + s).min(mb)] }
        workarea::Edge::Bottom => { let b = mb - sane_edge(mb - q[3], cy); [mx, (b - s).max(my), mr, b] }
    }
}

/// Packs `APPBARMSGDATAV2` with an explicit `lparam` in native pointer-width layout (0x40 bytes on 64-bit, 0x38 on 32-bit).
pub(crate) fn pack_appbar_msg_full(hwnd: u32, callback: u32, edge: u32, rc: [i32; 4], lparam: i64, message: u32, shared: usize, pid: u32) -> Vec<u8> {
    let mut d = vec![0u8; if size_of::<usize>() >= 8 { 0x40 } else { 0x38 }];
    d[0x00..0x04].copy_from_slice(&APPBAR_DATA_V2_SIZE.to_le_bytes());
    d[0x04..0x08].copy_from_slice(&hwnd.to_le_bytes());
    d[0x08..0x0C].copy_from_slice(&callback.to_le_bytes());
    d[0x0C..0x10].copy_from_slice(&edge.to_le_bytes());
    for (i, v) in rc.into_iter().enumerate() { d[0x10 + i * 4..0x14 + i * 4].copy_from_slice(&v.to_le_bytes()); }
    d[0x20..0x28].copy_from_slice(&lparam.to_le_bytes());
    d[0x28..0x2C].copy_from_slice(&message.to_le_bytes());
    if size_of::<usize>() >= 8 {
        d[0x30..0x38].copy_from_slice(&(shared as u64).to_le_bytes());
        d[0x38..0x3C].copy_from_slice(&pid.to_le_bytes());
    } else {
        d[0x2C..0x30].copy_from_slice(&(shared as u32).to_le_bytes());
        d[0x30..0x34].copy_from_slice(&pid.to_le_bytes());
    }
    d
}

/// Packs `APPBARMSGDATAV2` with `lparam = 0`.
pub(crate) fn pack_appbar_msg(hwnd: u32, callback: u32, edge: u32, rc: [i32; 4], message: u32, shared: usize, pid: u32) -> Vec<u8> {
    pack_appbar_msg_full(hwnd, callback, edge, rc, 0, message, shared, pid)
}
