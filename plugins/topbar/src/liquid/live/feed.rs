//! The screen as Windows hands it to the graphics card (Desktop Duplication): it wakes us only when something changed, and
//! says where. Our own glass is not in it (see `veil`), so glass that is shown never brings itself about.

use super::super::capture::Area;
use std::collections::HashMap;
use windows::Win32::Graphics::{Direct3D11::*, Dxgi::{Common::*, *}};
use windows::Win32::Foundation::RECT;
use windows::core::Interface;

pub(super) struct Feed {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    pub(super) at: Area, // the monitor
    held: bool,
    staging: HashMap<isize, (i32, i32, ID3D11Texture2D)>,
    meta: Vec<u8>,
}

/// What a look at the feed brought.
pub(super) enum Seen {
    Nothing,
    Lost,
    New(ID3D11Texture2D, Vec<Area>),
}

impl Feed {
    /// The feed of the monitor `r` is on.
    pub(super) unsafe fn open(r: Area) -> Option<Feed> {
        let (adapter, output, m) = crate::rec::output_of((r.left, r.top, r.right, r.bottom))?;
        let (device, ctx) = crate::rec::create_device(&adapter)?;
        let dup = output.DuplicateOutput(&device).ok()?;
        Some(Feed { device, ctx, dup, at: Area { left: m.left, top: m.top, right: m.right, bottom: m.bottom }, held: false, staging: HashMap::new(), meta: Vec::new() })
    }

    /// The part of `r` on this monitor: glass at its edge looks a little past it. None: it is on another one.
    pub(super) fn part(&self, r: Area) -> Option<Area> { part(self.at, r) }

    /// Waits up to `ms` for a new picture. `New` is held until `done`.
    pub(super) unsafe fn next(&mut self, ms: u32) -> Seen {
        let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        if let Err(e) = self.dup.AcquireNextFrame(ms, &mut info, &mut res) {
            return if e.code() == DXGI_ERROR_WAIT_TIMEOUT { Seen::Nothing } else { Seen::Lost };
        }
        self.held = true;
        let tex = res.filter(|_| info.LastPresentTime != 0).and_then(|r: IDXGIResource| r.cast::<ID3D11Texture2D>().ok());
        let Some(tex) = tex else {
            return if self.done() { Seen::Nothing } else { Seen::Lost }; // only the pointer moved
        };
        let areas = self.changed(info.TotalMetadataBufferSize as usize);
        Seen::New(tex, areas)
    }

    /// Where the picture changed. All of it when Windows does not say.
    unsafe fn changed(&mut self, bytes: usize) -> Vec<Area> {
        let whole = vec![self.at];
        if bytes == 0 {
            return whole;
        }
        self.meta.resize(bytes, 0);
        let mut out = Vec::new();
        let mut add = |r: RECT| out.push(Area { left: r.left + self.at.left, top: r.top + self.at.top, right: r.right + self.at.left, bottom: r.bottom + self.at.top });
        let (len, p, mut n) = (bytes as u32, self.meta.as_mut_ptr(), 0u32);
        if self.dup.GetFrameMoveRects(len, p as *mut DXGI_OUTDUPL_MOVE_RECT, &mut n).is_err() {
            return whole;
        }
        (0..n as usize / size_of::<DXGI_OUTDUPL_MOVE_RECT>()).for_each(|i| add((p as *const DXGI_OUTDUPL_MOVE_RECT).add(i).read_unaligned().DestinationRect));
        if self.dup.GetFrameDirtyRects(len, p as *mut RECT, &mut n).is_err() {
            return whole;
        }
        (0..n as usize / size_of::<RECT>()).for_each(|i| add((p as *const RECT).add(i).read_unaligned()));
        out
    }

    /// Lets the picture go. False: the feed is lost.
    pub(super) unsafe fn done(&mut self) -> bool {
        !std::mem::take(&mut self.held) || self.dup.ReleaseFrame().is_ok()
    }

    /// Has the part `r` of the picture copied, for `read`.
    pub(super) unsafe fn copy(&mut self, id: isize, tex: &ID3D11Texture2D, r: Area) -> bool {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if self.staging.get(&id).is_none_or(|s| (s.0, s.1) != (w, h)) {
            let d = D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0 };
            let mut t = None;
            if self.device.CreateTexture2D(&d, None, Some(&mut t)).is_err() { return false; }
            let Some(t) = t else { return false };
            self.staging.insert(id, (w, h, t));
        }
        let (x, y) = ((r.left - self.at.left) as u32, (r.top - self.at.top) as u32);
        let from = D3D11_BOX { left: x, top: y, front: 0, right: x + w as u32, bottom: y + h as u32, back: 1 };
        self.ctx.CopySubresourceRegion(&self.staging[&id].2, 0, 0, 0, 0, tex, 0, Some(&from));
        true
    }

    /// Hands the copies to the card.
    pub(super) unsafe fn flush(&self) {
        self.ctx.Flush();
    }

    /// Puts the copy made for `id` into `px`. Whether it differs from what was there.
    pub(super) unsafe fn read(&mut self, id: isize, px: &mut Vec<u32>) -> Option<bool> {
        let (w, h, t) = self.staging.get(&id)?;
        let (w, n) = (*w as usize, (*w * *h) as usize);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        // asked again and again with a rest in between: the driver waits by spinning
        let mut tries = 0;
        while let Err(e) = self.ctx.Map(t, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut m)) {
            tries += 1;
            if e.code() != DXGI_ERROR_WAS_STILL_DRAWING || tries > 200 { return None; }
            std::thread::sleep(std::time::Duration::from_micros(500));
        }
        let mut new = px.len() != n;
        px.resize(n, 0);
        for (y, row) in px.chunks_exact_mut(w).enumerate() {
            let from = std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize) as *const u32, w);
            if *row != *from {
                row.copy_from_slice(from);
                new = true;
            }
        }
        self.ctx.Unmap(t, 0);
        Some(new)
    }

    pub(super) fn forget(&mut self, stays: impl Fn(isize) -> bool) {
        self.staging.retain(|id, _| stays(*id));
    }
}

pub(super) fn part(at: Area, r: Area) -> Option<Area> {
    let mid = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    let p = Area { left: r.left.max(at.left), top: r.top.max(at.top), right: r.right.min(at.right), bottom: r.bottom.min(at.bottom) };
    ((p.left..p.right).contains(&mid.0) && (p.top..p.bottom).contains(&mid.1)).then_some(p)
}

/// Whether one of `areas` reaches into `r`.
pub(super) fn touches(areas: &[Area], r: Area) -> bool {
    areas.iter().any(|a| a.left < r.right && a.right > r.left && a.top < r.bottom && a.bottom > r.top)
}
