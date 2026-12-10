//! A server connection for the managers, on `caspar-amcp`.
//!
//! The original's `CasparDevice` is a connection that can also say every
//! command. Here the commands are functions in `caspar_amcp::commands` and
//! the connection is `caspar_amcp::AmcpConnection`; this puts the two
//! together for the part the managers use, and turns the connection's one
//! event queue into signals any number of listeners can subscribe to.

use std::sync::Arc;

use caspar_amcp::{commands, AmcpConnection, ConnectionEvent};

use crate::bus::{Bus, Subscription};
use crate::deps::{CasparDevice, DeviceEvent, SharedDevice};

/// A server connection as the managers use it: an `AmcpConnection` with the device's
/// settings, its signals and a log of the commands sent.
pub struct AmcpDevice {
    connection: AmcpConnection,
    /// The port as Settings holds it, which is what the managers compare.
    port: i32,
    signals: Bus<DeviceEvent>,
    /// Every command as it was really written, for the activity log.
    written: Bus<String>,
    /// `resolveIpAddress`'s remembered answer.
    resolved: Resolved,
}

impl AmcpDevice {
    /// `new CasparDevice(address, port)`. Must be called inside a tokio
    /// runtime. A port that is not a port number is 0, which cannot connect.
    pub fn spawn(address: &str, port: i32) -> Arc<Self> {
        let (connection, mut events) =
            AmcpConnection::spawn(address, u16::try_from(port).unwrap_or(0));
        let signals = Bus::new();
        let written = Bus::new();

        let (to_signals, to_written) = (signals.clone(), written.clone());
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    ConnectionEvent::Device(event) => {
                        to_signals.publish(event);
                    }
                    ConnectionEvent::MessageWritten(message) => {
                        to_written.publish(message);
                    }
                }
            }
        });

        Arc::new(Self {
            connection,
            port,
            signals,
            written,
            resolved: Resolved::default(),
        })
    }

    /// The factory [`DeviceManager::new`](crate::DeviceManager::new) takes.
    pub fn factory() -> impl Fn(&str, i32) -> SharedDevice + Send + Sync {
        |address, port| Self::spawn(address, port)
    }

    /// The connection, for sending the commands that are not here.
    pub fn connection(&self) -> &AmcpConnection {
        &self.connection
    }

    /// Every command as it is written to the server, from now on.
    pub fn subscribe_written(&self) -> Subscription<String> {
        self.written.subscribe()
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// `CasparDevice::resolveIpAddress`: an address that is already an IP is
/// itself ("localhost" is 127.0.0.1); a name is looked up once and the answer
/// kept while the address stays the same. A failed lookup is kept for thirty
/// seconds, then tried again, so a name that starts resolving (DNS back, the
/// venue network up) is found within half a minute without every call in
/// between waiting on the network.
#[derive(Default)]
struct Resolved {
    state: std::sync::Mutex<ResolvedState>,
}

#[derive(Default)]
struct ResolvedState {
    resolved_for: String,
    resolved_to: String,
    failed_for: String,
    failed_at: i64,
}

impl Resolved {
    fn resolve(&self, address: &str, now: i64) -> String {
        self.resolve_with(address, now, |name| {
            use std::net::ToSocketAddrs;
            (name, 0)
                .to_socket_addrs()
                .ok()
                .and_then(|mut found| found.next())
                .map(|a| a.ip().to_string())
        })
    }

    fn resolve_with(
        &self,
        address: &str,
        now: i64,
        lookup: impl FnOnce(&str) -> Option<String>,
    ) -> String {
        if address == "localhost" {
            return "127.0.0.1".to_string();
        }
        // QHostAddress(address).isNull() is false for an IPv4 or IPv6 address.
        if address.parse::<std::net::IpAddr>().is_ok() {
            return address.to_string();
        }
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if state.resolved_for == address {
            return state.resolved_to.clone();
        }
        if state.failed_for == address && now - state.failed_at < 30_000 {
            return String::new();
        }
        match lookup(address) {
            Some(ip) => {
                state.failed_for.clear();
                state.resolved_for = address.to_string();
                state.resolved_to = ip.clone();
                ip
            }
            None => {
                state.failed_for = address.to_string();
                state.failed_at = now;
                String::new()
            }
        }
    }
}

impl CasparDevice for AmcpDevice {
    fn address(&self) -> String {
        self.connection.address().to_string()
    }

    fn port(&self) -> i32 {
        self.port
    }

    fn is_connected(&self) -> bool {
        self.connection.is_connected()
    }

    fn local_address(&self) -> String {
        self.connection.local_address()
    }

    fn resolve_ip_address(&self) -> String {
        self.resolved.resolve(self.connection.address(), now_ms())
    }

    fn connect_device(&self) {
        self.connection.connect();
    }

    fn disconnect_device(&self) {
        self.connection.disconnect();
    }

    fn refresh_server_version(&self) {
        self.connection.write(commands::refresh_server_version());
    }

    fn refresh_channels(&self) {
        self.connection.write(commands::refresh_channels());
    }

    fn refresh_media(&self) {
        self.connection.write(commands::refresh_media());
    }

    fn refresh_template(&self) {
        self.connection.write(commands::refresh_template());
    }

    fn refresh_data(&self) {
        self.connection.write(commands::refresh_data());
    }

    fn refresh_thumbnail(&self) {
        self.connection.write(commands::refresh_thumbnail());
    }

    fn retrieve_thumbnail(&self, name: &str) {
        self.connection.write(commands::retrieve_thumbnail(name));
    }

    fn set_disable_commands(&self, disable: bool) {
        self.connection.set_disable_commands(disable);
    }

    fn write(&self, command: &str) {
        self.connection.write(command);
    }

    fn subscribe(&self) -> Subscription<DeviceEvent> {
        self.signals.subscribe()
    }

    fn subscribe_written(&self) -> Option<Subscription<String>> {
        Some(self.written.subscribe())
    }
}

#[cfg(test)]
mod tests {
    use super::Resolved;
    use std::cell::Cell;

    #[test]
    fn an_ip_address_and_localhost_are_not_looked_up() {
        let r = Resolved::default();
        let never = |_: &str| -> Option<String> { panic!("looked up") };
        assert_eq!(r.resolve_with("10.0.0.5", 0, never), "10.0.0.5");
        assert_eq!(r.resolve_with("::1", 0, never), "::1");
        assert_eq!(r.resolve_with("localhost", 0, never), "127.0.0.1");
    }

    #[test]
    fn a_name_is_looked_up_once() {
        let r = Resolved::default();
        let calls = Cell::new(0);
        let lookup = |_: &str| {
            calls.set(calls.get() + 1);
            Some("192.168.1.20".to_string())
        };
        assert_eq!(r.resolve_with("caspar1", 0, lookup), "192.168.1.20");
        assert_eq!(r.resolve_with("caspar1", 1, lookup), "192.168.1.20");
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_failure_is_kept_for_thirty_seconds() {
        let r = Resolved::default();
        let calls = Cell::new(0);
        let fail = |_: &str| {
            calls.set(calls.get() + 1);
            None
        };
        assert_eq!(r.resolve_with("gone", 1_000, fail), "");
        assert_eq!(r.resolve_with("gone", 30_999, fail), "");
        assert_eq!(calls.get(), 1);
        assert_eq!(
            r.resolve_with("gone", 31_000, |_| Some("10.1.1.1".into())),
            "10.1.1.1"
        );
    }
}
