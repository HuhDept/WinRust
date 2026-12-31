//! Pure IPv4 assignment parsing, validation, CLI encoding, and netsh planning.

use super::Adapter;
pub(crate) use super::ip_apply::{
    address_text, choose_mode, manual_prefill, mode_choices, mode_text, run_cli, submit_manual,
};
use std::net::{Ipv4Addr, Ipv6Addr};
use winrust_common::ipv4_backup::{SavedIpv4Mode, netsh_set_address_args, prefix_to_mask};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpMode {
    Automatic,
    Manual,
}

impl IpMode {
    pub const ALL: [Self; 2] = [Self::Automatic, Self::Manual];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ipv4Config {
    Dhcp,
    Static { addr: Ipv4Addr, prefix: u8, gateway: Option<Ipv4Addr> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpError {
    Empty,
    Ipv6Unsupported,
    InvalidAddress,
    MissingPrefix,
    NetmaskNotPrefix,
    InvalidPrefix,
    ReservedAddress,
    NotHostAddress,
    InvalidGateway,
    ReservedGateway,
    GatewayEqualsIp,
    GatewayOutsideSubnet,
    TooManyGateways,
}

impl IpError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Empty => tr!("rust_settings.enter_ipv4_prefix_e_g_192_168_1_50_24"),
            Self::Ipv6Unsupported => tr!("rust_settings.ipv4_only_manual_ipv6_is_not_supported"),
            Self::InvalidAddress => tr!("rust_settings.not_a_valid_ipv4_address"),
            Self::MissingPrefix => tr!("rust_settings.include_a_prefix_length_e_g_192_168_1_50"),
            Self::NetmaskNotPrefix => tr!("rust_settings.use_a_prefix_length_like_24_not_a_subnet"),
            Self::InvalidPrefix => tr!("rust_settings.prefix_length_must_be_between_1_and_30"),
            Self::ReservedAddress => tr!("rust_settings.reserved_loopback_link_local_or_multicas"),
            Self::NotHostAddress => tr!("rust_settings.address_cannot_be_the_network_or_broadca"),
            Self::InvalidGateway => tr!("rust_settings.not_a_valid_ipv4_gateway_address"),
            Self::ReservedGateway => tr!("rust_settings.gateway_cannot_be_a_reserved_loopback_li"),
            Self::GatewayEqualsIp => tr!("rust_settings.gateway_cannot_be_the_same_as_the_ipv4_a"),
            Self::GatewayOutsideSubnet => tr!("rust_settings.gateway_must_be_a_host_address_in_the_sa"),
            Self::TooManyGateways => tr!("rust_settings.specify_at_most_one_gateway"),
        }
    }
}

pub fn mode_label(mode: IpMode) -> &'static str {
    match mode {
        IpMode::Automatic => tr!("rust_settings.automatic_dhcp_2"),
        IpMode::Manual => tr!("rust_settings.manual"),
    }
}

pub fn mode_choice_labels() -> Vec<String> {
    IpMode::ALL.iter().map(|&m| mode_label(m).into()).collect()
}

pub fn detect_mode(ad: &Adapter) -> IpMode {
    if ad.dhcp { IpMode::Automatic } else { IpMode::Manual }
}

/// Rejects 0.0.0.0/8, loopback 127.0.0.0/8, APIPA 169.254.0.0/16, multicast/reserved/broadcast >= 224.0.0.0.
pub fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    a == 0 || a == 127 || (a == 169 && b == 254) || a >= 224
}

fn is_dotted_netmask(ip: Ipv4Addr) -> bool {
    let v = u32::from(ip);
    v != 0 && (!v).checked_add(1).is_some_and(u32::is_power_of_two)
}

pub fn validate_static(addr: Ipv4Addr, prefix: u8, gateway: Option<Ipv4Addr>) -> Result<Ipv4Config, IpError> {
    let mask = prefix_to_mask(prefix).ok_or(IpError::InvalidPrefix)?;
    if is_forbidden_ipv4(addr) {
        return Err(IpError::ReservedAddress);
    }
    let (m, ip_u) = (u32::from(mask), u32::from(addr));
    let (net, bcast) = (ip_u & m, (ip_u & m) | !m);
    if ip_u == net || ip_u == bcast {
        return Err(IpError::NotHostAddress);
    }
    if let Some(gw) = gateway {
        if is_forbidden_ipv4(gw) {
            return Err(IpError::ReservedGateway);
        }
        let gw_u = u32::from(gw);
        if gw_u == ip_u {
            return Err(IpError::GatewayEqualsIp);
        }
        if (gw_u & m) != net || gw_u == net || gw_u == bcast {
            return Err(IpError::GatewayOutsideSubnet);
        }
    }
    Ok(Ipv4Config::Static { addr, prefix, gateway })
}

fn parse_gateway(token: &str) -> Result<Ipv4Addr, IpError> {
    if token.parse::<Ipv6Addr>().is_ok() {
        return Err(IpError::Ipv6Unsupported);
    }
    token.parse::<Ipv4Addr>().map_err(|_| IpError::InvalidGateway)
}

/// Parses manual IPv4 prompt input: `IP/prefix[, gateway]` (or `IP prefix [gateway]`).
pub fn parse_ip_input(raw: &str) -> Result<Ipv4Config, IpError> {
    let tokens: Vec<&str> = raw.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|s| !s.is_empty()).collect();
    if tokens.is_empty() {
        return Err(IpError::Empty);
    }
    if let Some((ip_s, pfx_s)) = tokens[0].split_once('/') {
        if tokens.len() > 2 {
            return Err(IpError::TooManyGateways);
        }
        if ip_s.parse::<Ipv6Addr>().is_ok() {
            return Err(IpError::Ipv6Unsupported);
        }
        let addr: Ipv4Addr = ip_s.parse().map_err(|_| IpError::InvalidAddress)?;
        if pfx_s.is_empty() {
            return Err(IpError::MissingPrefix);
        }
        if let Ok(mask_ip) = pfx_s.parse::<Ipv4Addr>() {
            return Err(if is_dotted_netmask(mask_ip) { IpError::NetmaskNotPrefix } else { IpError::InvalidPrefix });
        }
        let prefix: u8 = pfx_s.parse().map_err(|_| IpError::InvalidPrefix)?;
        let gateway = tokens.get(1).map(|g| parse_gateway(g)).transpose()?;
        return validate_static(addr, prefix, gateway);
    }
    if tokens[0].parse::<Ipv6Addr>().is_ok() {
        return Err(IpError::Ipv6Unsupported);
    }
    let addr: Ipv4Addr = tokens[0].parse().map_err(|_| IpError::InvalidAddress)?;
    match tokens.len() {
        1 => Err(IpError::MissingPrefix),
        2 | 3 => {
            let pfx_s = tokens[1].strip_prefix('/').unwrap_or(tokens[1]);
            if let Ok(second_ip) = pfx_s.parse::<Ipv4Addr>() {
                return Err(if is_dotted_netmask(second_ip) {
                    IpError::NetmaskNotPrefix
                } else {
                    IpError::MissingPrefix
                });
            }
            let prefix: u8 = pfx_s.parse().map_err(|_| IpError::InvalidPrefix)?;
            let gateway = tokens.get(2).map(|g| parse_gateway(g)).transpose()?;
            validate_static(addr, prefix, gateway)
        }
        _ => Err(IpError::TooManyGateways),
    }
}

/// Extracts the adapter's current valid IPv4 host address, prefix, and in-subnet gateway.
pub fn current_ipv4_tuple(ad: &Adapter) -> Option<(Ipv4Addr, u8, Option<Ipv4Addr>)> {
    let &(addr, prefix) = ad.ipv4.iter().find(|&&(ip, p)| prefix_to_mask(p).is_some() && !is_forbidden_ipv4(ip))?;
    let gateway = ad
        .gateway
        .iter()
        .filter_map(|g| g.parse::<Ipv4Addr>().ok())
        .find(|&gw| validate_static(addr, prefix, Some(gw)).is_ok());
    Some((addr, prefix, gateway))
}

/// Formats prefill text for the Manual IPv4 prompt from the adapter's current IPv4 and gateway.
pub fn format_ip_input(ad: &Adapter) -> String {
    let Some((addr, prefix, gateway)) = current_ipv4_tuple(ad) else {
        return String::new();
    };
    match gateway {
        Some(gw) => format!("{addr}/{prefix}, {gw}"),
        None => format!("{addr}/{prefix}"),
    }
}

pub fn to_saved_mode(config: &Ipv4Config) -> SavedIpv4Mode {
    match *config {
        Ipv4Config::Dhcp => SavedIpv4Mode::Dhcp,
        Ipv4Config::Static { addr, prefix, gateway } => SavedIpv4Mode::Static { addr, prefix, gateway },
    }
}

pub fn plan_netsh_args(if_index: u32, config: &Ipv4Config) -> Option<Vec<String>> {
    if if_index == 0 {
        return None;
    }
    netsh_set_address_args(&if_index.to_string(), to_saved_mode(config))
}

/// Encodes `--set-ip` helper CLI arguments: `--set-ip <if_index> dhcp|<ip>/<prefix> [gateway]`.
pub fn encode_cli(if_index: u32, config: &Ipv4Config) -> Vec<String> {
    let mut out = vec!["--set-ip".into(), if_index.to_string()];
    match config {
        Ipv4Config::Dhcp => out.push("dhcp".into()),
        Ipv4Config::Static { addr, prefix, gateway } => {
            out.push(format!("{addr}/{prefix}"));
            if let Some(gw) = gateway {
                out.push(gw.to_string());
            }
        }
    }
    out
}

/// Validates and parses `--set-ip` helper CLI arguments (`args` after `--set-ip`).
pub fn parse_cli(args: &[String]) -> Option<(u32, Ipv4Config)> {
    let if_index: u32 = args.first()?.parse().ok().filter(|&n| n > 0)?;
    if args.len() == 2 && args[1] == "dhcp" {
        return Some((if_index, Ipv4Config::Dhcp));
    }
    if matches!(args.len(), 2 | 3) && args[1].contains('/') {
        let joined = args[1..].join(" ");
        return parse_ip_input(&joined).ok().map(|cfg| (if_index, cfg));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_adapter(dhcp: bool, ipv4: Vec<(Ipv4Addr, u8)>, gateway: Vec<&str>) -> Adapter {
        Adapter {
            name: "Ethernet".into(), desc: String::new(), guid: "{00000000-0000-0000-0000-000000000001}".into(),
            if_index: 5, ipv6_if_index: 5, wifi: false, up: true, speed: 1_000_000_000,
            ipv4, ipv6: vec![], gateway: gateway.into_iter().map(str::to_string).collect(),
            dns: vec![], static_dns: vec![], mac: String::new(), traffic: (0, 0), dhcp, internet: Some(true),
        }
    }

    #[test]
    fn parse_valid_static_with_and_without_gateway() {
        assert_eq!(
            parse_ip_input("192.168.1.50/24, 192.168.1.1"),
            Ok(Ipv4Config::Static { addr: Ipv4Addr::new(192, 168, 1, 50), prefix: 24, gateway: Some(Ipv4Addr::new(192, 168, 1, 1)) })
        );
        assert_eq!(
            parse_ip_input("10.0.0.10/16"),
            Ok(Ipv4Config::Static { addr: Ipv4Addr::new(10, 0, 0, 10), prefix: 16, gateway: None })
        );
        assert_eq!(
            parse_ip_input("172.16.0.5 24 172.16.0.1"),
            Ok(Ipv4Config::Static { addr: Ipv4Addr::new(172, 16, 0, 5), prefix: 24, gateway: Some(Ipv4Addr::new(172, 16, 0, 1)) })
        );
        assert_eq!(
            parse_ip_input("192.168.1.50 /24 192.168.1.1"),
            Ok(Ipv4Config::Static { addr: Ipv4Addr::new(192, 168, 1, 50), prefix: 24, gateway: Some(Ipv4Addr::new(192, 168, 1, 1)) })
        );
    }

    #[test]
    fn rejects_netmask_and_invalid_prefix() {
        assert_eq!(parse_ip_input("192.168.1.50/255.255.255.0"), Err(IpError::NetmaskNotPrefix));
        assert_eq!(parse_ip_input("192.168.1.50 255.255.255.0"), Err(IpError::NetmaskNotPrefix));
        assert_eq!(parse_ip_input("192.168.1.50, 255.255.255.0, 192.168.1.1"), Err(IpError::NetmaskNotPrefix));
        assert_eq!(parse_ip_input("192.168.1.50/192.168.1.1"), Err(IpError::InvalidPrefix));
        assert_eq!(parse_ip_input("192.168.1.50/"), Err(IpError::MissingPrefix));
        assert_eq!(parse_ip_input("192.168.1.50/0"), Err(IpError::InvalidPrefix));
        assert_eq!(parse_ip_input("192.168.1.50/31"), Err(IpError::InvalidPrefix));
        assert_eq!(parse_ip_input("192.168.1.50/32"), Err(IpError::InvalidPrefix));
        assert_eq!(parse_ip_input("192.168.1.50"), Err(IpError::MissingPrefix));
        assert_eq!(parse_ip_input("192.168.1.50 192.168.1.1"), Err(IpError::MissingPrefix));
        assert_eq!(parse_ip_input("192.168.1.50 192.168.1.1 192.168.1.2"), Err(IpError::MissingPrefix));
    }

    #[test]
    fn rejects_forbidden_network_broadcast_and_bad_gateway() {
        assert_eq!(parse_ip_input("0.0.0.0/24"), Err(IpError::ReservedAddress));
        assert_eq!(parse_ip_input("0.1.2.3/24"), Err(IpError::ReservedAddress));
        assert_eq!(parse_ip_input("127.0.0.1/8"), Err(IpError::ReservedAddress));
        assert_eq!(parse_ip_input("169.254.1.2/16"), Err(IpError::ReservedAddress));
        assert_eq!(parse_ip_input("224.0.0.1/24"), Err(IpError::ReservedAddress));
        assert_eq!(parse_ip_input("255.255.255.255/24"), Err(IpError::ReservedAddress));
        assert_eq!(parse_ip_input("192.168.1.0/24"), Err(IpError::NotHostAddress));
        assert_eq!(parse_ip_input("192.168.1.255/24"), Err(IpError::NotHostAddress));
        assert_eq!(parse_ip_input("192.168.1.50/24, 192.168.1.50"), Err(IpError::GatewayEqualsIp));
        assert_eq!(parse_ip_input("192.168.1.50/24, 192.168.2.1"), Err(IpError::GatewayOutsideSubnet));
        assert_eq!(parse_ip_input("192.168.1.50/24, 192.168.1.0"), Err(IpError::GatewayOutsideSubnet));
        assert_eq!(parse_ip_input("192.168.1.50/24, 192.168.1.255"), Err(IpError::GatewayOutsideSubnet));
        assert_eq!(parse_ip_input("192.168.1.50/24, 192.168.1.1, 192.168.1.2"), Err(IpError::TooManyGateways));
        assert_eq!(parse_ip_input("2001:db8::1/64"), Err(IpError::Ipv6Unsupported));
        assert_eq!(parse_ip_input("192.168.1.50/24, fe80::1"), Err(IpError::Ipv6Unsupported));
    }

    #[test]
    fn cli_roundtrip_and_strict_validation() {
        let dhcp = encode_cli(5, &Ipv4Config::Dhcp);
        assert_eq!(parse_cli(&dhcp[1..]), Some((5, Ipv4Config::Dhcp)));

        let cfg = Ipv4Config::Static { addr: Ipv4Addr::new(192, 168, 1, 50), prefix: 24, gateway: Some(Ipv4Addr::new(192, 168, 1, 1)) };
        let stat = encode_cli(5, &cfg);
        assert_eq!(parse_cli(&stat[1..]), Some((5, cfg)));

        assert_eq!(parse_cli(&["0".into(), "dhcp".into()]), None);
        assert_eq!(parse_cli(&["5".into(), "192.168.1.0/24".into()]), None);
        assert_eq!(parse_cli(&["5".into(), "192.168.1.50/24".into(), "10.0.0.1".into()]), None);
        assert_eq!(parse_cli(&["5".into(), "dhcp".into(), "extra".into()]), None);
    }

    #[test]
    fn format_ip_input_prefills_ipv4_and_matching_gateway() {
        let ad = mk_adapter(true, vec![(Ipv4Addr::new(192, 168, 1, 42), 24)], vec!["fe80::1", "192.168.1.1"]);
        assert_eq!(format_ip_input(&ad), "192.168.1.42/24, 192.168.1.1");

        let apipa = mk_adapter(true, vec![(Ipv4Addr::new(169, 254, 1, 5), 16)], vec![]);
        assert_eq!(format_ip_input(&apipa), "");
    }
}
