use super::*;

/// RustShelf icon, cell width and cell height in DIP.
pub(crate) fn fence_metrics(scale: u32) -> (i32, i32, i32) {
    match scale {
        75 => (28, 66, 74),
        85 => (34, 74, 84),
        125 => (52, 96, 108),
        _ => (42, 82, 94),
    }
}

pub(crate) fn columns(w: i32, cw: i32) -> i32 { ((w - 2 * sc(PAD)) / cw).max(1) }

pub(crate) fn icon_slot(i: usize, w: i32, scale: u32) -> (i32, i32, i32, i32) {
    let (_, cw, ch) = fence_metrics(scale);
    let (cw, ch) = (sc(cw).max(1), sc(ch).max(1));
    let cols = columns(w, cw);
    ((i as i32 % cols) * cw + sc(PAD), (i as i32 / cols) * ch + sc(PAD) + title_h(), cw, ch)
}

impl Sheet {
    pub(super) fn row_size(&self, w: i32) -> (usize, i32) {
        if self.view == View::List { return (1, sc(ROW).max(1)); }
        let (_, _, cw, ch) = icon_slot(0, w, self.scale);
        (columns(w, cw) as usize, ch)
    }

    pub(crate) fn first_item(&self, w: i32) -> usize { self.first_row * self.row_size(w).0 }

    pub(crate) fn clamp_scroll(&mut self, w: i32, h: i32) {
        let (cols, ch) = self.row_size(w);
        let visible = ((h - title_h() - sc(PAD)) / ch).max(1) as usize;
        self.first_row = self.first_row.min(self.items.len().div_ceil(cols).saturating_sub(visible));
    }
}

pub(crate) fn scroll_fence(h: HWND, i: usize, delta: i16) {
    if delta == 0 { return; }
    let Ok(mut fences) = FENCES.lock() else { return };
    let Some(f) = fences.get_mut(i) else { return };
    let Some(sh) = f.sheets.get_mut(f.active) else { return };
    let old = sh.first_row;
    sh.first_row = if delta > 0 { old.saturating_sub(1) } else { old + 1 };
    sh.clamp_scroll(f.w, f.h);
    if sh.first_row != old { unsafe { InvalidateRect(h, ptr::null(), 0); } }
}
