use std::net::{IpAddr, Ipv6Addr};

/// What the limits count as one client. In IPv6 a single one can use a whole /64, and IPv4 addresses come in two forms.
pub fn network(peer: IpAddr) -> IpAddr {
    let IpAddr::V6(ip) = peer else {
        return peer;
    };
    match ip.to_ipv4_mapped() {
        Some(ip) => IpAddr::V4(ip),
        None => {
            let [a, b, c, d, ..] = ip.segments();
            IpAddr::V6(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
        }
    }
}
