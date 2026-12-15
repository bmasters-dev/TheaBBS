//! Who may connect: everyone, or only the local network (D-40).
//!
//! The choice lives in the database (`settings`, key [`LOCAL_ONLY`]), so the
//! admin can change it while the server runs; the server reads it again
//! every second.

use std::net::IpAddr;

/// The setting's key; its value is JSON `true` or `false`.
pub const LOCAL_ONLY: &str = "server.local_only";

/// Whether an address is on this machine or the local network: loopback,
/// private ranges (10/8, 172.16/12, 192.168/16), link-local, and IPv6
/// unique-local (fc00::/7) and link-local (fe80::/10).
///
/// The carrier-grade NAT range (100.64/10) is not local: it is shared by
/// an internet provider's customers.
pub fn is_local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Whether a member from `ip` may connect.
pub fn admits(local_only: bool, ip: IpAddr) -> bool {
    !local_only || is_local(ip)
}

/// Reads the setting's JSON value; anything but `true` means off.
pub fn parse(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim() == "true")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap_or_else(|_| panic!("{s}"))
    }

    #[test]
    fn local_and_internet_addresses() {
        for s in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.9",
            "172.31.255.1",
            "192.168.1.20",
            "169.254.3.4",
            "::1",
            "fd12:3456::1",
            "fe80::1",
            "::ffff:192.168.1.20",
        ] {
            assert!(is_local(ip(s)), "{s} is local");
        }
        for s in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "203.0.113.5",
            "2001:db8::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(!is_local(ip(s)), "{s} is the internet");
        }
    }

    #[test]
    fn the_switch() {
        assert!(admits(false, ip("8.8.8.8")));
        assert!(!admits(true, ip("8.8.8.8")));
        assert!(admits(true, ip("192.168.0.2")));
        assert!(parse(Some("true")));
        assert!(!parse(Some("false")));
        assert!(!parse(None));
    }
}
