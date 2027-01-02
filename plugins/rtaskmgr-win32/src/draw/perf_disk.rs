//! Performance page items for physical disks, StableBit DrivePool pools, and nested member disks.
use std::collections::VecDeque;
use crate::{data::*, model::*, ui::*};
use super::{GLayout, GraphSpec, PerfItem, PerfKind, graph::round_max, perf_health, perf_items::gb, perf_names::{disk_title, pool_title}};

fn mb_s(x: f64) -> String {
    trf!("rtaskmgr.mb_s", dec(x / 1_048_576.0, 1))
}

fn disk_graphs<'a>(s_active: &'a VecDeque<f32>, s_rd: &'a VecDeque<f32>, s_wr: &'a VecDeque<f32>, color: Rgb) -> Vec<GraphSpec<'a>> {
    let xfer_max = round_max(s_rd.iter().chain(s_wr.iter()).cloned().fold(0.0f32, f32::max), 1.0);
    vec![
        GraphSpec {
            label: tr!("rtaskmgr.active_time").into(),
            right: "100%".into(),
            series: vec![(s_active, color)],
            shade: None,
            ymax: 100.0,
            tag: None,
        },
        GraphSpec {
            label: tr!("rtaskmgr.transfer_rate").into(),
            right: trf!("rtaskmgr.mb_s", dec(xfer_max as f64, 0)),
            series: vec![(s_rd, color), (s_wr, color.lerp(Rgb(255, 255, 255), 0.45))],
            shade: None,
            ymax: xfer_max,
            tag: None,
        },
    ]
}

fn celsius(t: f32) -> String {
    format!("{} °C", dec(t as f64, 0))
}

fn disk_stats(active: f32, ms: f32, rd: f64, wr: f64, queue_len: f32, split_io: f32) -> Vec<(String, String)> {
    vec![
        (tr!("rtaskmgr.active_time_2").into(), format!("{:.0}%", active)),
        (tr!("rtaskmgr.average_response_time").into(), trf!("rtaskmgr.ms", dec(ms as f64, 1))),
        (tr!("rtaskmgr.read_speed").into(), mb_s(rd)),
        (tr!("rtaskmgr.write_speed").into(), mb_s(wr)),
        (tr!("rtaskmgr.avg_queue_length").into(), dec(queue_len as f64, 2)),
        (tr!("rtaskmgr.split_i_o").into(), trf!("rtaskmgr.s_2", dec(split_io as f64, 1))),
    ]
}

fn saturation_text(active: f32, ms: f32, queue_len: f32, pages_per_sec: f64, mem_pct: f32, has_pagefile: bool) -> String {
    use crate::perf::{DiskSaturation, classify_saturation};
    let idle_pct = (100.0 - active).clamp(0.0, 100.0);
    match classify_saturation(active, ms, queue_len, pages_per_sec, mem_pct, has_pagefile) {
        DiskSaturation::PagingThrash => trf!("rtaskmgr.ram_disk_paging_pages_s", pages_per_sec),
        DiskSaturation::Saturated => trf!("rtaskmgr.saturated_idle", idle_pct),
        DiskSaturation::Normal => trf!("rtaskmgr.normal_idle", idle_pct),
    }
}

fn group_title(pool: &PoolState) -> String {
    use crate::hw::drivepool::Layout;
    let letters = pool.letters.trim();
    let name = match pool.layout {
        None => return pool_title(letters),
        Some(Layout::Raid0) => "RAID 0",
        Some(Layout::Raid1) => "RAID 1",
        Some(Layout::Raid5) => "RAID 5",
        Some(Layout::Spanned) => tr!("rtaskmgr.spanned_volume"),
    };
    format!("{name} ({letters})")
}

pub(super) fn pool_member_count(d: &Data, p: usize) -> usize {
    d.pools.get(p).map_or(0, |pool| pool.members.iter().filter(|&&num| d.disks.iter().any(|dk| dk.number == num)).count())
}

pub(super) fn disk_item<'a>(d: &'a Data, i: usize, pool_idx: Option<usize>, color: Rgb, full: bool) -> PerfItem<'a> {
    let dk = &d.disks[i];
    let info = &dk.info;
    let model = info.model.replace('_', " ");
    let kind_txt = match (info.kind.as_str(), info.bus.as_str()) {
        ("", "") => "—".to_string(),
        (k, "") => k.to_string(),
        ("", b) => b.to_string(),
        (k, b) => format!("{k} ({b})"),
    };
    let title = disk_title(dk.number, dk.letters.trim());
    let temp = d.disk_temps.get(&dk.number).copied().map(celsius);
    let mut facts = if !full {
        vec![]
    } else {
        let system = dk.letters.to_uppercase().contains("C:");
        let has_pagefile = crate::hw::has_page_file(&dk.letters) || pool_idx.is_some_and(|p| crate::hw::has_page_file(&d.pools[p].letters));
        vec![
            (tr!("rtaskmgr.capacity").into(), gb(info.capacity.max(dk.formatted))),
            (tr!("rtaskmgr.formatted").into(), gb(dk.formatted)),
            (tr!("rtaskmgr.system_disk").into(), if system { tr!("rtaskmgr.yes") } else { tr!("rtaskmgr.no") }.into()),
            (tr!("rtaskmgr.page_file").into(), if has_pagefile { tr!("rtaskmgr.yes") } else { tr!("rtaskmgr.no") }.into()),
            (tr!("rtaskmgr.type").into(), kind_txt.clone()),
            (tr!("rtaskmgr.status").into(), saturation_text(dk.active, dk.ms, dk.queue_len, d.sample.mem_pages_per_sec, d.mem_pct, has_pagefile)),
        ]
    };
    if full {
        if let Some(p) = pool_idx {
            let pt = d.pools.get(p).map_or_else(|| pool_title(""), group_title);
            facts.push((tr!("rtaskmgr.pool").into(), pt));
        }
        facts.extend(perf_health::facts(d, dk.number));
    }
    PerfItem {
        kind: pool_idx.map_or(PerfKind::Disk(i), |p| PerfKind::PoolMember(p, i)),
        title: title.clone(),
        line1: if info.kind.is_empty() { tr!("rtaskmgr.local_disk").into() } else { kind_txt },
        line2: match &temp {
            Some(t) => format!("{:.0}% ({t})", dk.active),
            None => format!("{:.0}%", dk.active),
        },
        graphs: disk_graphs(&dk.s_active, &dk.s_rd, &dk.s_wr, color),
        layout: GLayout::Stack,
        big_title: title,
        device: model,
        stats: if !full { vec![] } else {
            let mut stats = disk_stats(dk.active, dk.ms, dk.rd, dk.wr, dk.queue_len, dk.split_io);
            stats.extend(temp.map(|t| (tr!("rtaskmgr.temperature").into(), t)));
            stats
        },
        stat_cols: 2,
        facts,
        thumb: None,
        composition: None,
        legend: vec![],
        indent: u8::from(pool_idx.is_some()),
    }
}

pub(super) fn pool_item<'a>(d: &'a Data, p: usize, color: Rgb, full: bool) -> PerfItem<'a> {
    let pool = &d.pools[p];
    let title = group_title(pool);
    let model = if pool.layout.is_some() {
        pool.member_models(&d.disks)
    } else if pool.model.is_empty() {
        "StableBit DrivePool".into()
    } else {
        pool.model.clone()
    };
    let facts = if !full {
        vec![]
    } else {
        let members: Vec<&DiskState> = pool.members.iter().filter_map(|&num| d.disks.iter().find(|dk| dk.number == num)).collect();
        let summary = if members.is_empty() {
            "—".to_string()
        } else {
            members.iter().map(|dk| disk_title(dk.number, dk.letters.trim())).collect::<Vec<_>>().join(", ")
        };
        let mut f = vec![
            (tr!("rtaskmgr.capacity").into(), gb(pool.capacity)),
            (tr!("rtaskmgr.formatted").into(), gb(pool.capacity)),
            (tr!("rtaskmgr.free_space").into(), gb(pool.free)),
            (tr!("rtaskmgr.type").into(), model.clone()),
            (tr!("rtaskmgr.status").into(), saturation_text(pool.active, pool.ms, pool.queue_len, d.sample.mem_pages_per_sec, d.mem_pct, crate::hw::has_page_file(&pool.letters))),
            (tr!("rtaskmgr.member_disks").into(), summary),
        ];
        if pool.layout.is_some() {
            f.remove(3); // The title already gives the volume type.
        }
        for dk in members {
            let cap = dk.info.capacity.max(dk.formatted);
            let m = dk.info.model.replace('_', " ");
            let m = m.trim();
            let desc = if m.is_empty() { gb(cap) } else { format!("{m} ({})", gb(cap)) };
            f.push((format!("{}:", disk_title(dk.number, dk.letters.trim())), desc));
        }
        f
    };
    PerfItem {
        kind: PerfKind::Pool(p),
        title: title.clone(),
        line1: model.clone(),
        line2: format!("{:.0}%", pool.active),
        graphs: disk_graphs(&pool.s_active, &pool.s_rd, &pool.s_wr, color),
        layout: GLayout::Stack,
        big_title: title,
        device: model,
        stats: if !full { vec![] } else { disk_stats(pool.active, pool.ms, pool.rd, pool.wr, pool.queue_len, pool.split_io) },
        stat_cols: 2,
        facts,
        thumb: None,
        composition: None,
        legend: vec![],
        indent: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{VecDeque, pool_title};
    use super::super::*;

    fn mk_disk(number: u32, letters: &str, model: &str, cap_gb: u64, active: f32) -> DiskState {
        DiskState {
            number,
            letters: letters.into(),
            info: crate::hw::DiskInfo { number, model: model.into(), kind: "HDD".into(), bus: "SATA".into(), capacity: cap_gb << 30, formatted: cap_gb << 30 },
            formatted: cap_gb << 30,
            active,
            rd: 0.0,
            wr: 0.0,
            ms: 0.0,
            queue_len: 0.0,
            split_io: 0.0,
            s_active: VecDeque::from([active]),
            s_rd: VecDeque::from([0.0]),
            s_wr: VecDeque::from([0.0]),
        }
    }

    #[test]
    fn raid_sidebar_and_detail_use_member_models() {
        use crate::hw::drivepool::Layout;
        let mut d = Data::new(crate::store::Settings::default());
        let model = "WDC WD40EFRX-68N32N0";
        d.disks = vec![mk_disk(4, "", model, 4000, 0.0), mk_disk(5, "", model, 4000, 0.0)];
        d.pools = vec![PoolState { layout: Some(Layout::Raid0), letters: "Z:".into(), members: vec![4, 5], ..Default::default() }];
        let items = perf_items_for(&d, None);
        assert_eq!(perf_kinds(&d), [PerfKind::Cpu, PerfKind::Mem, PerfKind::Pool(0), PerfKind::PoolMember(0, 0), PerfKind::PoolMember(0, 1)]);
        let p = &items[2];
        assert_eq!(p.title, "RAID 0 (Z:)");
        assert_eq!(p.big_title, p.title);
        assert_eq!(p.device, format!("2 × {model}"));
        assert_eq!(p.line1, p.device);
        assert_eq!(p.facts.len(), 7);
        assert_eq!(perf_metrics(&d, p.kind), p.metrics());
        assert_eq!(items[3].facts.last().unwrap().1, p.title);
        d.disks[1].info.model = "Other_Model".into();
        d.pools[0].layout = Some(Layout::Spanned);
        let items = perf_items_for(&d, None);
        assert_eq!(items[2].title, "Составной том (Z:)");
        assert_eq!(items[2].device, format!("{model} + Other Model"));
    }

    #[test]
    fn only_a_disk_that_answers_shows_a_temperature_and_its_health() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![mk_disk(3, "C:", "NVME", 1000, 12.0), mk_disk(5, "E:", "USB", 32, 0.0)];
        d.disk_temps = std::collections::HashMap::from([(3, 47.0)]); // by disk number, not by place in the list
        d.disk_health = std::collections::HashMap::from([(3, winrust_common::storage::DriveHealth { hours: Some(5), ..Default::default() })]);
        let items = perf_items_for(&d, None);
        let (nvme, usb) = (&items[2], &items[3]);
        assert_eq!((nvme.line2.as_str(), usb.line2.as_str()), ("12% (47 °C)", "0%"));
        assert_eq!(nvme.stats.last().unwrap(), &("Температура".to_string(), "47 °C".to_string()));
        assert_eq!((nvme.stats.len(), usb.stats.len()), (7, 6));
        assert_eq!((nvme.facts.len(), usb.facts.len()), (8, 6));
        for i in [nvme, usb] {
            assert_eq!(perf_metrics(&d, i.kind), i.metrics());
        }
    }

    #[test]
    fn drivepool_sidebar_groups_letterless_members_and_keeps_lettered_member_standalone() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![
            mk_disk(0, "", "WDC_WD40EFAX", 4000, 35.0),
            mk_disk(1, "", "ST4000VN008", 4000, 70.0),
            mk_disk(2, "C:", "Samsung_SSD_980", 1000, 5.0),
            mk_disk(3, "D:", "Toshiba_HDWD120", 2000, 12.0),
            mk_disk(4, "H:", "COVECUBE CoveFsDisk_____", 8000, 0.0), // virtual disk if PDH exposes it
        ];
        d.pools = vec![PoolState {
            layout: None,
            disk_number: Some(4),
            model: "StableBit DrivePool".into(),
            letters: "H:".into(),
            capacity: 10_000 << 30,
            free: 4_200 << 30,
            members: vec![0, 1, 3],
            active: 70.0,
            rd: 100.0 * 1_048_576.0,
            wr: 25.0 * 1_048_576.0,
            ms: 6.5,
            queue_len: 1.2,
            split_io: 4.0,
            s_active: VecDeque::from([70.0]),
            s_rd: VecDeque::from([100.0]),
            s_wr: VecDeque::from([25.0]),
        }];

        let kinds = perf_kinds(&d);
        assert_eq!(
            kinds,
            vec![
                PerfKind::Cpu,
                PerfKind::Mem,
                PerfKind::Disk(2),          // standalone C:
                PerfKind::Disk(3),          // member with its own letter D: keeps standalone entry
                PerfKind::Pool(0),          // Pool (H:); virtual disk 4 is NOT duplicated
                PerfKind::PoolMember(0, 0), // letterless Disk 0 nested only
                PerfKind::PoolMember(0, 1), // letterless Disk 1 nested only
                PerfKind::PoolMember(0, 3), // Disk 3 (D:) also nested under Pool (H:)
            ]
        );

        let items = perf_items(&d);
        let summary: Vec<(&str, u8)> = items.iter().map(|i| (i.title.as_str(), i.indent)).collect();
        assert_eq!(
            summary,
            vec![
                ("ЦП", 0),
                ("Память", 0),
                ("Диск 2 (C:)", 0),
                ("Диск 3 (D:)", 0),
                ("Пул (H:)", 0),
                ("Диск 0", 1),
                ("Диск 1", 1),
                ("Диск 3 (D:)", 1),
            ]
        );

        // Pool detail pane shows StableBit DrivePool, pool capacity/free, and member disks + models
        let pool_it = &items[4];
        assert_eq!(pool_it.device, "StableBit DrivePool");
        assert!(pool_it.facts.iter().any(|(k, v)| k.contains("Ёмкость") && v.contains("10000")));
        assert!(pool_it.facts.iter().any(|(k, v)| k.contains("Свободно") && v.contains("4200")));
        assert!(pool_it.facts.iter().any(|(k, v)| k.contains("Диски в пуле") && v == "Диск 0, Диск 1, Диск 3 (D:)"));
        assert!(pool_it.facts.iter().any(|(k, v)| k == "Диск 0:" && v.contains("WDC WD40EFAX")));

        // Nested member detail pane includes its pool fact and matches perf_metrics
        let m0 = &items[5];
        assert!(m0.facts.iter().any(|(k, v)| k == "Пул:" && v == "Пул (H:)"));
        for it in &items {
            assert_eq!(perf_metrics(&d, it.kind), it.metrics(), "metrics mismatch for {:?}", it.kind);
        }
        // Selected-only build populates only the chosen Pool or PoolMember
        let only_pool = perf_items_for(&d, Some(PerfKind::Pool(0)));
        assert!(!only_pool[4].facts.is_empty());
        assert!(only_pool[5].facts.is_empty());
    }

    #[test]
    fn non_drivepool_systems_keep_unchanged_disk_order_and_zero_indent() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![mk_disk(0, "C:", "SSD", 500, 10.0), mk_disk(1, "", "HDD", 1000, 0.0)];
        assert_eq!(perf_kinds(&d), vec![PerfKind::Cpu, PerfKind::Mem, PerfKind::Disk(0), PerfKind::Disk(1)]);
        assert!(perf_items(&d).iter().all(|i| i.indent == 0));
    }

    #[test]
    fn pool_title_handles_lettered_and_letterless_pools() {
        assert_eq!(pool_title("H:"), "Пул (H:)");
        assert_eq!(pool_title(""), "Пул");
    }

    #[test]
    fn disk_view_shows_queue_split_and_saturation_without_idle_false_positives() {
        let mut d = Data::new(crate::store::Settings::default());
        d.mem_pct = 85.0;
        d.sample.mem_pages_per_sec = 40.0;
        let pf_letter = ["C:", "D:", "E:", "F:"].into_iter().find(|l| crate::hw::has_page_file(l));
        let busy_letter = pf_letter.unwrap_or("C:");
        let idle_letter = if busy_letter == "D:" { "E:" } else { "D:" };
        let mut busy = mk_disk(0, busy_letter, "WDC_HDD", 1000, 75.0);
        busy.ms = 30.0; // 0.03 * 40 = 1.2 > 0.1 and active > 15% -> PagingThrash when pagefile is on this disk
        busy.queue_len = 2.45;
        busy.split_io = 11.2;
        let mut idle = mk_disk(1, idle_letter, "WDC_BACKUP", 2000, 2.0);
        idle.ms = 30.0; // idle disk must remain Normal despite global Pages/sec = 40
        d.disks = vec![busy, idle];

        let items = perf_items(&d);
        let it0 = &items[2];
        let it1 = &items[3];
        assert_eq!(it0.stats.len(), 6);
        assert_eq!(perf_metrics(&d, it0.kind), it0.metrics());
        assert!(it0.stats.iter().any(|(k, v)| k == "Длина очереди" && v == "2,45"));
        assert!(it0.stats.iter().any(|(k, v)| k == "Разделённый I/O" && v == "11,2/с"));
        let expected_busy = if pf_letter.is_some() { "Подкачка ОЗУ↔диск" } else { "Перегружен" };
        assert!(it0.facts.iter().any(|(k, v)| k == "Состояние:" && v.contains(expected_busy)));
        assert!(it1.facts.iter().any(|(k, v)| k == "Состояние:" && v.contains("В норме")));
        assert!(super::saturation_text(75.0, 30.0, 2.45, 40.0, 85.0, true).contains("Подкачка ОЗУ↔диск"));
        assert!(super::saturation_text(75.0, 30.0, 2.45, 40.0, 85.0, false).contains("Перегружен"));
        assert!(super::saturation_text(2.0, 30.0, 0.0, 40.0, 85.0, true).contains("В норме"));
    }
}
