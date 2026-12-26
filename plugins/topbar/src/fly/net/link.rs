//! The connection in use: its name, speed and address, and how fast the router answers.

use super::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

#[derive(Clone, Default, PartialEq)]
pub(in crate::fly) struct LinkInfo {
    pub(in crate::fly) name: String, // "" while nothing is connected
    pub(in crate::fly) wifi: bool,
    pub(in crate::fly) bits: u64, // a second
    pub(in crate::fly) ip: String,
    pub(in crate::fly) ping: Option<u32>, // ms, to the router
}

static LAST: Mutex<Option<LinkInfo>> = Mutex::new(None);

pub(super) fn last() -> LinkInfo { LAST.lock().unwrap().clone().unwrap_or_default() }

/// Looks again on a worker: the router may take its time to answer.
pub(super) fn ask() {
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    crate::shared::spawn_one(&BUSY, || {
        let (mut now, router) = unsafe { read() }.unwrap_or_default();
        if router != 0 {
            now.ping = last().ping.filter(|_| last().ip == now.ip); // the old answer until the new one is there
            *LAST.lock().unwrap() = Some(now.clone());
            now.ping = unsafe { ping(router) };
        }
        *LAST.lock().unwrap() = Some(now);
    });
}

fn dotted(ip: u32) -> String { ip.to_ne_bytes().map(|b| b.to_string()).join(".") }

/// The IPv4 address in a socket address, as it lies in memory.
unsafe fn v4(a: &windows_sys::Win32::Networking::WinSock::SOCKET_ADDRESS) -> Option<u32> {
    let s = a.lpSockaddr as *const SOCKADDR_IN;
    (!s.is_null() && (*s).sin_family == AF_INET).then(|| (*s).sin_addr.S_un.S_addr)
}

/// The adapter that leads out, and its router's address.
unsafe fn read() -> Option<(LinkInfo, u32)> {
    let mut size = 32 * 1024u32;
    let mut buf: Vec<u64> = Vec::new();
    loop {
        buf.resize(size as usize / 8 + 1, 0);
        let got = GetAdaptersAddresses(AF_INET as u32, GAA_FLAG_INCLUDE_GATEWAYS, null(), buf.as_mut_ptr() as *mut _, &mut size);
        if got == 0 { break; }
        if got != 111 || size as usize <= buf.len() * 8 - 8 { return None; } // ERROR_BUFFER_OVERFLOW: once more with room
    }
    let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    let mut best: Option<(u32, LinkInfo, u32)> = None;
    while let Some(ad) = a.as_ref() {
        a = ad.Next;
        let router = ad.FirstGatewayAddress.as_ref().and_then(|g| v4(&g.Address));
        let ip = ad.FirstUnicastAddress.as_ref().and_then(|u| v4(&u.Address));
        let (Some(router), Some(ip), 1) = (router, ip, ad.OperStatus) else { continue };
        if best.as_ref().is_some_and(|b| b.0 <= ad.Ipv4Metric) { continue; }
        let mut n = 0;
        while !ad.FriendlyName.is_null() && *ad.FriendlyName.add(n) != 0 { n += 1; }
        let name = if n == 0 { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(ad.FriendlyName, n)) };
        let info = LinkInfo { name, wifi: ad.IfType == IF_TYPE_IEEE80211, bits: ad.ReceiveLinkSpeed, ip: dotted(ip), ping: None };
        best = Some((ad.Ipv4Metric, info, router));
    }
    let (_, mut info, router) = best?;
    // the network's own name rather than the adapter's
    use windows::Networking::Connectivity::NetworkInformation;
    if info.wifi && let Ok(n) = NetworkInformation::GetInternetConnectionProfile().and_then(|p| p.ProfileName()) && !n.is_empty() {
        info.name = n.to_string();
    }
    Some((info, router))
}

/// One small packet to the router and back, in ms.
unsafe fn ping(to: u32) -> Option<u32> {
    let h = IcmpCreateFile();
    if h == INVALID_HANDLE_VALUE { return None; }
    let (ask, mut back) = ([0u8; 8], [0u64; 32]);
    let n = IcmpSendEcho(h, to, ask.as_ptr() as _, 8, null(), back.as_mut_ptr() as _, size_of_val(&back) as u32, 800);
    IcmpCloseHandle(h);
    let r = &*(back.as_ptr() as *const ICMP_ECHO_REPLY);
    (n > 0 && r.Status == 0).then_some(r.RoundTripTime)
}

pub(super) fn sample() {
    *LAST.lock().unwrap() = Some(LinkInfo { name: "Home Wi-Fi".into(), wifi: true, bits: 866_000_000, ip: "192.168.1.20".into(), ping: Some(3) });
}

#[test]
fn an_address_reads_from_left_to_right() {
    assert_eq!(dotted(u32::from_ne_bytes([192, 168, 1, 20])), "192.168.1.20");
}

#[test]
#[ignore = "reads this PC's network and pings its router"]
fn live_link() {
    let got = unsafe { read() };
    let (info, router) = got.expect("no network");
    println!("speed known {}, address {}, name {}, ping {:?}", info.bits > 0, info.ip.contains('.'), !info.name.is_empty(), unsafe { ping(router) });
    assert!(info.ip.contains('.'));
}
