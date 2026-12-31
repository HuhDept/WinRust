//! The page of an NPU (#1013): how busy it is and the memory it shares with the system. It has no memory, video engines or
//! DirectX level of its own, so the page of a video card would be mostly empty.
use super::{GLayout, GraphSpec, PerfItem, PerfKind, perf_items::gb, ru_date};
use crate::{data::*, model::*, ui::*};

pub(super) fn item(d: &Data, i: usize, num: usize, color: Rgb, full: bool) -> PerfItem<'_> {
    let g = &d.gpus[i];
    let a = &g.adapter;
    let title = format!("NPU {num}");
    let usage = tr!("rtaskmgr.utilization_4");
    let memory = tr!("rtaskmgr.shared_memory");
    let graph = |label: &str, right: String, q, ymax| GraphSpec { label: label.into(), right, series: vec![(q, color)], shade: None, ymax, tag: None };
    let dash = |s: &str| if s.is_empty() { "—".to_string() } else { s.to_string() };
    PerfItem {
        kind: PerfKind::Gpu(i),
        title: title.clone(),
        line1: a.name.clone(),
        line2: format!("{:.0}%", g.util),
        graphs: vec![graph(usage, "100%".into(), &g.series.total, 100.0), graph(memory, gb(a.shared), &g.series.shr, (a.shared >> 20).max(1) as f32)],
        layout: GLayout::Stack,
        big_title: title,
        device: a.name.clone(),
        stats: if !full { vec![] } else { vec![(usage.into(), format!("{:.0}%", g.util)), (memory.into(), format!("{}/{}", dec(g.shr_used as f64 / 1_073_741_824.0, 1), gb(a.shared)))] },
        stat_cols: 2,
        facts: if !full { vec![] } else { vec![
            (tr!("rtaskmgr.driver_version_2").into(), dash(&g.reg.driver_version)),
            (tr!("rtaskmgr.driver_date_2").into(), if g.reg.driver_date.is_empty() { "—".into() } else { ru_date(&g.reg.driver_date) }),
            (tr!("rtaskmgr.physical_location_2").into(), dash(&a.location)),
        ] },
        thumb: None,
        composition: None,
        legend: vec![],
        indent: 0,
    }
}
