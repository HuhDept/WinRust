//! Realistic mini-window interiors for the interactive desktop preview.
use super::*;

/// A 200 x 130 virtual canvas fitted cleanly inside a preview window body.
pub(crate) struct Pic<'a> {
    pub(crate) ui: &'a Ui,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) kx: f32,
    pub(crate) ky: f32,
}
impl Pic<'_> {
    pub(crate) unsafe fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: u32, a: u8) {
        self.round(x, y, w, h, 2.5, c, a);
    }
    pub(crate) unsafe fn round(&self, x: f32, y: f32, w: f32, h: f32, rad: f32, c: u32, a: u8) {
        let (l, t) = (self.x + x * self.kx, self.y + y * self.ky);
        let r = rad * self.kx.min(self.ky);
        self.ui.shape([l, t, l + w * self.kx, t + h * self.ky], r, argb(c, a));
    }
    pub(crate) unsafe fn poly(&self, pts: &[(f32, f32)], c: u32, a: u8) {
        self.ui.polygon(&self.map(pts), argb(c, a));
    }
    pub(crate) unsafe fn line(&self, pts: &[(f32, f32)], w: f32, c: u32) {
        self.ui.polyline(&self.map(pts), w * self.kx.min(self.ky), argb(c, 255));
    }
    pub(crate) fn map(&self, pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
        pts.iter().map(|&(x, y)| (self.x + x * self.kx, self.y + y * self.ky)).collect()
    }
}

pub(crate) unsafe fn art(ui: &Ui, plugin: &Plugin, b: Box4, on: bool) {
    let name = plugin.name;
    let p = Pic {
        ui,
        x: b[0],
        y: b[1],
        kx: (b[2] - b[0]) / 200.0,
        ky: (b[3] - b[1]) / 130.0,
    };
    let c = if on { tile_color(name) } else { GREY };
    let (surf, bar, txt, dim) = if on {
        (rgb(28, 30, 35), rgb(40, 42, 49), rgb(210, 214, 224), rgb(118, 124, 138))
    } else {
        (rgb(36, 42, 54), rgb(48, 56, 70), rgb(168, 178, 194), rgb(104, 114, 130))
    };

    match name {
        "rust-explorer" => {
            // Address toolbar
            p.round(4.0, 2.0, 192.0, 18.0, 4.0, bar, 235);
            for (k, x) in [10.0, 22.0, 34.0].into_iter().enumerate() {
                p.round(x, 7.0, 8.0, 8.0, 2.0, if k == 0 { txt } else { dim }, 150);
            }
            p.round(48.0, 5.0, 102.0, 12.0, 3.0, surf, 240);
            p.rect(54.0, 9.0, 56.0, 4.0, txt, 170);
            p.round(154.0, 5.0, 38.0, 12.0, 3.0, surf, 240);
            p.rect(160.0, 9.0, 20.0, 4.0, dim, 140);
            // Left navigation sidebar
            p.round(4.0, 24.0, 50.0, 102.0, 4.0, surf, 220);
            p.round(8.0, 29.0, 42.0, 13.0, 3.0, if on { ACCENT } else { bar }, if on { 72 } else { 200 });
            for (k, y) in [33.0, 49.0, 64.0, 79.0, 94.0].into_iter().enumerate() {
                p.rect(12.0, y, 6.0, 5.0, if k == 0 { c } else { dim }, 220);
                p.rect(22.0, y + 1.0, if k % 2 == 0 { 22.0 } else { 18.0 }, 3.5, if k == 0 { txt } else { dim }, 180);
            }
            // Main folder grid
            let folder_top = if on { rgb(242, 186, 68) } else { rgb(118, 128, 144) };
            let folder_body = if on { rgb(214, 152, 38) } else { rgb(94, 104, 120) };
            for col in 0..3 {
                for row in 0..2 {
                    let fx = 62.0 + (col as f32) * 44.0;
                    let fy = 30.0 + (row as f32) * 48.0;
                    p.round(fx, fy, 38.0, 42.0, 4.0, bar, 165);
                    p.round(fx + 6.0, fy + 6.0, 12.0, 5.0, 1.5, folder_top, 255);
                    p.round(fx + 6.0, fy + 9.0, 26.0, 17.0, 2.5, folder_body, 255);
                    p.rect(fx + 8.0, fy + 31.0, 22.0, 3.5, txt, 165);
                }
            }
        }
        "rtaskmgr-win32" => {
            // Top KPI pills (CPU / MEM / GPU)
            for (k, (x, w, col)) in [
                (4.0, 60.0, c),
                (69.0, 60.0, if on { rgb(82, 168, 255) } else { dim }),
                (134.0, 62.0, if on { rgb(186, 122, 255) } else { dim }),
            ]
            .into_iter()
            .enumerate()
            {
                p.round(x, 2.0, w, 24.0, 4.0, bar, 230);
                p.rect(x + 6.0, 7.0, 18.0, 4.0, dim, 190);
                p.rect(x + 6.0, 15.0, if k == 0 { 32.0 } else { 26.0 }, 5.0, col, 240);
            }
            // Performance area chart
            p.round(4.0, 30.0, 192.0, 54.0, 4.0, surf, 235);
            for gy in [43.0, 56.0, 69.0] {
                p.rect(8.0, gy, 184.0, 1.0, dim, 55);
            }
            let g = [
                (8.0, 72.0), (28.0, 62.0), (48.0, 66.0), (68.0, 44.0), (90.0, 54.0),
                (112.0, 38.0), (134.0, 50.0), (156.0, 42.0), (174.0, 52.0), (192.0, 46.0),
            ];
            p.poly(&[&g[..], &[(192.0, 82.0), (8.0, 82.0)]].concat(), c, 75);
            p.line(&g, 2.2, c);
            // Process list rows
            for (k, y) in [89.0, 102.0, 115.0].into_iter().enumerate() {
                p.round(4.0, y, 192.0, 10.5, 2.5, bar, if k == 0 { 220 } else { 150 });
                p.rect(10.0, y + 3.0, 58.0 - (k as f32) * 8.0, 4.0, txt, 185);
                p.rect(118.0, y + 3.0, 36.0 - (k as f32) * 7.0, 4.0, c, 200);
                p.rect(164.0, y + 3.0, 24.0, 4.0, dim, 160);
            }
        }
        "rust-search" => {
            // Spotlight / command palette input bar
            p.round(6.0, 4.0, 188.0, 26.0, 6.0, if on { rgb(34, 38, 46) } else { bar }, 250);
            p.round(6.0, 4.0, 3.0, 26.0, 1.5, if on { ACCENT } else { dim }, 240);
            p.round(16.0, 11.0, 11.0, 11.0, 5.5, c, 245);
            p.round(18.5, 13.5, 6.0, 6.0, 3.0, surf, 255);
            p.rect(34.0, 14.0, 96.0, 5.5, txt, 225);
            p.round(154.0, 10.0, 32.0, 13.0, 3.5, surf, 230);
            p.rect(160.0, 15.0, 20.0, 3.5, dim, 175);
            // Instant result list
            for (k, (y, tw, pw)) in [(37.0, 92.0, 64.0), (60.0, 78.0, 52.0), (83.0, 86.0, 58.0), (106.0, 70.0, 48.0)]
                .into_iter()
                .enumerate()
            {
                let row_c = if k == 0 { if on { ACCENT } else { bar } } else { surf };
                let row_a = if k == 0 { if on { 64 } else { 220 } } else { 195 };
                p.round(6.0, y, 188.0, 19.0, 4.0, row_c, row_a);
                p.round(12.0, y + 4.0, 11.0, 11.0, 3.0, if k == 0 { c } else { dim }, 220);
                p.rect(29.0, y + 4.5, tw, 4.0, txt, if k == 0 { 235 } else { 185 });
                p.rect(29.0, y + 11.5, pw, 3.0, dim, 155);
            }
        }
        "rust-explorer-app" => {
            // Browser-style tab bar + path bar
            p.round(4.0, 2.0, 64.0, 15.0, 3.5, bar, 245);
            p.rect(12.0, 7.5, 36.0, 4.0, txt, 200);
            p.round(72.0, 2.0, 56.0, 15.0, 3.5, surf, 190);
            p.rect(80.0, 7.5, 28.0, 4.0, dim, 150);
            p.round(4.0, 21.0, 192.0, 15.0, 3.5, bar, 230);
            p.rect(12.0, 26.5, 92.0, 4.0, txt, 165);
            // Detail rows
            for (k, y) in [43.0, 64.0, 85.0, 106.0].into_iter().enumerate() {
                p.round(4.0, y, 192.0, 17.0, 3.5, if k == 0 { bar } else { surf }, if k == 0 { 225 } else { 185 });
                p.round(10.0, y + 4.0, 11.0, 9.0, 2.0, if k < 2 { c } else { dim }, 235);
                p.rect(27.0, y + 6.5, 76.0 - (k as f32) * 8.0, 4.0, txt, 200);
                p.rect(128.0, y + 6.5, 28.0, 4.0, dim, 155);
                p.rect(164.0, y + 6.5, 24.0, 4.0, dim, 140);
            }
        }
        _ => ui.text_in(plugin.glyph, b, 40.0, 400, c, DT_CENTER | DT_VCENTER | DT_SINGLELINE, winrust_common::style::icon_face()),
    }
}

/// Minimal Windows desktop shortcut icons along the left edge of the preview wallpaper.
pub(crate) unsafe fn desktop_icons(ui: &Ui) {
    let icons = winrust_common::style::icon_face();
    for (k, (glyph, name)) in [("\u{E7F4}", "This PC"), ("\u{E74D}", "Recycle"), ("\u{E8B7}", "Files")].into_iter().enumerate() {
        let y = 66.0 + (k as f32) * 58.0;
        ui.shape([42.0, y, 74.0, y + 30.0], 6.0, argb(rgb(18, 22, 32), 95));
        ui.text_in(glyph, [42.0, y, 74.0, y + 30.0], 15.0, 400, rgb(228, 236, 248), DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
        ui.text(name, [33.0, y + 32.0, 85.0, y + 47.0], 9.5, 500, rgb(12, 16, 24), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        ui.text(name, [32.0, y + 31.0, 84.0, y + 46.0], 9.5, 500, rgb(232, 238, 246), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
}
