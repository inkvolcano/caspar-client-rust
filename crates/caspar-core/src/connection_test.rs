//! DeviceDialog's Test Connection button (`DeviceDialog::testConnection` and
//! `connectionStateChanged`).
//!
//! The original makes a `CasparDevice` for the address and port in the form,
//! connects it, and on the first `connectionStateChanged` stops listening,
//! shows "Successfully connected to CasparCG server: address:port" if it is
//! connected (nothing if it is not), and disconnects. That is what this does:
//! [`ConnectionTest::poll`] gives the outcome once the first state change has
//! arrived.

use std::sync::Arc;

use crate::amcp_device::AmcpDevice;
use crate::bus::Subscription;
use crate::interfaces::{CasparDevice, DeviceEvent};

/// The port a `CasparDevice` made without one uses.
pub const DEFAULT_PORT: i32 = 5250;

/// `Test Connection`'s message box title.
pub const TITLE: &str = "Test Connection";

/// The message the original shows on success.
pub fn success_text(address: &str, port: i32) -> String {
    format!("Successfully connected to CasparCG server: {address}:{port}")
}

/// What the first state change said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestOutcome {
    /// Connected: the message box text.
    Connected(String),
    /// Not connected. The original shows nothing.
    NotConnected,
}

/// One press of Test Connection.
pub struct ConnectionTest {
    device: Arc<AmcpDevice>,
    signals: Option<Subscription<DeviceEvent>>,
}

impl ConnectionTest {
    /// Start a test of the form's address and port text. An empty port is
    /// the default port; any other text is read as `QString::toInt` reads it
    /// (0 when it is not a number). Must be called inside a tokio runtime.
    pub fn start(address: &str, port_text: &str) -> Self {
        let port = if port_text.is_empty() {
            DEFAULT_PORT
        } else {
            qtcompat::to_int(port_text).unwrap_or(0)
        };
        let device = AmcpDevice::spawn(address, port);
        let signals = device.subscribe();
        device.connect_device();
        Self {
            device,
            signals: Some(signals),
        }
    }

    /// The outcome, once the server has answered or refused; `None` while
    /// waiting, and again after the outcome has been given once.
    pub fn poll(&mut self) -> Option<TestOutcome> {
        let signals = self.signals.as_mut()?;
        while let Some(event) = signals.try_recv() {
            if let DeviceEvent::ConnectionStateChanged { .. } = event {
                return Some(self.finish());
            }
        }
        None
    }

    /// Wait for the outcome.
    pub async fn outcome(mut self) -> TestOutcome {
        loop {
            let Some(signals) = self.signals.as_mut() else {
                return TestOutcome::NotConnected;
            };
            match std::future::poll_fn(|cx| signals.poll_recv(cx)).await {
                Some(DeviceEvent::ConnectionStateChanged { .. }) => return self.finish(),
                Some(_) => {}
                None => return TestOutcome::NotConnected,
            }
        }
    }

    fn finish(&mut self) -> TestOutcome {
        // Stop listening first, as the original disconnects its slot.
        self.signals = None;
        let outcome = if self.device.is_connected() {
            TestOutcome::Connected(success_text(&self.device.address(), self.device.port()))
        } else {
            TestOutcome::NotConnected
        };
        self.device.disconnect_device();
        outcome
    }
}

impl Drop for ConnectionTest {
    fn drop(&mut self) {
        // A dialog closed mid-test leaves nothing reconnecting behind.
        self.device.disconnect_device();
    }
}
