//! Performance page items for physical disks, StableBit DrivePool pools, and nested member disks.
use std::collections::VecDeque;
use crate::{data::*, model::*, ui::*};
use super::{GLayout, GraphSpec, PerfItem, PerfKind, graph::round_max, perf_items::gb, perf_names::{disk_title, pool_title}};

fn mb_s(x: f64) -> String {
    tf!("{} МБ/с", "{} MB/s", ja: "{} MB/秒", pt: "{} MB/s", zh: "{} MB/s", es: "{} MB/s", de: "{} MB/s", fr: "{} Mo/s", tr: "{} MB/sn", tw: "{} MB/s", uk: "{} МБ/с", pl: "{} MB/s", dec(x / 1_048_576.0, 1))
}

fn disk_graphs<'a>(s_active: &'a VecDeque<f32>, s_rd: &'a VecDeque<f32>, s_wr: &'a VecDeque<f32>, color: Rgb) -> Vec<GraphSpec<'a>> {
    let xfer_max = round_max(s_rd.iter().chain(s_wr.iter()).cloned().fold(0.0f32, f32::max), 1.0);
    vec![
        GraphSpec {
            label: t!("Время активности", "Active time", ja: "アクティブな時間", pt: "Tempo ativo", zh: "活动时间", es: "Tiempo activo", de: "Aktive Zeit", fr: "Temps d’activité", tr: "Etkin süre", tw: "作用時間", uk: "Час активності", pl: "Czas aktywności").into(),
            right: "100%".into(),
            series: vec![(s_active, color)],
            shade: None,
            ymax: 100.0,
            tag: None,
        },
        GraphSpec {
            label: t!("Скорость передачи данных", "Transfer rate", ja: "転送速度", pt: "Taxa de transferência", zh: "传输速率", es: "Velocidad de transferencia", de: "Übertragungsrate", fr: "Débit de transfert", tr: "Aktarım hızı", tw: "傳輸速率", uk: "Швидкість передавання даних", pl: "Szybkość transferu").into(),
            right: tf!("{} МБ/с", "{} MB/s", ja: "{} MB/秒", pt: "{} MB/s", zh: "{} MB/s", es: "{} MB/s", de: "{} MB/s", fr: "{} Mo/s", tr: "{} MB/sn", tw: "{} MB/s", uk: "{} МБ/с", pl: "{} MB/s", dec(xfer_max as f64, 0)),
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
        (t!("Время активности", "Active time", ar: "وقت النشاط", ja: "アクティブな時間", pt: "Tempo ativo", zh: "活动时间", cs: "Aktivní čas", es: "Tiempo activo", de: "Aktive Zeit", fr: "Temps d’activité", tr: "Etkin süre", tw: "作用時間", ko: "활성 시간", uk: "Час активності", pl: "Czas aktywności").into(), format!("{:.0}%", active)),
        (t!("Средний отклик", "Average response time", ar: "متوسط وقت الاستجابة", ja: "平均応答時間", pt: "Tempo médio de resposta", zh: "平均响应时间", cs: "Průměrná doba odezvy", es: "Tiempo medio de respuesta", de: "Durchschnittliche Antwortzeit", fr: "Temps de réponse moyen", tr: "Ortalama yanıt süresi", tw: "平均回應時間", ko: "평균 응답 시간", uk: "Середній час відгуку", pl: "Średni czas odpowiedzi").into(), tf!("{} мс", "{} ms", ar: "{} ms", ja: "{} ms", pt: "{} ms", zh: "{} ms", cs: "{} ms", es: "{} ms", de: "{} ms", fr: "{} ms", tr: "{} ms", tw: "{} 毫秒", ko: "{} ms", uk: "{} мс", pl: "{} ms", dec(ms as f64, 1))),
        (t!("Скорость чтения", "Read speed", ar: "سرعة القراءة", ja: "読み取り速度", pt: "Velocidade de leitura", zh: "读取速度", cs: "Rychlost čtení", es: "Velocidad de lectura", de: "Lesegeschwindigkeit", fr: "Vitesse de lecture", tr: "Okuma hızı", tw: "讀取速度", ko: "읽기 속도", uk: "Швидкість читання", pl: "Szybkość odczytu").into(), mb_s(rd)),
        (t!("Скорость записи", "Write speed", ar: "سرعة الكتابة", ja: "書き込み速度", pt: "Velocidade de gravação", zh: "写入速度", cs: "Rychlost zápisu", es: "Velocidad de escritura", de: "Schreibgeschwindigkeit", fr: "Vitesse d’écriture", tr: "Yazma hızı", tw: "寫入速度", ko: "쓰기 속도", uk: "Швидкість запису", pl: "Szybkość zapisu").into(), mb_s(wr)),
        (t!("Длина очереди", "Avg. queue length", ar: "متوسط طول قائمة الانتظار", ja: "平均キュー長", pt: "Comprimento médio da fila", zh: "平均队列长度", cs: "Průměrná délka fronty", es: "Cola promedio", de: "Durchschn. Warteschlange", fr: "Longueur moy. de file", tr: "Ort. kuyruk uzunluğu", tw: "平均佇列長度", ko: "평균 큐 길이", uk: "Довжина черги", pl: "Śr. długość kolejki").into(), dec(queue_len as f64, 2)),
        (t!("Разделённый I/O", "Split I/O", ar: "إدخال/إخراج مقسّم", ja: "分割 I/O", pt: "E/S dividida", zh: "拆分 I/O", cs: "Rozdělené I/O", es: "E/S divididas", de: "Geteilte E/A", fr: "E/S fractionnées", tr: "Bölünmüş G/Ç", tw: "分割 I/O", ko: "분할 I/O", uk: "Розділений I/O", pl: "Podzielone I/O").into(), tf!("{}/с", "{}/s", ar: "{}/ث", ja: "{}/秒", pt: "{}/s", zh: "{}/秒", cs: "{}/s", es: "{}/s", de: "{}/s", fr: "{}/s", tr: "{}/sn", tw: "{}/秒", ko: "{}/초", uk: "{}/с", pl: "{}/s", dec(split_io as f64, 1))),
    ]
}

fn saturation_text(active: f32, ms: f32, queue_len: f32, pages_per_sec: f64, mem_pct: f32, has_pagefile: bool) -> String {
    use crate::perf::{DiskSaturation, classify_saturation};
    let idle_pct = (100.0 - active).clamp(0.0, 100.0);
    match classify_saturation(active, ms, queue_len, pages_per_sec, mem_pct, has_pagefile) {
        DiskSaturation::PagingThrash => tf!(
            "Подкачка ОЗУ↔диск ({:.0} стр./с)",
            "RAM↔Disk paging ({:.0} pages/s)",
            ar: "تبديل الذاكرة↔القرص ({:.0} صفحة/ث)",
            ja: "RAM↔ディスク ページング ({:.0} ページ/秒)",
            pt: "Paginação RAM↔disco ({:.0} pág./s)",
            zh: "内存↔磁盘分页 ({:.0} 页/秒)",
            cs: "Stránkování RAM↔disk ({:.0} str./s)",
            es: "Paginación RAM↔disco ({:.0} pág./s)",
            de: "RAM↔Datenträger-Auslagerung ({:.0} Seiten/s)",
            fr: "Pagination RAM↔disque ({:.0} pages/s)",
            tr: "RAM↔disk sayfalama ({:.0} sayfa/sn)",
            tw: "記憶體↔磁碟分頁 ({:.0} 頁/秒)",
            ko: "RAM↔디스크 페이징 ({:.0} 페이지/초)",
            uk: "Підкачка ОЗП↔диск ({:.0} стор./с)",
            pl: "Stronicowanie RAM↔dysk ({:.0} str./s)",
            pages_per_sec
        ),
        DiskSaturation::Saturated => tf!(
            "Перегружен (простой {:.0}%)",
            "Saturated ({:.0}% idle)",
            ar: "مشبع (خمول {:.0}%)",
            ja: "飽和状態 (アイドル {:.0}%)",
            pt: "Saturado ({:.0}% ocioso)",
            zh: "已饱和（空闲 {:.0}%）",
            cs: "Přetížen (nečinnost {:.0}%)",
            es: "Saturado ({:.0}% inactivo)",
            de: "Überlastet ({:.0} % Leerlauf)",
            fr: "Saturé ({:.0} % inactif)",
            tr: "Doygun (%{:.0} boşta)",
            tw: "已飽和（閒置 {:.0}%）",
            ko: "포화 상태 (유휴 {:.0}%)",
            uk: "Перевантажено (простій {:.0}%)",
            pl: "Przeciążony ({:.0}% bezczynności)",
            idle_pct
        ),
        DiskSaturation::Normal => tf!(
            "В норме (простой {:.0}%)",
            "Normal ({:.0}% idle)",
            ar: "طبيعي (خمول {:.0}%)",
            ja: "正常 (アイドル {:.0}%)",
            pt: "Normal ({:.0}% ocioso)",
            zh: "正常（空闲 {:.0}%）",
            cs: "V normě (nečinnost {:.0}%)",
            es: "Normal ({:.0}% inactivo)",
            de: "Normal ({:.0} % Leerlauf)",
            fr: "Normal ({:.0} % inactif)",
            tr: "Normal (%{:.0} boşta)",
            tw: "正常（閒置 {:.0}%）",
            ko: "정상 (유휴 {:.0}%)",
            uk: "У нормі (простій {:.0}%)",
            pl: "W normie ({:.0}% bezczynności)",
            idle_pct
        ),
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
        Some(Layout::Spanned) => t!("Составной том", "Spanned volume", ar: "وحدة تخزين ممتدة", ja: "スパン ボリューム", pt: "Volume estendido", zh: "跨区卷", cs: "Rozložený svazek", es: "Volumen distribuido", de: "Übergreifendes Volume", fr: "Volume fractionné", tr: "Dağıtılmış birim", tw: "跨距磁碟區", ko: "스팬 볼륨", uk: "Складений том", pl: "Wolumin łączony"),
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
            (t!("Ёмкость:", "Capacity:", ja: "容量:", pt: "Capacidade:", zh: "容量：", es: "Capacidad:", de: "Kapazität:", fr: "Capacité\u{00A0}:", tr: "Kapasite:", tw: "容量：", uk: "Ємність:", pl: "Pojemność:").into(), gb(info.capacity.max(dk.formatted))),
            (t!("Форматированный объём:", "Formatted:", ja: "フォーマット済み:", pt: "Formatada:", zh: "已格式化：", es: "Formateado:", de: "Formatiert:", fr: "Formaté\u{00A0}:", tr: "Biçimlendirilmiş:", tw: "已格式化：", uk: "Відформатований обсяг:", pl: "Sformatowano:").into(), gb(dk.formatted)),
            (t!("Системный диск:", "System disk:", ja: "システム ディスク:", pt: "Disco do sistema:", zh: "系统盘：", es: "Disco del sistema:", de: "Systemdatenträger:", fr: "Disque système\u{00A0}:", tr: "Sistem diski:", tw: "系統磁碟：", uk: "Системний диск:", pl: "Dysk systemowy:").into(), if system { t!("Да", "Yes", ja: "はい", pt: "Sim", zh: "是", es: "Sí", de: "Ja", fr: "Oui", tr: "Evet", tw: "是", uk: "Так", pl: "Tak") } else { t!("Нет", "No", ja: "いいえ", pt: "Não", zh: "否", es: "No", de: "Nein", fr: "Non", tr: "Hayır", tw: "否", uk: "Ні", pl: "Nie") }.into()),
            (t!("Файл подкачки:", "Page file:", ja: "ページ ファイル:", pt: "Arquivo de paginação:", zh: "页面文件：", es: "Archivo de paginación:", de: "Auslagerungsdatei:", fr: "Fichier d’échange\u{00A0}:", tr: "Sayfalama dosyası:", tw: "分頁檔：", uk: "Файл підкачки:", pl: "Plik stronicowania:").into(), if has_pagefile { t!("Да", "Yes", ja: "はい", pt: "Sim", zh: "是", es: "Sí", de: "Ja", fr: "Oui", tr: "Evet", tw: "是", uk: "Так", pl: "Tak") } else { t!("Нет", "No", ja: "いいえ", pt: "Não", zh: "否", es: "No", de: "Nein", fr: "Non", tr: "Hayır", tw: "否", uk: "Ні", pl: "Nie") }.into()),
            (t!("Тип:", "Type:", ja: "種類:", pt: "Tipo:", zh: "类型：", es: "Tipo:", de: "Typ:", fr: "Type\u{00A0}:", tr: "Tür:", tw: "類型：", uk: "Тип:", pl: "Typ:").into(), kind_txt.clone()),
            (t!("Состояние:", "Status:", ar: "الحالة:", ja: "状態:", pt: "Status:", zh: "状态：", cs: "Stav:", es: "Estado:", de: "Status:", fr: "État\u{00A0}:", tr: "Durum:", tw: "狀態：", ko: "상태:", uk: "Стан:", pl: "Stan:").into(), saturation_text(dk.active, dk.ms, dk.queue_len, d.sample.mem_pages_per_sec, d.mem_pct, has_pagefile)),
        ]
    };
    if full {
        if let Some(p) = pool_idx {
            let pt = d.pools.get(p).map_or_else(|| pool_title(""), group_title);
            facts.push((t!("Пул:", "Pool:", ja: "プール:", pt: "Pool:", zh: "存储池：", cs: "Fond:", es: "Grupo:", de: "Pool:", fr: "Pool\u{00A0}:", tr: "Havuz:", tw: "集區：", ko: "풀:", uk: "Пул:", pl: "Pula:").into(), pt));
        }
    }
    PerfItem {
        kind: pool_idx.map_or(PerfKind::Disk(i), |p| PerfKind::PoolMember(p, i)),
        title: title.clone(),
        line1: if info.kind.is_empty() { t!("Локальный диск", "Local disk", ja: "ローカル ディスク", pt: "Disco local", zh: "本地磁盘", es: "Disco local", de: "Lokaler Datenträger", fr: "Disque local", tr: "Yerel disk", tw: "本機磁碟", uk: "Локальний диск", pl: "Dysk lokalny").into() } else { kind_txt },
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
            stats.extend(temp.map(|t| (t!("Температура", "Temperature", ar: "درجة الحرارة", ja: "温度", pt: "Temperatura", zh: "温度", cs: "Teplota", ko: "온도", tw: "溫度", uk: "Температура", es: "Temperatura", fr: "Température", de: "Temperatur", tr: "Sıcaklık", pl: "Temperatura").into(), t)));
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
            (t!("Ёмкость:", "Capacity:", ja: "容量:", pt: "Capacidade:", zh: "容量：", es: "Capacidad:", de: "Kapazität:", fr: "Capacité\u{00A0}:", tr: "Kapasite:", tw: "容量：", uk: "Ємність:", pl: "Pojemność:").into(), gb(pool.capacity)),
            (t!("Форматированный объём:", "Formatted:", ja: "フォーマット済み:", pt: "Formatada:", zh: "已格式化：", es: "Formateado:", de: "Formatiert:", fr: "Formaté\u{00A0}:", tr: "Biçimlendirilmiş:", tw: "已格式化：", uk: "Відформатований обсяг:", pl: "Sformatowano:").into(), gb(pool.capacity)),
            (t!("Свободно:", "Free space:", ja: "空き領域:", pt: "Espaço livre:", zh: "可用空间：", cs: "Volné místo:", es: "Espacio libre:", de: "Freier Speicher:", fr: "Espace libre\u{00A0}:", tr: "Boş alan:", tw: "可用空間：", ko: "사용 가능한 공간:", uk: "Вільно:", pl: "Wolne miejsce:").into(), gb(pool.free)),
            (t!("Тип:", "Type:", ja: "種類:", pt: "Tipo:", zh: "类型：", es: "Tipo:", de: "Typ:", fr: "Type\u{00A0}:", tr: "Tür:", tw: "類型：", uk: "Тип:", pl: "Typ:").into(), model.clone()),
            (t!("Состояние:", "Status:", ar: "الحالة:", ja: "状態:", pt: "Status:", zh: "状态：", cs: "Stav:", es: "Estado:", de: "Status:", fr: "État\u{00A0}:", tr: "Durum:", tw: "狀態：", ko: "상태:", uk: "Стан:", pl: "Stan:").into(), saturation_text(pool.active, pool.ms, pool.queue_len, d.sample.mem_pages_per_sec, d.mem_pct, crate::hw::has_page_file(&pool.letters))),
            (t!("Диски в пуле:", "Member disks:", ja: "メンバー ディスク:", pt: "Discos membros:", zh: "成员磁盘：", cs: "Členské disky:", es: "Discos miembros:", de: "Mitgliedsdatenträger:", fr: "Disques membres\u{00A0}:", tr: "Üye diskler:", tw: "成員磁碟：", ko: "구성원 디스크:", uk: "Диски в пулі:", pl: "Dyski w puli:").into(), summary),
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
    fn only_a_disk_with_a_sensor_shows_a_temperature() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![mk_disk(3, "C:", "NVME", 1000, 12.0), mk_disk(5, "E:", "USB", 32, 0.0)];
        d.disk_temps = std::collections::HashMap::from([(3, 47.0)]); // by disk number, not by place in the list
        let items = perf_items_for(&d, None);
        let (nvme, usb) = (&items[2], &items[3]);
        assert_eq!((nvme.line2.as_str(), usb.line2.as_str()), ("12% (47 °C)", "0%"));
        assert_eq!(nvme.stats.last().unwrap(), &("Температура".to_string(), "47 °C".to_string()));
        assert_eq!((nvme.stats.len(), usb.stats.len()), (7, 6));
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
