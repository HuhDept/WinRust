//! Отрисовка страниц: боковая панель, шапка, таблицы, «Производительность», «Что тормозит», «Параметры».
use crate::{data::*, model::*, ui::*};

mod graph;
mod overlays;
mod perf_cpu;
mod perf_disk;
mod perf_items;
mod perf_names;
mod perf_layout;
mod perf_npu;
mod perf_view;
mod table;

#[cfg(test)]
pub use perf_names::conn_name;
pub use perf_items::perf_items_for;
pub use table::name_x;
pub use perf_layout::{PerfItem, PerfKind, graph_span, perf_kinds, perf_layout, perf_metrics, tile_cols};
use perf_layout::mem_dimm_facts;
pub use perf_view::{GLayout, GraphSpec};

pub const ROW_H: f64 = tok::FIELD_H as f64;
pub const NAV_W: f64 = (tok::nav::ICON_SLOT + 2 * tok::space::CONTROL) as f64;
/// Ширина раскрытой навигационной панели по замеру Windows 11 24H2 (спецификация §4: x0–248).
pub const NAV_W_OPEN: f64 = 241.0;
/// Высота строки заголовка окна (капшена) и начало навигационных плиток под ним.
pub const CAPTION_H: f64 = 48.0;
pub const NAV_TOP: i32 = 94;
/// Высота и шаг пункта навигации: пилюля 36 px + зазор 4 → шаг 40 (спецификация §4).
pub const NAV_ITEM_H: i32 = 36;
pub const NAV_ITEM_STEP: i32 = 40;
/// Ширина колонки ресурсов на странице «Производительность» (карточки 204 + поля, спецификация §8.1).
pub const PERF_LIST_W: i32 = 221;
/// Высота карточки ресурса: 60 DIP для двух строк и 66 для трёх (спецификация §8.1).
pub const PERF_ITEM_2L: f64 = 60.0;
pub const PERF_ITEM_3L: f64 = 66.0;
/// Жёлоб вертикальной полосы прокрутки таблицы (17 DIP, спецификация §5.6).
pub const SCROLL_GUTTER_W: f64 = 17.0;
/// Верхняя полоса: капшен 48 + командная строка 47 (y49–94, разделитель на y94) по замеру 24H2.
pub const BAND_H: f64 = 95.0;

/// Высота строки таблицы по странице (DIP, замеры 24H2): Processes 28, Details 19, Users/Startup 40.
pub fn row_h_for(page: Page) -> f64 {
    match page {
        Page::Processes => 28.0,
        Page::Details => 19.0,
        Page::Users | Page::Startup => 40.0,
        Page::History => 36.0,
        _ => ROW_H,
    }
}

/// Высота шапки таблицы по странице: двухстрочная с агрегатами 50, Details 26, прочие 36.
pub fn header_h_for(page: Page) -> f64 {
    match page {
        Page::Processes | Page::Users => 50.0,
        Page::Details => 26.0,
        _ => tok::PICK_ROW as f64,
    }
}
/// Минимальная ширина колонки при перетаскивании границы (логические px).
pub const COL_MIN: f64 = 48.0;
/// Максимальная ширина: дальше колонка просто уводит остальные за правый край.
pub const COL_MAX: f64 = 900.0;

/// Every item in full, for the clipboard copy. The painter asks `perf_items_for` for the selected item's details only.
pub fn perf_items(d: &Data) -> Vec<PerfItem<'_>> {
    perf_items_for(d, None)
}

pub fn series_color(i: usize, dark: bool) -> Rgb {
    // Цвета мини-графиков списка ресурсов сверены с эталоном Windows 11 24H2 (спецификация §1.3):
    // ЦП — циан `#39B8E3`, память — синий графика `#5C9EFA`, диск — зелёный `#4CC26B`, сеть (Wi-Fi) — розовый `#F5628E`,
    // ГП — маджента `#DE68F2`. Большие графики страницы ресурса рисуются синим `#5C9EFA` независимо от этих цветов.
    let c = [Rgb(0x39, 0xB8, 0xE3), Rgb(0x5C, 0x9E, 0xFA), Rgb(0x4C, 0xC2, 0x6B), Rgb(0xF5, 0x62, 0x8E), Rgb(0xDE, 0x68, 0xF2)][i.min(4)];
    if dark { c } else { c.lerp(Rgb(0, 0, 0), 0.18) }
}

/// Ширина правой подписи в шапке «Производительности»: имя устройства берёт столько, сколько просит, но не отнимает у
/// заголовка его собственную ширину. Раньше здесь стояли фиксированные 420 px, и длинные названия процессоров обрезались
/// многоточием («… @ 2.40…»), хотя бо́льшая часть шапки пустовала.
pub(super) fn device_width(total: i32, title_w: i32, device_w: i32, gap: i32) -> i32 {
    device_w.min((total - title_w - gap).max(0))
}

pub fn agg_value(d: &Data, m: Metric) -> f64 {
    match m {
        Metric::Cpu => d.cpu_total as f64,
        Metric::Mem => d.mem_pct as f64,
        Metric::Disk => d.sample.disk_active as f64,
        Metric::Net => d.sample.net_util as f64,
        Metric::Gpu => d.sample.gpu_total as f64,
    }
}

pub fn agg_text(d: &Data, m: Metric) -> String {
    // the network header shows the speed: a share of the link rounds to "0%" for most traffic
    if m == Metric::Net {
        return crate::model::fmt_net_ru(d.sample.net.as_ref().map_or(0.0, |n| n.rx + n.tx), d.sample.net.is_some());
    }
    format!("{:.0}%", agg_value(d, m))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SettingId {
    Theme,
    Tray,
    Autostart,
    Etw,
    GpuTemp,
    AskEnd,
}

pub(super) fn tray_desc(sc: winrust_common::shortcuts::Shortcut) -> String {
    if sc.is_none() {
        tr!("rtaskmgr.the_program_keeps_collecting_history_and").into()
    } else {
        trf!("rtaskmgr.the_program_keeps_collecting_history_and_2", sc.format())
    }
}

pub fn setting_text(id: SettingId) -> (&'static str, String) {
    match id {
        SettingId::Theme => (tr!("rtaskmgr.theme_2"), tr!("rtaskmgr.light_dark_or_follow_the_system").into()),
        SettingId::Tray => (tr!("rtaskmgr.closing_the_window_minimizes_to_tray"), tray_desc(winrust_common::shortcuts::get(winrust_common::shortcuts::Action::TaskmgrToggle))),
        SettingId::Autostart => (tr!("rtaskmgr.start_with_windows"), tr!("rtaskmgr.straight_to_the_tray_no_window").into()),
        SettingId::Etw => (tr!("rtaskmgr.per_process_network"), tr!("rtaskmgr.network_column_in_processes_etw_needs_ad").into()),
        SettingId::GpuTemp => (tr!("rtaskmgr.always_read_gpu_temperature"), tr!("rtaskmgr.otherwise_the_temperature_is_read_only_o").into()),
        SettingId::AskEnd => (tr!("rtaskmgr.ask_before_ending_processes"), tr!("rtaskmgr.when_several_processes_end_at_once_or_a").into()),
    }
}

pub fn setting_on(id: SettingId, d: &Data) -> bool {
    match id {
        SettingId::Theme => false,
        SettingId::Tray => d.cfg.to_tray,
        SettingId::Autostart => crate::startup::self_autostart(),
        SettingId::Etw => d.etw.is_some(),
        SettingId::GpuTemp => d.cfg.gpu_temp_always,
        SettingId::AskEnd => d.cfg.ask_end,
    }
}


pub(crate) fn draw_vbar(g: &G, track: R, content: f64, scroll: f64, active: bool) {
    let area = track.h() as f64;
    if content <= area || area <= 0.0 {
        return;
    }
    let thumb_h = ((area / content) * area).max(g.px(24.0) as f64).min(area);
    let max_scroll = content - area;
    let ty = track.t as f64 + (scroll / max_scroll) * (area - thumb_h);
    let rc = winrust_common::ui::chrome::scroll_indicator(track.r, ty as i32, (ty + thumb_h) as i32, g.dpi());
    let r = R::new(rc.left, rc.top, rc.right, rc.bottom);
    // Тонкий бегунок в покое — `#959595` (спецификация §5.6); при перетаскивании/наведении светлее.
    let thumb = if active { g.th.text } else if g.th.dark && !g.th.contrast { WIN11_SCROLL_THUMB } else { g.th.dim };
    g.round(r, r.w(), thumb, None);
}

/// Полоса прокрутки таблицы в жёлобе шириной `gutter_w` (17 DIP, `#171717`): 2 px бегунок `#959595` в покое,
/// 12 px при перетаскивании/наведении — по замеру 24H2 (спецификация §5.6). `track.r` — левая граница жёлоба.
pub(crate) fn draw_table_vbar(g: &G, track: R, gutter_w: i32, content: f64, scroll: f64, active: bool) {
    let area = track.h() as f64;
    if content <= area || area <= 0.0 || gutter_w <= 0 {
        return;
    }
    let thumb_h = ((area / content) * area).max(g.px(24.0) as f64).min(area);
    let max_scroll = content - area;
    let ty = track.t as f64 + (scroll.clamp(0.0, max_scroll) / max_scroll) * (area - thumb_h);
    let (w, cx) = if active {
        (g.px(12.0).max(4), track.r + gutter_w / 2)
    } else {
        (g.px(2.0).max(2), track.r + (gutter_w as f64 * 0.53).round() as i32)
    };
    let r = R::new(cx - w / 2, ty.round() as i32, cx - w / 2 + w, ty.round() as i32 + thumb_h.round() as i32);
    let thumb = if active { g.th.text } else if g.th.contrast || !g.th.dark { g.th.dim } else { WIN11_SCROLL_THUMB };
    // Тонкий 2-пиксельный бегунок заливаем без скругления: на ширине 2 px GDI+-контур не оставляет видимых пикселей.
    if w <= 3 {
        g.fill(r, thumb);
    } else {
        g.round(r, w, thumb, None);
    }
}

/// Splits a horizontal header line `[l, r)` between a left title and a right label without needless ellipsis.
pub(crate) fn split_header(l: i32, r: i32, left_w: i32, right_w: i32, gap: i32) -> (i32, i32) {
    let avail = (r - l).max(0);
    if avail <= gap {
        let mid = l + avail / 2;
        return (mid, mid);
    }
    let usable = avail - gap;
    let lw = left_w.max(0);
    let rw = right_w.max(0);
    let left_alloc = if lw + rw <= usable || rw <= usable / 2 {
        usable - rw
    } else if lw <= usable / 2 {
        lw
    } else {
        usable / 2
    };
    let left_r = l + left_alloc;
    (left_r, left_r + gap)
}


/// «10-19-2026» (месяц-день-год, как хранит драйвер) -> «19.10.2026».
pub fn ru_date(s: &str) -> String {
    let p: Vec<&str> = s.split(['-', '/']).collect();
    if let [m, d, y] = p[..] { format!("{d}.{m}.{y}") } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use super::*;
    use super::perf_items::rate;

    #[test]
    fn long_device_name_gets_the_header_room_it_needs() {
        // «11th Gen Intel(R) Core(TM) i5-1135G7 @ 2.40GHz» — 452 px шрифтом Big, заголовок «CPU» — 63 px шрифтом Huge
        let (cpu, name, gap) = (63, 452, 16);
        assert_eq!(device_width(1400, cpu, name, gap), 452); // широкое окно: помещается целиком, а не 420 px
        assert_eq!(device_width(531, cpu, name, gap), 452); // ровно впритык
        assert_eq!(device_width(500, cpu, name, gap), 421); // тесно: обрезаем имя, но заголовок не трогаем
        assert_eq!(device_width(200, cpu, name, gap), 121);
        // совсем узкое окно: заголовок важнее, подпись исчезает, а не выталкивает его за край
        assert_eq!(device_width(70, cpu, name, gap), 0);
        assert_eq!(device_width(10, cpu, name, gap), 0);
        // короткая подпись никогда не растягивается
        assert_eq!(device_width(1400, 140, 90, gap), 90);
    }

    #[test]
    fn graph_span_follows_the_update_speed() {
        assert_eq!(graph_span(1000), "60 секунд"); // обычная
        assert_eq!(graph_span(500), "30 секунд"); // высокая
        assert_eq!(graph_span(4000), "4 минуты"); // низкая
    }

    #[test]
    fn logical_processor_tiles_stay_close_to_square() {
        use super::tile_cols;
        // 8 процессоров в широкой области — 4×2, как в диспетчере задач Windows
        assert_eq!(tile_cols(8, 1200, 600), 4);
        assert_eq!(tile_cols(4, 1200, 600), 2);
        assert_eq!(tile_cols(1, 1200, 600), 1);
        assert_eq!(tile_cols(2, 1200, 600), 2);
        // узкая высокая область укладывает их в колонку
        assert_eq!(tile_cols(4, 300, 1200), 1);
        // вырожденные размеры не делят на ноль
        assert_eq!(tile_cols(8, 0, 600), 1);
        assert_eq!(tile_cols(0, 1200, 600), 1);
        // плитка всегда не «уже» и не «ниже» разумного: отношение сторон не хуже 2:1 при 64 процессорах
        for n in [6, 12, 16, 24, 32, 64] {
            let c = tile_cols(n, 1200, 600);
            let rows = (n + c - 1) / c;
            let (w, h) = (1200.0 / c as f64, 600.0 / rows as f64);
            assert!((w / h).max(h / w) < 2.0, "n={n} cols={c} rows={rows}");
        }
    }

    #[test]
    fn rates_switch_units_like_windows() {
        assert_eq!(rate(0.0), "0 Кбит/с");
        assert_eq!(rate(0.4), "0 Кбит/с");
        assert_eq!(rate(8.0), "8,0 Кбит/с");
        assert_eq!(rate(999.0), "999 Кбит/с");
        assert_eq!(rate(1500.0), "1,5 Мбит/с");
        assert_eq!(rate(300_668.0), "301 Мбит/с"); // the numbers from #457, on a gigabit link
        assert_eq!(rate(530_544.0), "531 Мбит/с");
        assert_eq!(rate(2_500_000.0), "2,5 Гбит/с");
    }

    fn nic(name: &str) -> NicState {
        NicState { name: name.into(), rx: 0.0, tx: 0.0, bw: 1e9, s_rx: Default::default(), s_tx: Default::default() }
    }

    fn disk(number: u32, letters: &str) -> DiskState {
        DiskState {
            number,
            letters: letters.into(),
            info: crate::hw::DiskInfo { number, model: "TEST_DISK".into(), kind: "HDD".into(), bus: "SATA".into(), capacity: 2 << 40, formatted: 0 },
            formatted: 1 << 40,
            active: 0.0,
            rd: 0.0,
            wr: 0.0,
            ms: 0.0,
            queue_len: 0.0,
            split_io: 0.0,
            s_active: Default::default(),
            s_rd: Default::default(),
            s_wr: Default::default(),
        }
    }

    fn gpu(name: &str, vendor: u32) -> GpuState {
        GpuState {
            adapter: crate::gpu::Adapter { name: name.into(), vendor, luid: (vendor, 0), dedicated: 4 << 30, shared: 8 << 30, dx: "DirectX 12 (FL 12_1)".into(), location: "PCI-шина 0, устройство 2, функция 0".into(), npu: false, software: false },
            reg: Default::default(),
            util: 0.0,
            ded_used: 0,
            shr_used: 0,
            temp: Some(55.0),
            series: Default::default(),
        }
    }

    #[test]
    fn several_disks_adapters_and_gpus_get_their_own_items() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![disk(0, "C:"), disk(1, "D: E:"), disk(2, "")];
        d.nics = vec![nic("Intel Wi-Fi 6 AX200"), nic("Realtek PCIe GbE Family Controller"), nic("Qualcomm Wireless 802.11ac")];
        d.gpus = vec![gpu("Intel UHD Graphics", 0x8086), gpu("AMD Radeon RX", 0x1002)];
        let items = perf_items(&d);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["ЦП", "Память", "Диск 0 (C:)", "Диск 1 (D: E:)", "Диск 2", "Wi-Fi", "Ethernet", "Wi-Fi 2", "GPU 0", "GPU 1"]);
        assert_eq!(perf_kinds(&d).len(), items.len());
        // у каждого GPU — свои сведения: DirectX, расположение и температура (в том числе не NVIDIA)
        let g1 = items.last().unwrap();
        assert!(g1.facts.iter().any(|f| f.0.contains("DirectX") && f.1.contains("12")));
        assert!(g1.facts.iter().any(|f| f.0.contains("расположение") && f.1.contains("PCI")));
        assert!(g1.line2.contains("55 °C"));
        // второй диск — не системный
        let d1 = &items[3];
        assert!(d1.facts.iter().any(|f| f.0.contains("Системный") && f.1 == "Нет"));
        assert_eq!(conn_name("Bluetooth Device (Personal Area Network)"), "Bluetooth");
        assert_eq!(conn_name("Realtek RTL8852BE WiFi 6 PCIe Adapter"), "Wi-Fi");
        for vpn in ["WireGuard Tunnel", "Wintun Userspace Tunnel", "TAP-Windows Adapter V9"] { assert_eq!(conn_name(vpn), "Виртуальный адаптер"); }
    }

    #[test]
    fn an_npu_has_a_page_of_its_own_and_leaves_the_gpus_alone() {
        let mut d = Data::new(crate::store::Settings::default());
        let mut npu = gpu("NPU Compute Accelerator Device", 0);
        (npu.adapter.npu, npu.util) = (true, 42.0);
        d.gpus = vec![gpu("AMD Radeon 880M", 0x1002), npu];
        let items = perf_items(&d);
        let (g, n) = (&items[items.len() - 2], &items[items.len() - 1]);
        assert_eq!((g.title.as_str(), g.graphs.len()), ("GPU 0", 6));
        assert_eq!((n.title.as_str(), n.line2.as_str(), n.graphs.len()), ("NPU 0", "42%", 2));
        assert_eq!(perf_metrics(&d, n.kind), n.metrics());
    }

    #[test]
    fn hidden_gpus_are_skipped_with_contiguous_numbering_and_intact_indices() {
        let mut d = Data::new(crate::store::Settings::default());
        let mut gv = gpu("GameViewer Virtual Display Adapter", 0);
        gv.adapter.dedicated = 0;
        let mut rdp = gpu("Microsoft Remote Display Adapter", 0);
        rdp.adapter.dedicated = 0;
        d.gpus = vec![
            gv,
            gpu("AMD Radeon(TM) 610M", 0x1002),
            rdp,
            gpu("NVIDIA GeForce RTX 4090 Laptop GPU", 0x10DE),
        ];

        // Hide the two virtual adapters via hide_virtual_gpu: remaining GPUs keep raw indices 1 and 3,
        // while titles are contiguously numbered GPU 0 and GPU 1.
        d.cfg.hide_virtual_gpu = true;
        let kinds = perf_kinds(&d);
        assert_eq!(kinds, [PerfKind::Cpu, PerfKind::Mem, PerfKind::Gpu(1), PerfKind::Gpu(3)]);
        let items = perf_items(&d);
        let gpu_items: Vec<(&str, &str, PerfKind)> = items
            .iter()
            .filter(|it| matches!(it.kind, PerfKind::Gpu(_)))
            .map(|it| (it.title.as_str(), it.device.as_str(), it.kind))
            .collect();
        assert_eq!(
            gpu_items,
            [
                ("GPU 0", "AMD Radeon(TM) 610M", PerfKind::Gpu(1)),
                ("GPU 1", "NVIDIA GeForce RTX 4090 Laptop GPU", PerfKind::Gpu(3)),
            ]
        );
        // Selecting a hidden GPU index safely falls back to CPU in perf_metrics and perf_items_for.
        assert_eq!(perf_metrics(&d, PerfKind::Gpu(0)), perf_metrics(&d, PerfKind::Cpu));
        let partial = perf_items_for(&d, Some(PerfKind::Gpu(0)));
        assert_eq!(partial.len(), 4);
        assert!(!partial[0].stats.is_empty());

        // Unhiding restores all 4 adapters immediately without re-enumeration.
        d.cfg.hide_virtual_gpu = false;
        assert_eq!(perf_kinds(&d).len(), 6);
        assert_eq!(d.gpus.len(), 4);
    }

    #[test]
    fn driver_date_is_converted_to_russian_order() {
        assert_eq!(ru_date("10-19-2026"), "19.10.2026");
        assert_eq!(ru_date("garbage"), "garbage");
    }

    #[test]
    fn perf_metrics_match_built_perf_items_for_every_kind() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![disk(0, "C:")];
        d.nics = vec![nic("Realtek PCIe GbE Family Controller")];
        d.gpus = vec![gpu("AMD Radeon(TM) Graphics", 0x1002)];
        let dimm = |kind: &'static str, mfr: &str| crate::hw::Dimm {
            size_mb: 8192,
            form: "DIMM",
            kind,
            speed: 3200,
            cfg_speed: 3200,
            locator: "DIMM_A1".into(),
            mfr: mfr.into(),
        };
        for cpu_graph in [0u8, 1] {
            d.cfg.cpu_graph = cpu_graph;
            d.series.cores = if cpu_graph == 1 { vec![VecDeque::new(); 4] } else { vec![] };
            for (dimms, expected_mem_facts) in [
                (vec![], 0),
                (vec![dimm("", "")], 4),
                (vec![dimm("DDR4", "")], 5),
                (vec![dimm("DDR4", "Crucial")], 6),
            ] {
                d.hw_mem = crate::hw::MemHw { dimms, slots: 2 };
                assert_eq!(perf_metrics(&d, PerfKind::Mem).facts_count, expected_mem_facts);
                for item in perf_items(&d) {
                    assert_eq!(perf_metrics(&d, item.kind), item.metrics(), "mismatch for {:?} cpu_graph={cpu_graph}", item.kind);
                }
            }
        }
    }

    #[test]
    fn perf_layout_reaches_all_rows_across_window_sizes_and_dpi() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![disk(0, "D:")];
        d.nics = vec![nic("Realtek PCIe GbE Family Controller")];
        d.gpus = vec![gpu("AMD Radeon(TM) Graphics", 0x1002)];
        let kinds = perf_kinds(&d);

        // Restored (~870x565), default (1000x740), the real 24H2 capture (1066x724), intermediate (1280x800),
        // and maximized (1920x1040) across 100%-200% DPI. Client area = window minus 16 px horizontally and 8 px at the bottom.
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let px = |v: f64| (v * scale).round() as i32;
            for (win_w, win_h, nav_open) in [(870.0, 565.0, false), (870.0, 565.0, true), (1000.0, 740.0, false), (1066.0, 724.0, true), (1280.0, 800.0, false), (1920.0, 1040.0, false)] {
                let cw = px(win_w - 16.0);
                let ch = px(win_h - 8.0);
                let nav_w = px(if nav_open { NAV_W_OPEN } else { NAV_W });
                let body = R::new(nav_w, px(BAND_H), cw, ch);
                let list_w = px(PERF_LIST_W as f64);
                let vp = R::new(body.l + list_w + px(17.0), body.t + px(8.0), body.r - px(24.0), body.b - px(8.0));

                for &kind in &kinds {
                    let pl = perf_layout(vp, scale, perf_metrics(&d, kind));
                    assert!(pl.content_h >= 0 && pl.max_scroll >= 0);
                    // Scrolling to max_scroll must bring the bottom of the last stat/fact inside the viewport.
                    assert!(pl.last_bottom - pl.max_scroll <= vp.b, "clipped {kind:?} at {win_w}x{win_h} scale={scale}");
                    // The stats grid and facts keep fixed offsets from the pane's left edge (24H2: +137 / +217 / +115).
                    let right_col_l = vp.l + (pl.stat_cols as i32 - 1) * (pl.col_w + pl.col_gap);
                    assert!(right_col_l < pl.stats_r, "stat col overlap for {kind:?} at {win_w}x{win_h} nav_open={nav_open}");
                    assert_eq!(pl.facts_x, vp.l + px(super::perf_layout::FACTS_DX), "facts offset at {win_w}x{win_h}");
                    assert_eq!(pl.stat_cols, 2);
                    assert!(pl.side_by_side);
                    // At the real 24H2 window size the Memory page fits completely without a scrollbar, like Windows 11.
                    if win_w == 1066.0 && win_h == 724.0 && kind == PerfKind::Mem {
                        assert_eq!(pl.hmax, 0, "Memory at 1066x724 should fit horizontally (scale={scale})");
                        assert_eq!(pl.max_scroll, 0, "Memory at 1066x724 should fit without scrolling (scale={scale})");
                        // Real graph geometry at 1066x724: graph bottom y435 and stats label top y549 (client coords).
                        if scale == 1.0 {
                            assert_eq!(pl.graph.b, 435);
                            assert_eq!(pl.stats_y, 549);
                        }
                    }
                    // Maximized 1920x1040 fits without needing a scrollbar.
                    if win_w == 1920.0 && win_h == 1040.0 {
                        assert_eq!(pl.max_scroll, 0, "maximized {kind:?} should fit without scrolling");
                        assert_eq!(pl.hmax, 0);
                    }
                    // Compressed 860x560 keeps stats beside facts and scrolls horizontally instead of stacking.
                    if win_w == 870.0 && nav_open && kind == PerfKind::Mem {
                        assert!(pl.hmax > 0, "compressed {win_w} should scroll horizontally (scale={scale})");
                        assert_eq!(pl.max_scroll, 0, "compressed Memory should still fit vertically (scale={scale})");
                    }
                }
            }
        }
    }

    #[test]
    fn painting_builds_details_for_the_selected_item_only() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![disk(0, "C:"), disk(1, "D:")];
        d.nics = vec![nic("Intel Wi-Fi 6 AX200"), nic("Realtek PCIe GbE Family Controller")];
        d.gpus = vec![gpu("Intel UHD Graphics", 0x8086), gpu("AMD Radeon RX", 0x1002)];
        let dimm = crate::hw::Dimm { size_mb: 8192, form: "DIMM", kind: "DDR4", speed: 3200, cfg_speed: 3200, locator: "DIMM_A1".into(), mfr: "Crucial".into() };
        d.hw_mem = crate::hw::MemHw { dimms: vec![dimm], slots: 2 };
        d.cfg.cpu_graph = 1;
        d.series.cores = vec![VecDeque::new(); 8];
        let pairs = |items: &[PerfItem]| items.iter().map(|i| i.stats.len() + i.facts.len()).sum::<usize>();
        let full = perf_items(&d);
        // CPU 6+8, memory 6+6, two disks 6+6, two adapters 2+3, two GPUs 4+5
        assert_eq!(pairs(&full), 78);
        assert_eq!(pairs(&perf_items_for(&d, Some(PerfKind::Disk(1)))), 12);
        for sel in perf_kinds(&d) {
            let part = perf_items_for(&d, Some(sel));
            assert_eq!(part.len(), full.len());
            for (p, f) in part.iter().zip(&full) {
                // what the list on the left draws is the same for every item
                assert_eq!((p.kind, &p.title, &p.line1, &p.line2, &p.thumb), (f.kind, &f.title, &f.line1, &f.line2, &f.thumb));
                assert_eq!((&p.graphs[0].series, p.graphs[0].ymax), (&f.graphs[0].series, f.graphs[0].ymax));
                if p.kind == sel {
                    assert_eq!((p.metrics(), p.graphs.len(), &p.big_title, &p.device), (f.metrics(), f.graphs.len(), &f.big_title, &f.device));
                    if sel != PerfKind::Cpu {
                        // the CPU's up time may tick between the two builds
                        assert_eq!((&p.stats, &p.facts, &p.composition), (&f.stats, &f.facts, &f.composition), "{sel:?}");
                    }
                } else {
                    assert!(p.stats.is_empty() && p.facts.is_empty() && p.composition.is_none(), "{:?} built for {sel:?}", p.kind);
                }
            }
        }
        // a device that is gone: the painter shows the first item, the CPU, so that one gets its details
        let gone = perf_items_for(&d, Some(PerfKind::Gpu(9)));
        assert_eq!(gone[0].metrics(), full[0].metrics());
        assert_eq!(pairs(&gone), pairs(&full[..1]));
    }

    #[test]
    fn memory_composition_counts_modified_pages_once() {
        const MB: u64 = 1 << 20;
        let mut d = Data::new(crate::store::Settings::default());
        // Windows' "available" is standby + free, so `mem_used` includes the modified pages
        (d.mem_total, d.mem_used) = (64_000 * MB, 12_000 * MB);
        (d.sample.mem_modified, d.sample.mem_standby, d.sample.mem_free) = (1_200 * MB, 9_800 * MB, 42_200 * MB);
        let items = perf_items_for(&d, Some(PerfKind::Mem));
        let mem = items.iter().find(|i| i.kind == PerfKind::Mem).unwrap();
        let (label, segs) = mem.composition.as_ref().unwrap();
        let painted: f32 = segs.iter().map(|s| s.0).sum();
        // what the bar leaves unpainted is the free memory
        assert!((1.0 - painted - 42_200.0 / 64_000.0).abs() < 1e-4, "painted {painted}");
        assert!((segs[0].0 - 10_800.0 / 64_000.0).abs() < 1e-4, "in use {}", segs[0].0);
        let in_use = perf_items::gb(10_800 * MB);
        // Подпись полосы — только заголовок «Состав памяти», без значения «в использовании» (как в Windows 11);
        // само значение остаётся в первой строке сетки показателей.
        let title = trf!("rtaskmgr.memory_composition", "").split([':', '：']).next().unwrap().trim().to_string();
        assert_eq!(label, &title, "{label}");
        assert!(!label.contains(&in_use), "{label}");
        assert!(mem.stats[0].1.starts_with(&in_use), "{}", mem.stats[0].1);
        // the total in the list on the left still counts them
        assert!(mem.line1.starts_with(&dec(12_000.0 / 1024.0, 1)), "{}", mem.line1);
    }

    #[test]
    fn split_header_keeps_short_titles_and_labels_untruncated() {
        // "Disk 0 (D:)" (130 px) + "WHALEKOM SSD 256GB" (210 px) in 490 px: both fit cleanly
        let (lr, rl) = split_header(0, 490, 130, 210, 12);
        assert!(lr >= 130 && 490 - rl >= 210 && rl - lr == 12);
        // "Dedicated GPU memory usage" (175 px) + "1.0 GB" (40 px) in 240 px: both fit cleanly
        let (lr, rl) = split_header(0, 240, 175, 40, 8);
        assert!(lr >= 175 && 240 - rl >= 40 && rl - lr == 8);
        // Overflow on left while right is small: right stays intact, left gets all remaining width
        let (lr, rl) = split_header(0, 240, 220, 40, 8);
        assert_eq!((lr, rl), (192, 200));
        // Overflow on both sides: splits evenly without overlap
        let (lr, rl) = split_header(0, 490, 300, 300, 12);
        assert_eq!((lr, rl), (239, 251));
    }

    #[test]
    fn tray_desc_follows_toggle_shortcut() {
        use winrust_common::shortcuts::{Action, MOD_ALT, MOD_CONTROL, NONE, Shortcut};
        assert!(tray_desc(Action::TaskmgrToggle.default()).contains("Ctrl+Alt+T"));
        assert!(tray_desc(Shortcut::new(MOD_CONTROL | MOD_ALT, b'M' as u32)).contains("Ctrl+Alt+M"));
        let off = tray_desc(NONE);
        assert!(!off.contains("Ctrl+Alt+T") && !off.contains("none"), "{off}");
    }

    #[test]
    fn cpu_perf_views_cover_all_modes_and_kernel_times() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        let g = gather(&d.sources());
        d.apply(g);
        assert!(!d.cpu_brand.is_empty() && d.cpu_count > 0);
        assert!(!d.series.cores.is_empty() && d.series.cores.len() == d.series.core_kernel.len());
        let logical = d.cpu_count.to_string();
        for cpu_graph in [0u8, 1, 2] {
            for kernel_times in [false, true] {
                for summary in [false, true] {
                    d.cfg.cpu_graph = cpu_graph;
                    d.cfg.kernel_times = kernel_times;
                    d.cfg.summary = summary;
                    for items in [perf_items(&d), perf_items_for(&d, Some(PerfKind::Cpu))] {
                        let cpu = &items[0];
                        assert_eq!(cpu.kind, PerfKind::Cpu);
                        if cpu_graph == 1 {
                            assert_eq!(cpu.layout, GLayout::Tiles);
                            assert_eq!(cpu.graphs.len(), d.series.cores.len());
                        } else {
                            assert_eq!(cpu.layout, GLayout::Single);
                            assert_eq!(cpu.graphs.len(), 1);
                        }
                        assert!(cpu.graphs.iter().all(|gr| gr.shade.is_some() == kernel_times));
                        assert!(cpu.thumb.is_some());
                        assert_eq!(cpu.device, d.cpu_brand);
                        assert!(cpu.facts.iter().any(|(_, v)| v == &logical));
                        assert_eq!(perf_metrics(&d, PerfKind::Cpu), cpu.metrics());
                    }
                }
            }
        }
    }
}
