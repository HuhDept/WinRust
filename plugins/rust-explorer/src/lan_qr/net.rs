//! Win32 networking helpers for LAN QR transfer: aligned NIC discovery and CSPRNG tokens.
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use windows_sys::Win32::{
    NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    },
    Networking::WinSock::{AF_INET, SOCKADDR_IN},
};
use winrust_common::tr;
use crate::wstr;

const IF_OPER_STATUS_UP: i32 = 1;
const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_WIFI: u32 = 71;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn SystemFunction036(buf: *mut u8, len: u32) -> u8;
}

#[derive(Clone, Debug)]
pub struct NicInfo {
    pub priority: u8,
    pub ip: String,
    pub label: String,
}

pub fn random_token() -> Result<String, String> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut raw = [0u8; 12];
    if unsafe { SystemFunction036(raw.as_mut_ptr(), raw.len() as u32) } == 0 {
        return Err(tr!("rust_explorer.lan_qr_token_failed").into());
    }
    Ok(raw.iter().map(|&b| ALPHABET[(b as usize) % ALPHABET.len()] as char).collect())
}

fn is_ignored_adapter(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    let substrings = [
        "wsl", "vethernet", "vmnet", "virtual", "vmware", "vbox", "docker", "loopback",
        "bluetooth", "hyper-v", "tailscale", "zerotier", "wintun", "clash", "mihomo",
        "sing-box", "metacube", "utun",
    ];
    if substrings.iter().any(|k| low.contains(k)) {
        return true;
    }
    low.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| matches!(tok, "tap" | "tun" | "tun0" | "tun1"))
}

fn is_usable_lan_ip(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !ip.is_loopback() && !ip.is_unspecified() && !(a == 169 && b == 254) && !(a == 198 && (b == 18 || b == 19))
}

fn hotspot_word() -> &'static str {
    tr!("rust_explorer.lan_qr_hotspot")
}

pub fn local_fallback_nic() -> NicInfo {
    let local = tr!("rust_explorer.lan_qr_local");
    NicInfo { priority: 0, ip: "127.0.0.1".into(), label: format!("127.0.0.1 ({local})") }
}

fn score_nic(ip: Ipv4Addr, if_type: u32, name: &str) -> NicInfo {
    let [a, b, c, _] = ip.octets();
    let ip_s = ip.to_string();
    let low = name.to_ascii_lowercase();
    let (priority, label) = if (a == 192 && b == 168 && c == 43) || (a == 172 && b == 20 && c == 10) {
        (100, format!("{ip_s} ({})", hotspot_word()))
    } else if a == 192 && b == 168 && c == 137 {
        (90, format!("{ip_s} ({})", hotspot_word()))
    } else if if_type == IF_TYPE_WIFI || low.contains("wlan") || low.contains("wi-fi") || low.contains("wifi") {
        (80, format!("{ip_s} (WLAN)"))
    } else if if_type == IF_TYPE_ETHERNET {
        (50, format!("{ip_s} ({name})"))
    } else {
        (20, format!("{ip_s} ({name})"))
    };
    NicInfo { priority, ip: ip_s, label }
}

pub fn discover_lan_nics() -> Vec<NicInfo> {
    let mut found: Vec<NicInfo> = Vec::new();
    unsafe {
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut sz = 16 * 1024u32;
        // 8-byte aligned storage for IP_ADAPTER_ADDRESSES_LH on x64 and ARM64
        let mut buf = vec![0u64; (sz as usize).div_ceil(8)];
        let mut r = GetAdaptersAddresses(AF_INET as u32, flags, std::ptr::null_mut(), buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(), &mut sz);
        if r == 111 {
            buf.resize((sz as usize).div_ceil(8), 0);
            r = GetAdaptersAddresses(AF_INET as u32, flags, std::ptr::null_mut(), buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(), &mut sz);
        }
        if r == 0 {
            let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            while !cur.is_null() {
                let ad = &*cur;
                if ad.OperStatus == IF_OPER_STATUS_UP {
                    let (friendly, desc) = (wstr(ad.FriendlyName), wstr(ad.Description));
                    if !is_ignored_adapter(&friendly) && !is_ignored_adapter(&desc) {
                        let mut ua = ad.FirstUnicastAddress;
                        while !ua.is_null() {
                            let sa = (*ua).Address.lpSockaddr;
                            if !sa.is_null() && (*sa).sa_family == AF_INET {
                                let sin = &*(sa as *const SOCKADDR_IN);
                                let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.S_un.S_addr));
                                if is_usable_lan_ip(ip) {
                                    let ip_s = ip.to_string();
                                    if !found.iter().any(|n| n.ip == ip_s) {
                                        found.push(score_nic(ip, ad.IfType, &friendly));
                                    }
                                }
                            }
                            ua = (*ua).Next;
                        }
                    }
                }
                cur = ad.Next;
            }
        }
    }
    found.sort_by(|a, b| b.priority.cmp(&a.priority));
    if !found.is_empty() { return found; }
    // UDP connect sends no packets; it only asks the OS routing table for the default outbound IPv4.
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0")
        && sock.connect("192.0.2.1:80").is_ok()
        && let Ok(SocketAddr::V4(v4)) = sock.local_addr()
        && is_usable_lan_ip(*v4.ip())
    {
        let ip = v4.ip().to_string();
        return vec![NicInfo { priority: 10, label: format!("{ip} (LAN)"), ip }];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignored_adapter_filters_virtual_and_vpn_without_false_positives() {
        assert!(is_ignored_adapter("vEthernet (WSL)"));
        assert!(is_ignored_adapter("Tailscale Tunnel"));
        assert!(is_ignored_adapter("TAP-Windows Adapter V9"));
        assert!(is_ignored_adapter("Clash MetaCubeX"));
        assert!(is_ignored_adapter("Wintun Userspace Tunnel"));
        assert!(!is_ignored_adapter("Wi-Fi"));
        assert!(!is_ignored_adapter("Ethernet"));
        assert!(!is_ignored_adapter("Intel Metal Gigabit"));
        assert!(!is_ignored_adapter("Saturn LAN Adapter"));
    }

    #[test]
    fn usable_lan_ip_rejects_loopback_unspecified_link_local_and_benchmark() {
        assert!(is_usable_lan_ip(Ipv4Addr::new(192, 168, 1, 25)));
        assert!(is_usable_lan_ip(Ipv4Addr::new(10, 0, 0, 5)));
        assert!(!is_usable_lan_ip(Ipv4Addr::new(127, 0, 0, 1)));
        assert!(!is_usable_lan_ip(Ipv4Addr::new(0, 0, 0, 0)));
        assert!(!is_usable_lan_ip(Ipv4Addr::new(169, 254, 12, 34)));
        assert!(!is_usable_lan_ip(Ipv4Addr::new(198, 18, 0, 1)));
    }

    #[test]
    fn score_nic_prioritizes_hotspot_over_wifi_over_ethernet() {
        let hs = score_nic(Ipv4Addr::new(192, 168, 43, 10), IF_TYPE_WIFI, "Wi-Fi");
        let win_hs = score_nic(Ipv4Addr::new(192, 168, 137, 1), IF_TYPE_WIFI, "Local Area Connection* 1");
        let wifi = score_nic(Ipv4Addr::new(192, 168, 1, 50), IF_TYPE_WIFI, "Localized Adapter");
        let eth = score_nic(Ipv4Addr::new(192, 168, 1, 51), IF_TYPE_ETHERNET, "Ethernet");
        assert!(hs.priority > win_hs.priority);
        assert!(win_hs.priority > wifi.priority);
        assert!(wifi.priority > eth.priority);
        assert!(wifi.label.ends_with("(WLAN)"));
    }

    #[test]
    fn random_token_generates_12_char_alphanumeric_tokens() {
        let a = random_token().unwrap();
        let b = random_token().unwrap();
        assert_eq!(a.len(), 12);
        assert_eq!(b.len(), 12);
        assert_ne!(a, b);
    }
}
