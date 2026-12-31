use crate::{data::*, model::*, ui::*};
use std::collections::{HashMap, VecDeque};
use super::{GLayout, GraphSpec, PerfItem, PerfKind, graph::{GRAPH_BLUE_DARK, GRAPH_BLUE_LIGHT, SPARK_WIFI, memory_bar_colors, round_max}, mem_dimm_facts, perf_names::conn_name, perf_kinds, ru_date, series_color};

pub(super) fn gb(b: u64) -> String {
    trf!("rtaskmgr.gb", dec(b as f64 / 1_073_741_824.0, 1))
}

/// A network rate as Windows' Task Manager writes it: Kbps below 1000, then Mbps, then Gbps. "530544 Kbps" on a gigabit
/// link was hard to hold against its speed (#457).
pub(super) fn rate(kbps: f32) -> String {
    let (v, k) = if kbps >= 1e6 { (kbps / 1e6, 2) } else if kbps >= 1e3 { (kbps / 1e3, 1) } else { (kbps, 0) };
    let n = if k == 0 && v < 1.0 { "0".to_string() } else { dec(v as f64, if v < 100.0 { 1 } else { 0 }) };
    match k {
        0 => trf!("rtaskmgr.kbps", n),
        1 => trf!("rtaskmgr.mbps", n),
        _ => trf!("rtaskmgr.gbps", n),
    }
}

/// One item per `perf_kinds`. `Some(kind)` builds stats, facts and composition for that item only: the list on the left draws the rest.
pub fn perf_items_for<'a>(d: &'a Data, only: Option<PerfKind>) -> Vec<PerfItem<'a>> {
    let dark = crate::ui::current_theme(d.cfg.theme != 0 && (d.cfg.theme == 1 || crate::sys::system_dark())).dark;
    for_theme(d, only, dark)
}

pub(super) fn for_theme(d: &Data, only: Option<PerfKind>, dark: bool) -> Vec<PerfItem<'_>> {
    let col = |i| series_color(i, dark);
    let s = &d.series;
    let last = |q: &VecDeque<f32>| q.back().copied().unwrap_or(0.0);
    let total = d.mem_total;
    let used = d.mem_used;
    let m = &d.meminfo;
    let gspec = |label: &str, right: &str, q, color, ymax| GraphSpec { label: label.into(), right: right.into(), series: vec![(q, color)], shade: None, ymax, tag: None };
    let kinds = perf_kinds(d);
    let only = only.map(|k| if kinds.contains(&k) { k } else { PerfKind::Cpu }); // a kind that is gone shows the CPU, as the painter does
    let mut v = vec![];
    let (mut gpu_num, mut npu_num) = (0usize, 0usize);

    // для одинаковых названий подключений добавляем номер: «Wi-Fi», «Wi-Fi 2»
    let nic_titles: Vec<String> = {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        d.nics
            .iter()
            .map(|n| {
                let c = conn_name(&n.name);
                let k = seen.entry(c).or_insert(0);
                *k += 1;
                if *k > 1 { format!("{c} {k}") } else { c.to_string() }
            })
            .collect()
    };

    for kind in kinds {
        let full = only.is_none_or(|k| k == kind);
        match kind {
            PerfKind::Cpu => v.push(super::perf_cpu::item(d, dark, full)),

            PerfKind::Mem => {
                let avail = total.saturating_sub(used);
                // `used` is total minus available and Windows does not count modified pages as available, so they are in it already
                let in_use = used.saturating_sub(d.sample.mem_modified);
                let mh = &d.hw_mem;
                let kind_txt = mh.kind();
                let reserved = (mh.installed_mb() * 1_048_576).saturating_sub(total);
                let compressed = if !full { 0 } else { d.procs.iter().find(|p| p.name.eq_ignore_ascii_case("Memory Compression")).map_or(0, |p| p.mem) };
                let cached = if d.sample.mem_modified + d.sample.mem_standby > 0 { d.sample.mem_modified + d.sample.mem_standby } else { m.cache };
                let mut facts: Vec<(String, String)> = vec![];
                if let Some((kind_txt, mfr)) = mem_dimm_facts(mh).filter(|_| full) {
                    facts.push((tr!("rtaskmgr.speed_2").into(), trf!("rtaskmgr.mt_s", mh.speed())));
                    facts.push((tr!("rtaskmgr.slots_used").into(), trf!("rtaskmgr.of", mh.dimms.len(), mh.slots.max(mh.dimms.len() as u32))));
                    facts.push((tr!("rtaskmgr.form_factor").into(), mh.form().into()));
                    facts.push((tr!("rtaskmgr.hardware_reserved").into(), trf!("rtaskmgr.mb_2", dec(reserved as f64 / 1_048_576.0, 0))));
                    if !kind_txt.is_empty() {
                        facts.push((tr!("rtaskmgr.type_2").into(), kind_txt.into()));
                    }
                    if let Some(mfr) = mfr {
                        facts.push((tr!("rtaskmgr.manufacturer").into(), mfr.into()));
                    }
                }
                let t = total.max(1) as f32;
                // Полоса композиции памяти в Windows 11 — синяя, а не индиго: тёмно-синий used, синий modified, приглушённый standby.
                let (mem_used, mem_modified, mem_standby) = memory_bar_colors(dark);
                let (mut seg, mut parts): (Vec<(f32, Rgb)>, Vec<String>) = (vec![], vec![]);
                seg.push((in_use as f32 / t, mem_used));
                if full { parts.push(trf!("rtaskmgr.in_use", gb(in_use))) }
                if full && d.sample.mem_modified > 0 {
                    seg.push((d.sample.mem_modified as f32 / t, mem_modified));
                    parts.push(trf!("rtaskmgr.modified", gb(d.sample.mem_modified)));
                }
                if full && d.sample.mem_standby > 0 {
                    seg.push(((d.sample.mem_standby.min(avail)) as f32 / t, mem_standby));
                    parts.push(trf!("rtaskmgr.standby", gb(d.sample.mem_standby)));
                }
                if full && d.sample.mem_free > 0 {
                    parts.push(trf!("rtaskmgr.free", gb(d.sample.mem_free)));
                }
                v.push(PerfItem {
                    kind,
                    title: tr!("rtaskmgr.memory").into(),
                    line1: format!("{}/{} ({:.0}%)", dec(used as f64 / 1_073_741_824.0, 1), gb(total), d.mem_pct),
                    line2: String::new(),
                    graphs: vec![gspec(tr!("rtaskmgr.memory_usage"), &gb(total), &s.mem, if dark { GRAPH_BLUE_DARK } else { GRAPH_BLUE_LIGHT }, 100.0)],
                    layout: GLayout::Single,
                    big_title: tr!("rtaskmgr.memory").into(),
                    device: if kind_txt.is_empty() { gb(total) } else { format!("{} {}", gb(total), kind_txt) },
                    stats: if !full { vec![] } else { vec![
                        (if compressed > 0 { tr!("rtaskmgr.in_use_compressed") } else { tr!("rtaskmgr.in_use_2") }.into(), if compressed > 0 { format!("{} ({})", gb(in_use), gb(compressed)) } else { gb(in_use) }),
                        (tr!("rtaskmgr.available").into(), gb(avail)),
                        (tr!("rtaskmgr.committed").into(), format!("{}/{}", dec(m.commit_total as f64 / 1_073_741_824.0, 1), gb(m.commit_limit))),
                        (tr!("rtaskmgr.cached").into(), gb(cached)),
                        (tr!("rtaskmgr.paged_pool").into(), trf!("rtaskmgr.mb_2", dec(m.paged as f64 / 1_048_576.0, 0))),
                        (tr!("rtaskmgr.non_paged_pool").into(), trf!("rtaskmgr.mb_2", dec(m.nonpaged as f64 / 1_048_576.0, 0))),
                    ] },
                    stat_cols: 2,
                    facts,
                    thumb: None,
                    // В Windows 11 под полосой стоит только заголовок «Memory composition»; расшифровка сегментов
                    // выводится в плитках показателей ниже. Локали не трогаем: от локализованной строки с «{}»
                    // оставляем часть до двоеточия.
                    composition: full.then(|| {
                        let full_txt = trf!("rtaskmgr.memory_composition", parts.join(" · "));
                        let label = full_txt.split([':', '：']).next().unwrap_or(full_txt.as_str()).trim().to_string();
                        (label, seg)
                    }),
                    legend: vec![],
                    indent: 0,
                });
            }

            PerfKind::Disk(i) => v.push(super::perf_disk::disk_item(d, i, None, col(2), full)),
            PerfKind::Pool(p) => v.push(super::perf_disk::pool_item(d, p, col(2), full)),
            PerfKind::PoolMember(p, i) => v.push(super::perf_disk::disk_item(d, i, Some(p), col(2), full)),

            PerfKind::Nic(i) => {
                let n = &d.nics[i];
                let title = nic_titles[i].clone();
                let (rx, tx) = (last(&n.s_rx), last(&n.s_tx));
                let ymax = round_max(n.s_rx.iter().chain(n.s_tx.iter()).cloned().fold(0.0f32, f32::max), 1000.0);
                let conn = conn_name(&n.name);
                v.push(PerfItem {
                    kind,
                    title: title.clone(),
                    line1: conn.into(),
                    line2: trf!("rtaskmgr.s_r", rate(tx), rate(rx)),
                    graphs: vec![GraphSpec { label: tr!("rtaskmgr.throughput").into(), right: rate(ymax), series: vec![(&n.s_rx, if dark { SPARK_WIFI } else { SPARK_WIFI.lerp(Rgb(0, 0, 0), 0.18) }), (&n.s_tx, if dark { SPARK_WIFI.lerp(Rgb(255, 255, 255), 0.45) } else { SPARK_WIFI.lerp(Rgb(255, 255, 255), 0.25) })], shade: None, ymax, tag: None }],
                    layout: GLayout::Single,
                    big_title: title,
                    device: n.name.clone(),
                    stats: if !full { vec![] } else { vec![(tr!("rtaskmgr.send").into(), rate(tx)), (tr!("rtaskmgr.receive").into(), rate(rx))] },
                    stat_cols: 2,
                    facts: if !full { vec![] } else { vec![(tr!("rtaskmgr.adapter_name").into(), n.name.clone()), (tr!("rtaskmgr.connection_type").into(), conn.into()), (tr!("rtaskmgr.link_speed").into(), tf!("{:.0} Мбит/с", "{:.0} Mbps", ar: "{:.0} Mbps", ja: "{:.0} Mbps", pt: "{:.0} Mbps", zh: "{:.0} Mbps", es: "{:.0} Mbps", de: "{:.0} Mbit/s", fr: "{ :.0} Mbps", tw: "{:.0} Mbps", uk: "{:.0} Мбіт/с", pl: "{:.0} Mb/s", n.bw / 1e6))] },
                    thumb: None,
                    composition: None,
                    legend: vec![],
                    indent: 0,
                });
            }
            PerfKind::Gpu(i) if d.gpus[i].adapter.npu => {
                v.push(super::perf_npu::item(d, i, npu_num, col(4), full));
                npu_num += 1;
            }
            PerfKind::Gpu(i) => {
                let g = &d.gpus[i];
                let a = &g.adapter;
                let vram = a.dedicated.max(g.reg.vram);
                let shared_total = a.shared;
                let temp = g.temp.map(|t| format!("{} °C", dec(t as f64, 0)));
                let name = a.name.clone();
                let title = format!("GPU {gpu_num}");
                gpu_num += 1;
                let vram_mb = (vram >> 20).max(1) as f32;
                v.push(PerfItem {
                    kind,
                    title: title.clone(),
                    line1: name.clone(),
                    line2: match &temp {
                        Some(t) => format!("{:.0}% ({t})", g.util),
                        None => format!("{:.0}%", g.util),
                    },
                    graphs: vec![
                        gspec("3D", "100%", &g.series.g3d, col(4), 100.0),
                        gspec(tr!("rtaskmgr.copy"), "100%", &g.series.gcopy, col(4), 100.0),
                        gspec(tr!("rtaskmgr.video_encode"), "100%", &g.series.genc, col(4), 100.0),
                        gspec(tr!("rtaskmgr.video_decode"), "100%", &g.series.gdec, col(4), 100.0),
                        gspec(tr!("rtaskmgr.dedicated_gpu_memory_usage"), &gb(vram), &g.series.ded, col(4), vram_mb),
                        gspec(tr!("rtaskmgr.shared_gpu_memory_usage"), &gb(shared_total), &g.series.shr, col(4), (shared_total >> 20).max(1) as f32),
                    ],
                    layout: GLayout::Grid,
                    big_title: title,
                    device: name.clone(),
                    stats: if !full { vec![] } else { vec![
                        (tr!("rtaskmgr.utilization_3").into(), format!("{:.0}%", g.util)),
                        (tr!("rtaskmgr.shared_gpu_memory").into(), format!("{}/{}", dec(g.shr_used as f64 / 1_073_741_824.0, 1), gb(shared_total))),
                        (tr!("rtaskmgr.gpu_memory").into(), format!("{}/{}", dec((g.ded_used + g.shr_used) as f64 / 1_073_741_824.0, 1), gb(vram + shared_total))),
                        (tr!("rtaskmgr.gpu_temperature").into(), temp.clone().unwrap_or_else(|| "—".into())),
                    ] },
                    stat_cols: 2,
                    facts: if !full { vec![] } else {
                        let dash = |s: &str| if s.is_empty() { "—".to_string() } else { s.to_string() };
                        vec![
                            (tr!("rtaskmgr.dedicated_gpu_memory").into(), format!("{}/{}", dec(g.ded_used as f64 / 1_073_741_824.0, 1), gb(vram))),
                            (tr!("rtaskmgr.driver_version").into(), dash(&g.reg.driver_version)),
                            (tr!("rtaskmgr.driver_date").into(), if g.reg.driver_date.is_empty() { "—".into() } else { ru_date(&g.reg.driver_date) }),
                            (tr!("rtaskmgr.directx_version").into(), dash(&a.dx)),
                            (tr!("rtaskmgr.physical_location").into(), dash(&a.location)),
                        ]
                    },
                    thumb: None,
                    composition: None,
                    legend: vec![],
                    indent: 0,
                });
            }
        }
    }
    v
}

