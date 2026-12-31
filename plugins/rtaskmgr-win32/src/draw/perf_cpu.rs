//! Страница ЦП в «Производительности»: общая загрузка и плитки логических процессоров с подсветкой P / E / LP-E ядер.
use std::collections::VecDeque;
use crate::{data::*, hw::CoreKind, model::*, ui::*};
use super::{GLayout, GraphSpec, PerfItem, PerfKind, series_color};

fn mb_cache(b: u64) -> String {
    if b >= 1 << 20 { trf!("rtaskmgr.mb", dec(b as f64 / 1_048_576.0, 1)) } else { trf!("rtaskmgr.kb", b >> 10) }
}

/// Цвет ряда и метка угла для плитки логического процессора (`None` — однородный ЦП).
fn core_style(kind: Option<CoreKind>, dark: bool) -> (Rgb, Option<&'static str>) {
    match kind {
        None => (series_color(0, dark), None),
        Some(CoreKind::Perf) => (series_color(0, dark), Some("P")),
        Some(CoreKind::Eff) => (series_color(2, dark), Some("E")),
        Some(CoreKind::LowPower) => (series_color(3, dark), Some("LP")),
    }
}

/// Цвет заливки времени ядра: затемнённый оттенок цвета конкретной плитки, чтобы E-ядра не заливались синим.
fn kernel_shade(color: Rgb, dark: bool) -> Rgb {
    color.lerp(Rgb(0, 0, 0), if dark { 0.45 } else { 0.30 })
}

fn core_legend(kinds: &[CoreKind], dark: bool) -> Vec<(Rgb, &'static str)> {
    let mut out = Vec::new();
    if kinds.contains(&CoreKind::Perf) {
        out.push((
            series_color(0, dark),
            tr!("rtaskmgr.p_performance"),
        ));
    }
    if kinds.contains(&CoreKind::Eff) {
        out.push((
            series_color(2, dark),
            tr!("rtaskmgr.e_efficiency"),
        ));
    }
    if kinds.contains(&CoreKind::LowPower) {
        out.push((
            series_color(3, dark),
            tr!("rtaskmgr.lp_low_power"),
        ));
    }
    out
}

pub(super) fn item<'a>(d: &'a Data, dark: bool, full: bool) -> PerfItem<'a> {
    let s = &d.series;
    let last = |q: &VecDeque<f32>| q.back().copied().unwrap_or(0.0);
    let si = &d.sysinfo;
    let speed = si.base_mhz as f32 * d.sample.cpu_perf.max(1.0) / 100.0 / 1000.0;
    let m = &d.meminfo;
    let base_col = series_color(0, dark);
    let logical_cpu = d.cfg.cpu_graph == 1 && !s.cores.is_empty();
    let kinds = si.core_kinds.as_deref();
    // «Показать время ядра»: тёмная заливка под линией загрузки, без своей линии, как в диспетчере задач Windows
    let with_kernel = |mut gs: GraphSpec<'a>, k: Option<&'a VecDeque<f32>>, color: Rgb| {
        gs.shade = k.filter(|k| d.cfg.kernel_times && !k.is_empty()).map(|k| (k, kernel_shade(color, dark)));
        gs
    };
    let util = tr!("rtaskmgr.utilization");
    let graphs = if logical_cpu {
        s.cores
            .iter()
            .enumerate()
            .take(if full { usize::MAX } else { 1 })
            .map(|(i, q)| {
                let (color, tag) = core_style(kinds.and_then(|ks| ks.get(i).copied()), dark);
                with_kernel(GraphSpec { label: util.into(), right: "100%".into(), series: vec![(q, color)], shade: None, ymax: 100.0, tag }, s.core_kernel.get(i), color)
            })
            .collect()
    } else {
        // узлы NUMA показываем как общую загрузку, пока узел в системе один
        vec![with_kernel(GraphSpec { label: util.into(), right: "100%".into(), series: vec![(&s.cpu, base_col)], shade: None, ymax: 100.0, tag: None }, Some(&s.kernel), base_col)]
    };
    let legend = if logical_cpu && full {
        kinds.map(|ks| core_legend(&ks[..ks.len().min(s.cores.len())], dark)).unwrap_or_default()
    } else {
        vec![]
    };
    let title = tr!("rtaskmgr.cpu");
    PerfItem {
        kind: PerfKind::Cpu,
        title: title.into(),
        line1: tf!("{:.0}%  {} ГГц", "{:.0}%  {} GHz", ja: "{:.0}%  {} GHz", pt: "{:.0}%  {} GHz", zh: "{:.0}%  {} GHz", es: "{:.0}%  {} GHz", de: "{:.0} %  {} GHz", fr: "{ :.0} %  {} GHz", tr: "%{:.0}  {} GHz", tw: "{:.0}%  {} GHz", uk: "{:.0}%  {} ГГц", pl: "{:.0}%  {} GHz", ko: "{:.0}%  {} GHz", last(&s.cpu), dec(speed as f64, 2)),
        line2: String::new(),
        graphs,
        layout: if logical_cpu { GLayout::Tiles } else { GLayout::Single },
        big_title: title.into(),
        device: d.cpu_brand.clone(),
        stats: if !full { vec![] } else { vec![
            (tr!("rtaskmgr.utilization_2").into(), format!("{:.0}%", last(&s.cpu))),
            (tr!("rtaskmgr.speed").into(), trf!("rtaskmgr.ghz", dec(speed as f64, 2))),
            (tr!("rtaskmgr.processes").into(), m.processes.to_string()),
            (tr!("rtaskmgr.threads").into(), m.threads.to_string()),
            (tr!("rtaskmgr.handles").into(), m.handles.to_string()),
            (tr!("rtaskmgr.up_time").into(), fmt_uptime(crate::perf::uptime_secs())),
        ] },
        stat_cols: 2,
        facts: if !full { vec![] } else { vec![
            (tr!("rtaskmgr.base_speed").into(), trf!("rtaskmgr.ghz", dec(si.base_mhz as f64 / 1000.0, 2))),
            (tr!("rtaskmgr.sockets").into(), si.sockets.to_string()),
            (tr!("rtaskmgr.cores").into(), sysinfo::System::physical_core_count().unwrap_or(0).to_string()),
            (tr!("rtaskmgr.logical_processors_2").into(), d.cpu_count.to_string()),
            (tr!("rtaskmgr.virtualization").into(), if si.virt { tr!("rtaskmgr.enabled_3") } else { tr!("rtaskmgr.disabled") }.into()),
            (tr!("rtaskmgr.l1_cache").into(), mb_cache(si.l1)),
            (tr!("rtaskmgr.l2_cache").into(), mb_cache(si.l2)),
            (tr!("rtaskmgr.l3_cache").into(), mb_cache(si.l3)),
        ] },
        thumb: Some(vec![(&s.cpu, base_col)]),
        composition: None,
        legend,
        indent: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu_data(n: usize, kinds: Option<Vec<CoreKind>>, cpu_graph: u8, kernel_times: bool) -> Data {
        let mut d = Data::new(crate::store::Settings::default());
        d.cfg.cpu_graph = cpu_graph;
        d.cfg.kernel_times = kernel_times;
        d.sysinfo.core_kinds = kinds;
        d.series.cpu = VecDeque::from([25.0, 30.0]);
        d.series.kernel = VecDeque::from([10.0, 12.0]);
        d.series.cores = (0..n).map(|_| VecDeque::from([20.0, 40.0])).collect();
        d.series.core_kernel = (0..n).map(|_| VecDeque::from([5.0, 10.0])).collect();
        d
    }

    #[test]
    fn homogeneous_cpu_keeps_uniform_blue_and_no_tags_or_legend() {
        for dark in [false, true] {
            let d = cpu_data(4, None, 1, true);
            let it = item(&d, dark, true);
            let blue = series_color(0, dark);
            assert_eq!(it.layout, GLayout::Tiles);
            assert_eq!(it.graphs.len(), 4);
            assert!(it.legend.is_empty());
            for gs in &it.graphs {
                assert_eq!(gs.series[0].1, blue);
                assert_eq!(gs.tag, None);
                assert_eq!(gs.shade.unwrap().1, kernel_shade(blue, dark));
            }
        }
    }

    #[test]
    fn hybrid_two_tier_colors_tags_and_matches_kernel_shades() {
        for dark in [false, true] {
            let kinds = vec![CoreKind::Perf, CoreKind::Perf, CoreKind::Eff, CoreKind::Eff];
            let d = cpu_data(4, Some(kinds), 1, true);
            let it = item(&d, dark, true);
            let (blue, green) = (series_color(0, dark), series_color(2, dark));
            assert_eq!(it.graphs.len(), 4);
            assert_eq!(it.legend.len(), 2);
            assert_eq!(it.legend[0].0, blue);
            assert_eq!(it.legend[1].0, green);
            for i in 0..2 {
                assert_eq!(it.graphs[i].series[0].1, blue);
                assert_eq!(it.graphs[i].tag, Some("P"));
                assert_eq!(it.graphs[i].shade.unwrap().1, kernel_shade(blue, dark));
            }
            for i in 2..4 {
                assert_eq!(it.graphs[i].series[0].1, green);
                assert_eq!(it.graphs[i].tag, Some("E"));
                assert_eq!(it.graphs[i].shade.unwrap().1, kernel_shade(green, dark));
                assert_ne!(it.graphs[i].shade.unwrap().1, it.graphs[0].shade.unwrap().1);
            }
        }
    }

    #[test]
    fn hybrid_three_tier_assigns_p_e_and_lp_styles_and_legend() {
        let kinds = vec![CoreKind::Perf, CoreKind::Perf, CoreKind::Eff, CoreKind::Eff, CoreKind::LowPower, CoreKind::LowPower];
        let d = cpu_data(6, Some(kinds), 1, true);
        let it = item(&d, true, true);
        let (blue, green, amber) = (series_color(0, true), series_color(2, true), series_color(3, true));
        assert_eq!(it.legend.len(), 3);
        assert_eq!(it.legend.iter().map(|l| l.0).collect::<Vec<_>>(), vec![blue, green, amber]);
        let expected = [(blue, Some("P")), (blue, Some("P")), (green, Some("E")), (green, Some("E")), (amber, Some("LP")), (amber, Some("LP"))];
        for (gs, (col, tag)) in it.graphs.iter().zip(expected) {
            assert_eq!(gs.series[0].1, col);
            assert_eq!(gs.tag, tag);
            assert_eq!(gs.shade.unwrap().1, kernel_shade(col, true));
        }
    }

    #[test]
    fn overall_mode_and_partial_sidebar_omit_hybrid_legend() {
        let kinds = vec![CoreKind::Perf, CoreKind::Eff];
        let d_single = cpu_data(2, Some(kinds.clone()), 0, false);
        let single = item(&d_single, true, true);
        assert_eq!(single.layout, GLayout::Single);
        assert_eq!(single.graphs.len(), 1);
        assert_eq!(single.graphs[0].tag, None);
        assert_eq!(single.graphs[0].series[0].1, series_color(0, true));
        assert!(single.legend.is_empty());

        let d_tiles = cpu_data(2, Some(kinds), 1, false);
        let full = item(&d_tiles, true, true);
        let part = item(&d_tiles, true, false);
        assert_eq!(part.graphs.len(), 1);
        assert_eq!(part.graphs[0].tag, full.graphs[0].tag);
        assert_eq!(part.graphs[0].series[0].1, full.graphs[0].series[0].1);
        assert!(part.legend.is_empty());
    }
}
