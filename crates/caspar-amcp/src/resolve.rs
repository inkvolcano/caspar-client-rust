//! `CasparDevice::resolveIpAddress`: the server's address as an IP, for
//! matching the OSC it sends.
//!
//! A lookup blocks, and the original calls this for every OSC filter it
//! builds, so the answer is kept for as long as the address is the same, and a
//! failure is remembered for thirty seconds before it is tried again.

use std::net::{IpAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

/// How long a failed lookup is remembered before it is tried again.
pub const FAILURE_RETRY: Duration = Duration::from_secs(30);

/// Resolves a server's address, remembering the last answer.
#[derive(Debug, Default)]
pub struct Resolver {
    resolved_for: String,
    resolved_to: String,
    failed_for: String,
    failed_at: Option<Instant>,
}

impl Resolver {
    /// A resolver that has looked nothing up yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The address as an IP, or empty when it does not resolve.
    pub fn resolve(&mut self, address: &str) -> String {
        self.resolve_with(address, Instant::now(), |name| {
            (name, 0)
                .to_socket_addrs()
                .ok()
                .and_then(|mut addrs| addrs.next())
                .map(|a| a.ip())
        })
    }

    /// [`Resolver::resolve`] with the clock and the lookup given, for tests.
    pub fn resolve_with(
        &mut self,
        address: &str,
        now: Instant,
        lookup: impl FnOnce(&str) -> Option<IpAddr>,
    ) -> String {
        if address == "localhost" {
            return "127.0.0.1".to_string();
        }
        // QHostAddress(address).isNull(): 127.1, padded and scoped forms count
        // as addresses and come back as given, as the original returns them.
        if qtcompat::ip::is_host_address(address) {
            return address.to_string();
        }
        if self.resolved_for == address {
            return self.resolved_to.clone();
        }
        if self.failed_for == address {
            if let Some(at) = self.failed_at {
                if now.duration_since(at) < FAILURE_RETRY {
                    return String::new();
                }
            }
        }

        match lookup(address) {
            Some(ip) => {
                self.failed_for.clear();
                self.resolved_for = address.to_string();
                self.resolved_to = ip.to_string();
                self.resolved_to.clone()
            }
            None => {
                self.failed_for = address.to_string();
                self.failed_at = Some(now);
                String::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn an_ip_or_localhost_needs_no_lookup() {
        let mut r = Resolver::new();
        let never = |_: &str| -> Option<IpAddr> { panic!("looked up") };
        assert_eq!(
            r.resolve_with("localhost", Instant::now(), never),
            "127.0.0.1"
        );
        assert_eq!(
            r.resolve_with("10.0.0.5", Instant::now(), never),
            "10.0.0.5"
        );
        // QHostAddress takes these too, and the original returns them as given
        for literal in ["127.1", " 10.0.0.5 ", "fe80::1%eth0", "0x7f.1"] {
            assert_eq!(r.resolve_with(literal, Instant::now(), never), literal);
        }
    }

    #[test]
    fn a_name_is_looked_up_once() {
        let mut r = Resolver::new();
        let calls = Cell::new(0);
        let lookup = |_: &str| {
            calls.set(calls.get() + 1);
            Some("192.168.1.20".parse().unwrap())
        };
        assert_eq!(
            r.resolve_with("playout", Instant::now(), lookup),
            "192.168.1.20"
        );
        assert_eq!(
            r.resolve_with("playout", Instant::now(), lookup),
            "192.168.1.20"
        );
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_failure_is_retried_after_thirty_seconds() {
        let mut r = Resolver::new();
        let start = Instant::now();
        assert_eq!(r.resolve_with("gone", start, |_| None), "");
        let never = |_: &str| -> Option<IpAddr> { panic!("retried too soon") };
        assert_eq!(
            r.resolve_with("gone", start + Duration::from_secs(29), never),
            ""
        );
        assert_eq!(
            r.resolve_with("gone", start + Duration::from_secs(31), |_| Some(
                "10.1.1.1".parse().unwrap()
            )),
            "10.1.1.1"
        );
    }
}
