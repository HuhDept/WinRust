#![allow(unsafe_op_in_unsafe_fn)]
//! Subitem cell rendering for Details view columns `1..ncols` (Date modified, Type, Size, and optional extra columns).
use super::*;

/// Paints Details columns `1..ncols` (Date modified, Type, Size, and any user-enabled extra columns).
pub(crate) unsafe fn draw_detail_cells(
    dc: HDC,
    main_hwnd: isize,
    drives: bool,
    row: &crate::extra_cols::CellRow<'_>,
    r: RECT,
    pill: RECT,
    card: u32,
    dim: u32,
    cw: &[i32],
    cols: &[usize],
    x: &[i32],
) {
    let ncols = cw.len().min(cols.len());
    for sub in 1..ncols {
        if cw[sub] <= 0 { continue; }
        let cid = cols[sub];
        let is_last = sub + 1 == ncols;
        let col_r = rc(x[sub], r.top, x[sub + 1], r.bottom);
        if RectVisible(dc, &col_r) == 0 { continue; }
        let cell_r = if is_last && crate::extra_cols::right_aligned(cid) {
            size_cell(pill, cw[sub])
        } else if is_last {
            rc(x[sub] + sc(CELL_LEFT), pill.top, pill.right - sc(10), pill.bottom)
        } else {
            rc(x[sub] + sc(CELL_LEFT), pill.top, x[sub + 1] - sc(CELL_RIGHT), pill.bottom)
        };
        match cid {
            1 => {
                let details = if drives { drive_text(row.name, 1) } else { friendly_date(row.time) };
                text(dc, &details, cell_r, dim, DT_LEFT);
                if let Some(cap) = if drives { drive_info(row.name).and_then(|d| d.2) } else { None } {
                    let (bar_right, mid) = (x[sub + 1] - sc(10), (pill.top + pill.bottom) / 2);
                    if x[sub] + sc(20) + label_width(dc, &details) <= bar_right - sc(USAGE_W) {
                        usage_bar(dc, rc(bar_right - sc(USAGE_W), mid - sc(3), bar_right, mid - sc(3) + sc(7)), card, cap);
                    }
                }
            }
            2 => {
                let kind = if drives { drive_text(row.name, 2) } else { type_text(row.name, row.is_dir) };
                text(dc, &kind, cell_r, dim, DT_LEFT | DT_END_ELLIPSIS);
            }
            3 => {
                let value = if drives { Some(drive_text(row.name, 3)) } else if row.size != SIZE_UNKNOWN {
                    Some(size_format::details(row.size))
                } else if row.is_dir { smart::preview_column(row.name) } else { None };
                if let Some(value) = value {
                    let sr = size_cell(RECT { right: x[sub + 1].min(pill.right), ..pill }, cw[sub]);
                    text(dc, &value, sr, dim, DT_RIGHT);
                }
            }
            4 => {
                let av = crate::availability::text(row.avail);
                if !av.is_empty() { text(dc, av, rc(x[sub] + sc(CELL_LEFT), pill.top, x[sub] + cw[sub] - sc(CELL_RIGHT), pill.bottom), dim, DT_LEFT | DT_END_ELLIPSIS); }
            }
            _ => {
                let val = crate::extra_cols::cell_text(main_hwnd, row, cid, None);
                if !val.is_empty() {
                    let align = if crate::extra_cols::right_aligned(cid) { DT_RIGHT } else { DT_LEFT };
                    text(dc, &val, cell_r, dim, align);
                }
            }
        }
    }
}
