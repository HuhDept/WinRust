//! What a disk says about its own condition: an NVMe drive in its health log, a SATA disk in the answer to "are you about to
//! fail?", to which Windows adds the disk's SMART table. Neither needs administrator rights.
use super::{parse::u32_at, temperature::{log_page, nvme_health_log, open_awake}};
use std::{mem::{offset_of, size_of}, ptr};
use windows_sys::Win32::{
    Foundation::HANDLE,
    System::{IO::DeviceIoControl, Ioctl::*},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct DriveHealth {
    /// The drive itself says that it is failing, or that it can no longer be relied on.
    pub failing: bool,
    /// Per cent of the writes the maker planned for. Only NVMe drives count it in one common way.
    pub life_left: Option<u8>,
    /// NVMe: how often data could not be read back. A hard disk: its bad sectors.
    pub errors: u64,
    pub hours: Option<u64>,
    /// Bytes, only NVMe: the SATA counter has another unit with each maker.
    pub written: Option<u64>,
}

/// `None`: the disk does not say (USB sticks, virtual disks), or it is spun down, and then it is not asked.
pub fn disk_health(disk_number: u32) -> Option<DriveHealth> {
    let h = open_awake(disk_number)?;
    nvme_health_log(h.0).and_then(|b| parse_nvme(log_page(&b)?)).or_else(|| predict_failure(h.0).and_then(|b| parse_smart(&b)))
}

fn predict_failure(h: HANDLE) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; size_of::<STORAGE_PREDICT_FAILURE>()];
    let mut n = 0u32;
    let ok = unsafe { DeviceIoControl(h, IOCTL_STORAGE_PREDICT_FAILURE, ptr::null(), 0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n, ptr::null_mut()) };
    buf.truncate(n as usize);
    (ok != 0).then_some(buf)
}

fn u64_at(buf: &[u8], off: usize) -> Option<u64> {
    buf.get(off..off + 8)?.try_into().ok().map(u64::from_le_bytes)
}

/// `NVME_HEALTH_INFO_LOG`. The counters have 128 bits; the lower 64 are enough for any drive.
fn parse_nvme(log: &[u8]) -> Option<DriveHealth> {
    const TOO_WARM: u8 = 1 << 1; // passes, and the temperature has a line of its own
    let (warning, used) = (*log.first()?, *log.get(5)?);
    let (units, hours, errors) = (u64_at(log, 48)?, u64_at(log, 128)?, u64_at(log, 160)?);
    // a virtual drive answers with zeros
    (units > 0 || hours > 0).then(|| DriveHealth {
        failing: warning & !TOO_WARM != 0,
        life_left: Some(100 - used.min(100)), // it may count past 100
        errors,
        hours: Some(hours),
        written: Some(units.saturating_mul(512_000)),
    })
}

/// `STORAGE_PREDICT_FAILURE`: the verdict and the SMART table, 30 entries of 12 bytes from byte 2, all bytes adding up to 0.
fn parse_smart(buf: &[u8]) -> Option<DriveHealth> {
    let failing = u32_at(buf, offset_of!(STORAGE_PREDICT_FAILURE, PredictFailure))? != 0;
    let table = buf.get(offset_of!(STORAGE_PREDICT_FAILURE, VendorSpecific)..)?;
    let whole = table.len() == 512 && table.iter().fold(0u8, |sum, b| sum.wrapping_add(*b)) == 0;
    let entries = if whole { &table[2..362] } else { &[] };
    let raw = |id: u8| entries.chunks_exact(12).find(|e| e[0] == id).and_then(|e| u32_at(e, 5));
    // only what turns has a spin-up time: an SSD retires blocks as it wears, that is no damage
    let errors = raw(3).map_or(0, |_| (raw(5).unwrap_or(0) & 0xFFFF) as u64 + raw(197).unwrap_or(0) as u64); // replaced, waiting to be
    let hours = raw(9).map(|h| (h & 0xFF_FFFF) as u64); // some makers keep minutes above it
    (failing || hours.is_some()).then_some(DriveHealth { failing, life_left: None, errors, hours, written: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nvme(warning: u8, used: u8, units: u64, hours: u64, errors: u64) -> Vec<u8> {
        let mut b = vec![0u8; 512];
        (b[0], b[5]) = (warning, used);
        for (at, v) in [(48, units), (128, hours), (160, errors)] {
            b[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        b
    }

    fn smart(failing: u32, entries: &[(u8, u32)]) -> Vec<u8> {
        let mut b = vec![0u8; 516];
        b[..4].copy_from_slice(&failing.to_le_bytes());
        b[4] = 10;
        for (i, (id, raw)) in entries.iter().enumerate() {
            let at = 6 + 12 * i;
            b[at] = *id;
            b[at + 5..at + 9].copy_from_slice(&raw.to_le_bytes());
        }
        b[515] = b[4..515].iter().fold(0u8, |sum, x| sum.wrapping_sub(*x));
        b
    }

    #[test]
    fn an_nvme_drive_tells_its_life_hours_and_writes() {
        let good = DriveHealth { failing: false, life_left: Some(83), errors: 0, hours: Some(15_749), written: Some(64_512_000_000_000) };
        assert_eq!(parse_nvme(&nvme(0, 17, 126_000_000, 15_749, 0)), Some(good));
        assert_eq!(parse_nvme(&nvme(2, 17, 126_000_000, 15_749, 0)), Some(good), "too warm is no damage");
        assert_eq!(parse_nvme(&nvme(4, 17, 126_000_000, 15_749, 3)), Some(DriveHealth { failing: true, errors: 3, ..good }));
        assert_eq!(parse_nvme(&nvme(0, 255, 1, 0, 0)).unwrap().life_left, Some(0));
        assert_eq!(parse_nvme(&nvme(0, 0, u64::MAX, 0, 0)).unwrap().written, Some(u64::MAX));
        assert_eq!(parse_nvme(&nvme(0, 0, 0, 0, 0)), None, "a virtual drive");
        assert!((0..168).all(|n| parse_nvme(&nvme(0, 17, 1, 1, 1)[..n]).is_none()));
    }

    #[test]
    fn a_hard_disk_tells_its_bad_sectors_and_hours() {
        let good = DriveHealth { hours: Some(11_834), ..Default::default() };
        assert_eq!(parse_smart(&smart(0, &[(3, 0), (5, 0), (9, 11_834), (197, 0)])), Some(good));
        assert_eq!(parse_smart(&smart(0, &[(3, 0), (5, 0x0007_0002), (9, 0x2100_2E3A), (197, 8)])), Some(DriveHealth { errors: 10, ..good }));
        assert_eq!(parse_smart(&smart(0, &[(5, 40), (9, 11_834)])), Some(good), "an SSD");
        assert_eq!(parse_smart(&smart(1, &[])), Some(DriveHealth { failing: true, ..Default::default() }));
    }

    #[test]
    fn an_empty_or_broken_table_says_nothing() {
        assert_eq!(parse_smart(&smart(0, &[])), None);
        let mut broken = smart(0, &[(9, 11_834)]);
        broken[300] ^= 1;
        assert_eq!(parse_smart(&broken), None);
        assert!((0..516).all(|n| parse_smart(&smart(0, &[(9, 11_834)])[..n]).is_none()));
    }

    /// Prints what the disks of this PC say: `cargo test -p winrust-common health_of_this_pc -- --nocapture`.
    #[test]
    fn health_of_this_pc_is_plausible_or_unknown() {
        for n in 0..16 {
            if let Ok(d) = super::super::probe_physical_disk(n) {
                let health = disk_health(n);
                eprintln!("disk {n} {}: {health:?}", d.model.unwrap_or_default());
                assert!(health.and_then(|h| h.hours).is_none_or(|h| h < 1_000_000));
            }
        }
        assert_eq!(disk_health(9999), None);
    }
}
