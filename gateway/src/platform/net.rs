//! Where the gateway may go when somebody gives it an address.
use std::net::{IpAddr, Ipv4Addr};

/// On the public internet: not this machine, its network, or an address reserved for something else.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            let inside =
                matches!((a, b), (0 | 10 | 127 | 224.., _) | (100, 64..128) | (169, 254) | (172, 16..32) | (192, 168) | (198, 18 | 19));
            let reserved = matches!((a, b, c), (192, 0, 0 | 2) | (192, 88, 99) | (198, 51, 100) | (203, 0, 113));
            !inside && !reserved
        }
        IpAddr::V6(ip) => {
            let s = ip.segments();
            let inner = |high: u16, low: u16| is_public(IpAddr::V4(Ipv4Addr::from(u32::from(high) << 16 | u32::from(low))));
            if ip.to_ipv4_mapped().is_some() || s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return inner(s[6], s[7]);
            }
            match (s[0], s[1]) {
                (0x2002, _) => inner(s[1], s[2]),
                (0x2001, 0 | 0xdb8 | 0x10..=0x3f) | (0x3fff, _) => false,
                _ => s[0] & 0xe000 == 0x2000,
            }
        }
    }
}
