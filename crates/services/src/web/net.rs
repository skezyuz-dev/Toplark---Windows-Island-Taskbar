//! Which address a phone on the same Wi-Fi can reach, and how to show it.
use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// Networks that exist only inside the PC, or lead somewhere else.
const VIRTUAL: [&str; 18] = [
    "vethernet", "virtualbox", "vmware", "hyper-v", "wsl", "docker", "tailscale", "zerotier", "hamachi", "wireguard", "vpn", "tunnel", "tap", "tun",
    "loopback", "virbr", "br-", "bluetooth",
];

/// The address the default route leaves from. Connecting a UDP socket sends nothing.
fn routed() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(a) if !a.is_unspecified() => Some(a),
        _ => None,
    }
}

pub fn lan_address() -> Option<Ipv4Addr> {
    let all: Vec<(String, Ipv4Addr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !matches!(i.oper_status, if_addrs::IfOperStatus::Down | if_addrs::IfOperStatus::NotPresent))
        .filter_map(|i| match i.addr.ip() {
            IpAddr::V4(a) => Some((i.name, a)),
            _ => None,
        })
        .collect();
    choose(&all, routed())
}

fn choose(all: &[(String, Ipv4Addr)], route: Option<Ipv4Addr>) -> Option<Ipv4Addr> {
    let score = |(name, a): &&(String, Ipv4Addr)| {
        let low = name.to_lowercase();
        let mut s = 0;
        if VIRTUAL.iter().any(|v| low.contains(v)) {
            s -= 100;
        }
        s += if a.is_private() { 20 } else { 0 };
        // Home routers nearly always hand these out.
        s += if a.octets()[..2] == [192, 168] { 3 } else { 0 };
        s += if Some(*a) == route { 10 } else { 0 };
        s += if ["wi-fi", "wlan", "ethernet", "eth", "enp"].iter().any(|n| low.contains(n)) { 2 } else { 0 };
        s
    };
    let real = |x: &&(String, Ipv4Addr)| !x.1.is_loopback() && !x.1.is_link_local() && !x.1.is_unspecified();
    all.iter().filter(real).max_by_key(score).map(|x| x.1).or(route.filter(|r| !r.is_loopback()))
}

/// Whether a visitor is in the same building: private addresses, or our own neighbourhood on
/// networks that use public ones.
pub fn nearby(peer: IpAddr, own: IpAddr) -> bool {
    match (peer, own) {
        (IpAddr::V4(p), IpAddr::V4(o)) => {
            let carrier = p.octets()[0] == 100 && (64..128).contains(&p.octets()[1]);
            p.is_private() || p.is_loopback() || p.is_link_local() || carrier || p.octets()[..3] == o.octets()[..3]
        }
        _ => false,
    }
}

/// Square modules row by row, true = dark, and the side length.
pub fn qr(text: &str) -> (Vec<bool>, usize) {
    match qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M) {
        Ok(c) => (c.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect(), c.width()),
        Err(_) => (vec![], 0),
    }
}

pub fn pc_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|v| std::env::var(v).ok()).filter(|n| !n.is_empty()).unwrap_or_else(|| "This PC".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }
    fn pick(all: &[(&str, &str)], route: &str) -> Option<Ipv4Addr> {
        choose(&all.iter().map(|(n, a)| (n.to_string(), ip(a))).collect::<Vec<_>>(), route.parse().ok())
    }
    #[test]
    fn the_wifi_and_not_the_virtual_switch() {
        let pc = [
            ("Loopback Pseudo-Interface 1", "127.0.0.1"),
            ("vEthernet (WSL)", "172.28.0.1"),
            ("VirtualBox Host-Only Network", "192.168.56.1"),
            ("Wi-Fi", "192.168.1.20"),
        ];
        assert_eq!(pick(&pc, "192.168.1.20"), Some(ip("192.168.1.20")));
        assert_eq!(pick(&pc, ""), Some(ip("192.168.1.20")));
        // A VPN takes the default route, but phones are still on the Wi-Fi.
        let vpn = [("Work VPN", "10.8.0.2"), ("Wi-Fi", "10.0.0.7")];
        assert_eq!(pick(&vpn, "10.8.0.2"), Some(ip("10.0.0.7")));
        // Two real networks: the one that is in use.
        assert_eq!(pick(&[("Ethernet", "192.168.0.5"), ("Wi-Fi", "192.168.0.9")], "192.168.0.9"), Some(ip("192.168.0.9")));
        assert_eq!(pick(&[("Wi-Fi", "169.254.3.4")], ""), None);
        assert_eq!(pick(&[], ""), None);
    }
    #[test]
    fn who_is_nearby() {
        let own = IpAddr::V4(ip("130.10.5.9"));
        for (p, yes) in [("192.168.1.4", true), ("130.10.5.77", true), ("130.10.6.77", false), ("8.8.8.8", false)] {
            assert_eq!(nearby(p.parse().unwrap(), own), yes, "{p}");
        }
    }
    #[test]
    fn codes() {
        let (m, n) = qr("http://192.168.1.20:47312/s/0123456789abcdef01234567/");
        assert!(n >= 25 && m.len() == n * n && m[0]);
    }
}
