//! The rows of a disk's page about its condition.
use winrust_common::storage::DriveHealth;
use crate::{data::Data, model::dec};

/// Nothing for a disk that does not say.
pub(super) fn facts(d: &Data, disk: u32) -> Vec<(String, String)> {
    let Some(h) = d.disk_health.get(&disk) else { return vec![] };
    let mut out = vec![(tr!("rtaskmgr.health").into(), verdict(h))];
    out.extend(h.hours.map(|n| (tr!("rtaskmgr.power_on_time").into(), trf!("rtaskmgr.hours", n))));
    out.extend(h.written.map(|b| (tr!("rtaskmgr.data_written").into(), trf!("rtaskmgr.tb", dec(b as f64 / 1e12, 1))))); // as the makers count
    out
}

fn verdict(h: &DriveHealth) -> String {
    if h.failing {
        return tr!("rtaskmgr.failing_back_up_your_files").into();
    }
    let life = h.life_left.map(|p| trf!("rtaskmgr.life_left", p));
    if h.errors == 0 {
        return life.unwrap_or_else(|| tr!("rtaskmgr.good").into());
    }
    match life {
        Some(life) => format!("{} · {life}", trf!("rtaskmgr.data_errors", h.errors)),
        None => trf!("rtaskmgr.bad_sectors", h.errors),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_shows_what_it_says_about_itself() {
        let mut d = Data::new(crate::store::Settings::default());
        let nvme = DriveHealth { life_left: Some(83), hours: Some(15_749), written: Some(64_512_000_000_000), ..Default::default() };
        let hdd = DriveHealth { hours: Some(11_834), ..Default::default() };
        let mut rows = |h: DriveHealth| {
            d.disk_health.insert(3, h);
            facts(&d, 3).into_iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>()
        };
        assert_eq!(rows(nvme), ["Здоровье: Осталось 83% ресурса", "Время работы: 15749 ч", "Записано данных: 64,5 ТБ"]);
        assert_eq!(rows(DriveHealth { errors: 2, ..nvme })[0], "Здоровье: ⚠ Ошибки данных: 2 · Осталось 83% ресурса");
        assert_eq!(rows(hdd), ["Здоровье: Хорошее", "Время работы: 11834 ч"]);
        assert_eq!(rows(DriveHealth { errors: 10, ..hdd })[0], "Здоровье: ⚠ Плохие секторы: 10");
        assert_eq!(rows(DriveHealth { failing: true, errors: 10, ..hdd })[0], "Здоровье: ⚠ Диск отказывает, сохраните файлы");
        assert!(facts(&d, 4).is_empty());
    }
}
