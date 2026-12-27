//! Physical disks from `PhysicalDisk(*)` ("0 C:", "1 D: E:" and `_Total`) enriched with
//! differential `IOCTL_DISK_PERFORMANCE` telemetry and clean PDH fallback.
use super::{*, disk_ioctl::{DiskDelta, DiskIoctlSampler}};

pub(super) struct PdhDiskArrays {
    pub idle: Vec<(String, f64)>,
    pub rd: Vec<(String, f64)>,
    pub wr: Vec<(String, f64)>,
    pub lat: Vec<(String, f64)>,
    pub queue: Vec<(String, f64)>,
    pub split: Vec<(String, f64)>,
}

/// Active time: the share of the time in which the disk had something to do. `% Disk Time` is not that: it is the average
/// queue length times 100, so several requests at once made a half busy disk look like 80 or 100%.
fn active(idle: f64) -> f32 {
    (100.0 - idle).clamp(0.0, 100.0) as f32
}

pub(super) fn fold(pdh: PdhDiskArrays, ioctl: &mut DiskIoctlSampler, s: &mut Sample) {
    fold_with(pdh, |num| ioctl.sample_disk(num), s);
    let live: Vec<u32> = s.disks.iter().map(|d| d.number).collect();
    ioctl.retain_disks(&live);
}

fn fold_with(pdh: PdhDiskArrays, mut sample_ioctl: impl FnMut(u32) -> Option<DiskDelta>, s: &mut Sample) {
    let [rd, wr, lat, queue, split] = [pdh.rd, pdh.wr, pdh.lat, pdh.queue, pdh.split].map(|v| v.into_iter().collect::<HashMap<String, f64>>());
    for (name, idle) in pdh.idle {
        let (num, letters) = name.split_once(' ').unwrap_or((&name, ""));
        let Ok(number) = num.parse::<u32>() else { continue }; // _Total
        let sample = if let Some(d) = sample_ioctl(number) {
            DiskSample {
                number,
                letters: letters.to_string(),
                active: d.active_pct,
                idle_pct: d.idle_pct,
                rd: d.rd_bps,
                wr: d.wr_bps,
                ms: (d.avg_sec_per_transfer * 1000.0) as f32,
                queue_len: d.avg_queue_length as f32,
                split_io: d.split_io_per_sec as f32,
            }
        } else {
            DiskSample {
                number,
                letters: letters.to_string(),
                active: active(idle),
                idle_pct: idle.clamp(0.0, 100.0) as f32,
                rd: rd.get(&name).copied().unwrap_or(0.0),
                wr: wr.get(&name).copied().unwrap_or(0.0),
                ms: (lat.get(&name).copied().unwrap_or(0.0) * 1000.0) as f32,
                queue_len: queue.get(&name).copied().unwrap_or(0.0).max(0.0) as f32,
                split_io: split.get(&name).copied().unwrap_or(0.0).max(0.0) as f32,
            }
        };
        s.disks.push(sample);
    }
    s.disks.sort_by_key(|d| d.number);
    // the busiest disk, not the average of `_Total`: an idle second disk must not hide one that is full
    s.disk_active = s.disks.iter().map(|d| d.active).fold(0.0, f32::max);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(v: &[(&str, f64)]) -> Vec<(String, f64)> {
        v.iter().map(|(n, x)| (n.to_string(), *x)).collect()
    }

    #[test]
    fn active_time_is_what_is_left_of_the_idle_time() {
        assert_eq!([48.75, 0.0, 100.0].map(active), [51.25, 100.0, 0.0]);
        assert_eq!([100.4, -0.3].map(active), [0.0, 100.0]); // the counter overshoots a little
    }

    #[test]
    fn the_busiest_disk_is_the_total() {
        let mut s = Sample::default();
        fold_with(
            PdhDiskArrays {
                idle: pairs(&[("1 D: E:", 100.0), ("0 C:", 10.0), ("_Total", 55.0), ("2", 60.0)]),
                rd: pairs(&[("0 C:", 5e6), ("_Total", 5e6)]),
                wr: pairs(&[("1 D: E:", 7.0)]),
                lat: pairs(&[("0 C:", 0.004)]),
                queue: pairs(&[("0 C:", 1.75)]),
                split: pairs(&[("0 C:", 3.5)]),
            },
            |_| None,
            &mut s,
        );
        assert_eq!(s.disk_active, 90.0);
        let got: Vec<_> = s.disks.iter().map(|d| (d.number, d.letters.as_str(), d.active, d.idle_pct, d.rd, d.wr, d.ms, d.queue_len, d.split_io)).collect();
        assert_eq!(got, [
            (0, "C:", 90.0, 10.0, 5e6, 0.0, 4.0, 1.75, 3.5),
            (1, "D: E:", 0.0, 100.0, 0.0, 7.0, 0.0, 0.0, 0.0),
            (2, "", 40.0, 60.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        ]);
    }

    #[test]
    fn ioctl_delta_overrides_pdh_and_none_falls_back_cleanly() {
        let mut s = Sample::default();
        fold_with(
            PdhDiskArrays {
                idle: pairs(&[("0 C:", 50.0), ("1 D:", 80.0)]),
                rd: pairs(&[("0 C:", 1.0), ("1 D:", 2.0)]),
                wr: pairs(&[("0 C:", 3.0), ("1 D:", 4.0)]),
                lat: pairs(&[("0 C:", 0.001), ("1 D:", 0.009)]),
                queue: pairs(&[("0 C:", 0.1), ("1 D:", 0.4)]),
                split: pairs(&[("0 C:", 0.0), ("1 D:", 2.0)]),
            },
            |num| {
                (num == 0).then_some(DiskDelta {
                    rd_bps: 20e6,
                    wr_bps: 10e6,
                    avg_sec_per_transfer: 0.032,
                    avg_queue_length: 3.25,
                    idle_pct: 12.0,
                    active_pct: 88.0,
                    split_io_per_sec: 14.5,
                    transfers: 100,
                })
            },
            &mut s,
        );
        assert_eq!(s.disk_active, 88.0);
        assert_eq!((s.disks[0].active, s.disks[0].idle_pct, s.disks[0].ms, s.disks[0].queue_len, s.disks[0].split_io), (88.0, 12.0, 32.0, 3.25, 14.5));
        assert_eq!((s.disks[1].active, s.disks[1].idle_pct, s.disks[1].ms, s.disks[1].queue_len, s.disks[1].split_io), (20.0, 80.0, 9.0, 0.4, 2.0));
    }

    #[test]
    fn no_counters_mean_no_load() {
        let mut s = Sample::default();
        fold_with(PdhDiskArrays { idle: vec![], rd: vec![], wr: vec![], lat: vec![], queue: vec![], split: vec![] }, |_| None, &mut s);
        assert!(s.disks.is_empty() && s.disk_active == 0.0);
    }
}
