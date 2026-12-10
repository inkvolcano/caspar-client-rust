//! A server connection for the managers, on `caspar-amcp`.
//!
//! The original's `CasparDevice` is a connection that can also say every
//! command. Here the commands are functions in `caspar_amcp::commands` and
//! the connection is `caspar_amcp::AmcpConnection`; this puts the two
//! together for the part the managers use, and turns the connection's one
//! event queue into signals any number of listeners can subscribe to.

use std::sync::Arc;

use caspar_amcp::connection::ConnectOptions;
use caspar_amcp::resolve::SharedResolver;
use caspar_amcp::{commands, AmcpConnection, ConnectionEvent};

use crate::bus::{Bus, Subscription};
use crate::interfaces::{CasparDevice, DeviceEvent, SharedDevice};

/// A server connection as the managers use it: an `AmcpConnection` with the device's
/// settings, its signals and a log of the commands sent.
pub struct AmcpDevice {
    connection: AmcpConnection,
    /// The port as Settings holds it, which is what the managers compare.
    port: i32,
    signals: Bus<DeviceEvent>,
    /// Every command as it was really written, for the activity log.
    written: Bus<String>,
    /// `resolveIpAddress`'s remembered answer, looked up off the caller's
    /// thread.
    resolved: SharedResolver,
}

impl AmcpDevice {
    /// `new CasparDevice(address, port)`. Must be called inside a tokio
    /// runtime. A port that is not a port number is 0, which cannot connect.
    pub fn spawn(address: &str, port: i32) -> Arc<Self> {
        Self::spawn_with(
            address,
            port,
            ConnectOptions::default(),
            SharedResolver::default(),
        )
    }

    /// [`AmcpDevice::spawn`] with the connection's settings and the resolver
    /// for [`CasparDevice::resolve_ip_address`] given (tests use short
    /// intervals and names only they resolve).
    pub fn spawn_with(
        address: &str,
        port: i32,
        options: ConnectOptions,
        resolver: SharedResolver,
    ) -> Arc<Self> {
        let (connection, mut events) =
            AmcpConnection::spawn_with(address, u16::try_from(port).unwrap_or(0), options);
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

        // Panels ask for the address as an IP on the window's thread when
        // they build their OSC filters; look it up now so they find it.
        resolver.prefetch(address);
        Arc::new(Self {
            connection,
            port,
            signals,
            written,
            resolved: resolver,
        })
    }

    /// The factory [`DeviceManager::new`](crate::DeviceManager::new) takes.
    pub fn factory() -> impl Fn(&str, i32) -> SharedDevice + Send + Sync {
        |address, port| Self::spawn(address, port)
    }

    /// [`AmcpDevice::factory`] with the settings of [`AmcpDevice::spawn_with`].
    /// Each server gets a [`SharedResolver::fresh`] copy of `resolver`.
    pub fn factory_with(
        options: ConnectOptions,
        resolver: SharedResolver,
    ) -> impl Fn(&str, i32) -> SharedDevice + Send + Sync {
        move |address, port| Self::spawn_with(address, port, options.clone(), resolver.fresh())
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
        // `CasparDevice::resolveIpAddress`: an IP (or "localhost") as it is,
        // a name looked up once and kept, a failure kept for thirty seconds.
        // The original looked up on the GUI thread; this waits at most
        // `caspar_amcp::resolve::LOOKUP_BUDGET`.
        self.resolved.resolve(self.connection.address())
    }

    fn try_resolve_ip_address(&self) -> Option<String> {
        self.resolved.try_resolve(self.connection.address())
    }

    fn connect_device(&self) {
        self.connection.connect();
    }

    fn disconnect_device(&self) {
        self.connection.disconnect();
    }

    fn close_device(&self) {
        self.connection.close();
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
