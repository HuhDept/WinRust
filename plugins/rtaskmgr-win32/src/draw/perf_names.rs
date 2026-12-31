//! What the Performance page calls disks and network connections.

/// Название подключения по имени адаптера: «Wi-Fi», «Ethernet», «Bluetooth» …
pub fn conn_name(adapter: &str) -> &'static str {
    let l = adapter.to_lowercase();
    if l.contains("wi-fi") || l.contains("wifi") || l.contains("wireless") || l.contains("wlan") || l.contains("802.11") {
        "Wi-Fi"
    } else if l.contains("bluetooth") {
        "Bluetooth"
    } else if l.contains("vmware") || l.contains("virtual") || l.contains("hyper-v") || l.contains("vethernet") || l.contains("vpn") || l.contains("tap-") || l.contains("tunnel") {
        tr!("rtaskmgr.virtual_adapter")
    } else {
        "Ethernet"
    }
}

/// "Disk 0 (C:)". A disk without a letter, of another system or not formatted, has nothing to put in the brackets.
pub(super) fn disk_title(number: u32, letters: &str) -> String {
    let mut title = trf!("rtaskmgr.disk", number, letters);
    if letters.is_empty() { title.truncate(title.trim_end_matches([' ', '(', ')', '（', '）']).len()); }
    title
}

/// "Pool (H:)" across all UI languages; drops the brackets when the pool has no drive letter.
pub(super) fn pool_title(letters: &str) -> String {
    let mut title = trf!("rtaskmgr.pool_2", letters);
    if letters.is_empty() { title.truncate(title.trim_end_matches([' ', '(', ')', '（', '）']).len()); }
    title
}
