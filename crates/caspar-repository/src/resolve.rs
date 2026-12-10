//! `RepositoryDevice::resolveIpAddress`.

use std::net::{IpAddr, ToSocketAddrs};

use caspar_web::qt::idna::to_ace;
use caspar_web::qt::ip::{ip4_to_string, ip6_to_string, is_host_address};

/// "localhost" becomes "127.0.0.1"; anything `QHostAddress` accepts is
/// returned as given; otherwise the first address a DNS lookup returns, or
/// "" when the lookup fails. Blocks while resolving, like `QHostInfo::fromName`.
pub fn resolve_ip_address(address: &str) -> String {
    if address == "localhost" {
        return "127.0.0.1".to_string();
    }
    if is_host_address(address) {
        return address.to_string();
    }
    let name = to_ace(address);
    if name.is_empty() {
        return String::new();
    }
    match (name.as_str(), 0u16).to_socket_addrs() {
        Ok(mut addrs) => match addrs.next() {
            Some(a) => match a.ip() {
                IpAddr::V4(v4) => ip4_to_string(u32::from(v4)),
                IpAddr::V6(v6) => ip6_to_string(&v6.octets()),
            },
            None => String::new(),
        },
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_come_back_as_given() {
        assert_eq!(resolve_ip_address("localhost"), "127.0.0.1");
        assert_eq!(resolve_ip_address("127.1"), "127.1");
        assert_eq!(resolve_ip_address(" 10.0.0.1 "), " 10.0.0.1 ");
        assert_eq!(resolve_ip_address("fe80::1%eth0"), "fe80::1%eth0");
        assert_eq!(resolve_ip_address(""), "");
    }
}
