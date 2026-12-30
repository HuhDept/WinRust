//! Pure deterministic 2D tile packer for Metro Live Tiles (host-testable, no Win32).
//! All sizes in DIPs: 1 cell = 70 DIP, 10 DIP gap between cells.

/// Live Tile size in sub-cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TileSize {
    #[default]
    Small,   // 1x1 = 70x70
    Medium,  // 2x2 = 150x150
    Wide,    // 4x2 = 310x150
    Large,   // 4x4 = 310x310
}

impl TileSize {
    /// Next size in the resize cycle (Small -> Medium -> Wide -> Large -> Small).
    pub const fn next_size(self) -> Self {
        match self {
            TileSize::Small => TileSize::Medium,
            TileSize::Medium => TileSize::Wide,
            TileSize::Wide => TileSize::Large,
            TileSize::Large => TileSize::Small,
        }
    }

    pub const fn cells(self) -> (u8, u8) {
        match self {
            TileSize::Small => (1, 1),
            TileSize::Medium => (2, 2),
            TileSize::Wide => (4, 2),
            TileSize::Large => (4, 4),
        }
    }

    /// Size in DIPs: cells * 70 + (cells - 1) * 10.
    pub fn dip_size(self) -> (i32, i32) {
        const CELL: i32 = 70;
        const GAP: i32 = 10;
        let (cw, ch) = self.cells();
        let w = cw as i32 * CELL + (cw as i32 - 1) * GAP;
        let h = ch as i32 * CELL + (ch as i32 - 1) * GAP;
        (w, h)
    }
}

/// Flow axis for grid placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FlowAxis {
    #[default]
    HorizontalGroups, // Win8/8.1 Metro: fill rows
    VerticalColumns,  // Win10: fill columns
}

/// One tile to be placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileItem {
    pub id: String,
    pub label: String,
    pub size: TileSize,
    pub group: u16,
    pub accent_rgb: u32,
}

/// One placed tile, content-relative coordinates in DIPs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedTile {
    pub index: usize,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub size: TileSize,
}

/// Deterministic 2D packer without overlaps. Returns placed tiles + (content_w, content_h) in DIPs.
pub fn pack_tiles(items: &[TileItem], axis: FlowAxis, max_cross_cells: u16) -> (Vec<PlacedTile>, i32, i32) {
    const CELL: i32 = 70;
    const GAP: i32 = 10;
    let mut placed: Vec<PlacedTile> = Vec::with_capacity(items.len());
    if items.is_empty() {
        return (placed, 0, 0);
    }
    let max_cross = max_cross_cells.max(1) as i32;
    let max_cross_dip = max_cross * CELL + (max_cross - 1) * GAP;

    match axis {
        FlowAxis::HorizontalGroups => {
            let mut cx = 0i32;
            let mut cy = 0i32;
            let mut row_h = 0i32;
            for (i, it) in items.iter().enumerate() {
                let (w, h) = it.size.dip_size();
                if cx > 0 && cx + w > max_cross_dip {
                    cy += row_h + GAP;
                    cx = 0;
                    row_h = 0;
                }
                placed.push(PlacedTile { index: i, x: cx, y: cy, w, h, size: it.size });
                cx += w + GAP;
                row_h = row_h.max(h);
            }
        }
        FlowAxis::VerticalColumns => {
            let mut cx = 0i32;
            let mut cy = 0i32;
            let mut col_w = 0i32;
            for (i, it) in items.iter().enumerate() {
                let (w, h) = it.size.dip_size();
                if cy > 0 && cy + h > max_cross_dip {
                    cx += col_w + GAP;
                    cy = 0;
                    col_w = 0;
                }
                placed.push(PlacedTile { index: i, x: cx, y: cy, w, h, size: it.size });
                cy += h + GAP;
                col_w = col_w.max(w);
            }
        }
    }

    let content_w = placed.iter().map(|t| t.x + t.w).max().unwrap_or(0);
    let content_h = placed.iter().map(|t| t.y + t.h).max().unwrap_or(0);
    (placed, content_w, content_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(i: usize, size: TileSize) -> TileItem {
        TileItem { id: i.to_string(), label: format!("t{i}"), size, group: 0, accent_rgb: 0 }
    }

    fn no_overlap(placed: &[PlacedTile]) -> bool {
        for (a, b) in placed.iter().zip(placed.iter().skip(1)) {
            let ax1 = a.x; let ax2 = a.x + a.w;
            let ay1 = a.y; let ay2 = a.y + a.h;
            let bx1 = b.x; let bx2 = b.x + b.w;
            let by1 = b.y; let by2 = b.y + b.h;
            if ax1 < bx2 && ax2 > bx1 && ay1 < by2 && ay2 > by1 {
                return false;
            }
        }
        true
    }

    #[test]
    fn dip_sizes_match_spec() {
        assert_eq!(TileSize::Small.dip_size(), (70, 70));
        assert_eq!(TileSize::Medium.dip_size(), (150, 150));
        assert_eq!(TileSize::Wide.dip_size(), (310, 150));
        assert_eq!(TileSize::Large.dip_size(), (310, 310));
    }

    #[test]
    fn pack_horizontal_groups_no_overlap_all_sizes() {
        let items: Vec<TileItem> = (0..8)
            .map(|i| match i % 4 {
                0 => item(i, TileSize::Small),
                1 => item(i, TileSize::Medium),
                2 => item(i, TileSize::Wide),
                _ => item(i, TileSize::Large),
            })
            .collect();
        let (placed, cw, ch) = pack_tiles(&items, FlowAxis::HorizontalGroups, 6);
        assert_eq!(placed.len(), 8);
        assert!(cw > 0 && ch > 0);
        assert!(no_overlap(&placed));
    }

    #[test]
    fn pack_vertical_columns_no_overlap_all_sizes() {
        let items: Vec<TileItem> = (0..8)
            .map(|i| match i % 4 {
                0 => item(i, TileSize::Small),
                1 => item(i, TileSize::Medium),
                2 => item(i, TileSize::Wide),
                _ => item(i, TileSize::Large),
            })
            .collect();
        let (placed, cw, ch) = pack_tiles(&items, FlowAxis::VerticalColumns, 6);
        assert_eq!(placed.len(), 8);
        assert!(cw > 0 && ch > 0);
        assert!(no_overlap(&placed));
    }
}
