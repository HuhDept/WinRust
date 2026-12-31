//! Signal only. Asking for the full connection on 24H2 also requests location on every poll.
use super::*;
use std::mem::{offset_of, size_of};

// Windows SDK 10.0.26100 wlanapi.h, not in windows-sys 0.61.2. Only the fixed prefix is needed.
const REALTIME_QUALITY: WLAN_INTF_OPCODE = 19;
#[repr(C)]
struct QualityPrefix {
    phy_type: DOT11_PHY_TYPE,
    link_quality: u32,
}

pub(super) fn request(build: u32) -> (WLAN_INTF_OPCODE, usize) {
    // Through Windows 11 23H2. Unknown builds and newer previews take the location-free path.
    if (10240..=22631).contains(&build) {
        (wlan_intf_opcode_current_connection, offset_of!(WLAN_CONNECTION_ATTRIBUTES, wlanAssociationAttributes.wlanSignalQuality))
    } else {
        (REALTIME_QUALITY, offset_of!(QualityPrefix, link_quality))
    }
}

/// The caller supplies a successful WLAN result and the field offset for that request.
pub(super) unsafe fn decode(data: *const u8, size: usize, offset: usize) -> Option<i32> {
    if size.saturating_sub(offset) < size_of::<u32>() {
        return None;
    }
    let value = data.add(offset).cast::<u32>().read_unaligned();
    (value <= 100).then_some(value as i32)
}

// A failed poll still means connected (#174). Keep another adapter's reading, otherwise
// show the lowest bar until the next poll. Never retry with a location-sensitive opcode.
pub(super) fn connected(previous: i32, quality: Option<i32>) -> i32 {
    quality.unwrap_or_else(|| previous.max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8], offset: usize) -> Option<i32> {
        unsafe { decode(bytes.as_ptr(), bytes.len(), offset) }
    }

    #[test]
    fn only_known_legacy_versions_request_connection_details() {
        for build in [10240, 19045, 22000, 22631] {
            let (op, offset) = request(build);
            assert_eq!(op, wlan_intf_opcode_current_connection);
            let mut attrs = WLAN_CONNECTION_ATTRIBUTES::default();
            attrs.wlanAssociationAttributes.wlanSignalQuality = 63;
            let data = std::ptr::from_ref(&attrs).cast();
            assert_eq!(unsafe { decode(data, size_of::<WLAN_CONNECTION_ATTRIBUTES>(), offset) }, Some(63));
        }
        for build in [0, 22632, 26000, 26100, 26300] {
            assert_eq!(request(build), (19, 4));
        }
    }

    #[test]
    fn realtime_signal_needs_a_complete_valid_field() {
        let (_, offset) = request(26100);
        let mut bytes = [0; 8];
        assert_eq!(read(&bytes[..7], offset), None);
        for q in [0u32, 34, 67, 95, 100, 101, u32::MAX] {
            bytes[4..].copy_from_slice(&q.to_ne_bytes());
            assert_eq!(read(&bytes, offset), (q <= 100).then_some(q as i32));
        }
    }

    #[test]
    fn failed_reading_keeps_wifi_and_recovers_on_next_poll() {
        assert_eq!(connected(-1, None), 0);
        assert_eq!(connected(54, None), 54);
        assert_eq!(connected(0, Some(92)), 92);
    }
}
