//! What the network panel shows on a PC without Wi-Fi: the wired adapter in use, its addresses and its traffic.
use super::*;
use std::net::Ipv4Addr;
use std::sync::{Mutex, atomic::AtomicBool};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, GetIfEntry2, IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};

#[derive(Clone, Default, Debug)]
pub(in crate::fly) struct Cable {
    pub name: String,
    pub speed: u64, // bits a second
    pub ip: Option<Ipv4Addr>,
    pub router: Option<Ipv4Addr>,
    pub dns: Vec<Ipv4Addr>,
    pub total: (u64, u64),         // bytes in and out since the adapter started
    pub rate: Option<(u64, u64)>, // bytes a second in and out; None until there were two readings
}

type Seen = Option<(std::time::Instant, Option<Cable>)>;
static LAST: Mutex<Seen> = Mutex::new(None);

/// The panel is about the cable: there is no Wi-Fi here to switch on.
pub(in crate::fly) fn cable_only() -> bool {
    !crate::quick::has_wifi()
}

/// What a click on the panel can hit: the links at its bottom.
pub(in crate::fly) fn cable_rects(w: i32, h: i32) -> Vec<(RECT, Act)> {
    vec![
        (r(12, h - 44, w - 84, h - 8), Act::Settings("ms-settings:network-ethernet")),
        (r(w - 80, h - 44, w - 12, h - 8), Act::Settings("ms-settings:network-vpn")),
    ]
}

/// The last reading (None: none yet, or a stale one; Some(None): no cable is connected). Asks for the next one, away from
/// the bar's thread, when it is a second old.
pub(in crate::fly) fn cable() -> Option<Option<Cable>> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    let last = LAST.lock().unwrap().clone();
    let age = last.as_ref().map_or(u128::MAX, |l| l.0.elapsed().as_millis());
    if age >= 900 {
        crate::shared::spawn_one(&BUSY, move || {
            if age > 5000 {
                *LAST.lock().unwrap() = None; // the panel was closed: no average over that time
                step();
                std::thread::sleep(std::time::Duration::from_millis(400)); // a rate needs two readings: soon, not in a second
            }
            step();
        });
    }
    last.filter(|_| age <= 5000).map(|l| l.1)
}

fn step() {
    let (now, mut new) = (std::time::Instant::now(), unsafe { read() });
    let mut last = LAST.lock().unwrap();
    if let (Some(n), Some((t, Some(o)))) = (new.as_mut(), last.as_ref()) && o.name == n.name {
        n.rate = Some(rate(o.total, n.total, (now - *t).as_secs_f64()));
    }
    *last = Some((now, new));
    drop(last);
    radios_changed(); // repaints the open panel
}

fn rate(old: (u64, u64), new: (u64, u64), secs: f64) -> (u64, u64) {
    let per_s = |a: u64, b: u64| (b.saturating_sub(a) as f64 / secs.max(0.001)) as u64;
    (per_s(old.0, new.0), per_s(old.1, new.1))
}

unsafe fn v4(a: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    let p = a.lpSockaddr;
    (!p.is_null() && (*p).sa_family == AF_INET).then(|| Ipv4Addr::from((*(p as *const SOCKADDR_IN)).sin_addr.S_un.S_addr.to_ne_bytes()))
}

/// The physical adapter that is up, the one with a router first (virtual switches and VPNs are not cables).
unsafe fn read() -> Option<Cable> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size = 32 * 1024u32;
    let mut buf: Vec<u64> = Vec::new();
    for _ in 0..3 {
        buf.resize(size as usize / 8 + 1, 0);
        match GetAdaptersAddresses(AF_INET as u32, flags, null(), buf.as_mut_ptr().cast(), &mut size) {
            0 => break,
            111 => continue, // ERROR_BUFFER_OVERFLOW: `size` says how much it takes
            _ => return None,
        }
    }
    let mut best: Option<Cable> = None;
    let mut p = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while !p.is_null() {
        let a = &*p;
        p = a.Next;
        let mut row = MIB_IF_ROW2 { InterfaceLuid: a.Luid, ..Default::default() };
        // up, and hardware
        if a.OperStatus != 1 || GetIfEntry2(&mut row) != 0 || row.InterfaceAndOperStatusFlags._bitfield & 1 == 0 { continue; }
        let ip = a.FirstUnicastAddress.as_ref().and_then(|x| v4(&x.Address));
        let router = a.FirstGatewayAddress.as_ref().and_then(|x| v4(&x.Address));
        let (mut dns, mut d) = (vec![], a.FirstDnsServerAddress);
        while let Some(x) = d.as_ref() {
            dns.extend(v4(&x.Address));
            d = x.Next;
        }
        if best.as_ref().is_none_or(|b| b.router.is_none() && router.is_some()) {
            best = Some(Cable { name: wstr(&row.Description), speed: row.ReceiveLinkSpeed, ip, router, dns, total: (row.InOctets, row.OutOctets), rate: None });
        }
    }
    best
}

/// "2.5 Gbps", "100 Mbps".
pub(in crate::fly) fn speed_text(bits: u64) -> String {
    if bits >= 1_000_000_000 { format!("{} Gbps", (bits as f64 / 1e8).round() / 10.0) } else { format!("{} Mbps", bits / 1_000_000) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_speeds_read_as_on_the_box() {
        assert_eq!([2_500_000_000, 1_000_000_000, 10_000_000_000, 100_000_000].map(speed_text), ["2.5 Gbps", "1 Gbps", "10 Gbps", "100 Mbps"]);
    }

    #[test]
    fn a_rate_is_per_second_and_survives_a_reset_counter() {
        assert_eq!(rate((1000, 500), (5000, 700), 2.0), (2000, 100));
        assert_eq!(rate((1000, 500), (0, 500), 1.0), (0, 0));
    }

    #[test]
    #[ignore = "reads this PC's adapter"]
    fn show_this_pc() {
        println!("wifi={} {:?}", crate::quick::has_wifi(), unsafe { read() });
    }
}
