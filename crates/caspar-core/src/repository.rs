//! The core half of a rundown opened from the repository: the
//! `RepositoryDevice` a `RundownTreeWidget` keeps for it, and the two slots
//! that listen to the device (`repositoryConnectionStateChanged`,
//! `repositoryChanged`).
//!
//! `RundownTreeWidget::openRundownFromUrl(url)` creates a device for
//! `QUrl(url).host()` on the default port (8250) and connects it. Every time
//! the device reports a connection change, connected or not, the rundown
//! subscribes again, with the last two `/`-pieces of the URL as rundown and
//! profile: `SUBSCRIBE <rundown> <profile>`. The device sends only while
//! connected, so the subscribe on a lost connection goes nowhere, and the one
//! on the next connection asks for the rundown again. Every ADD and REMOVE
//! the device then reports is handed to the rundown, which queues it and
//! applies what it can at once.
//!
//! [`RepositoryLink`] is that, without the tree: the UI pumps it once a frame
//! (or awaits [`RepositoryLink::next_change`]) and gives each change to its
//! `caspar_rundown::Rundown`.

use caspar_repository::{RepositoryChange, RepositoryDevice, RepositoryEvent, DEFAULT_PORT};
use qtcompat::url::QUrl;
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedReceiver;

/// `QUrl(url).host()`: the address the rundown's device connects to.
pub fn repository_host(url: &str) -> String {
    QUrl::parse(url).host()
}

/// `repositoryConnectionStateChanged`: the URL split on `/`; the last piece
/// is the rundown and the one before it the profile. `None` for a URL without
/// a `/`, where the original calls `takeLast()` on an empty list.
pub fn subscription(url: &str) -> Option<(String, String)> {
    let mut parts: Vec<&str> = url.split('/').collect();
    let rundown = parts.pop()?;
    let profile = parts.pop()?;
    Some((rundown.to_string(), profile.to_string()))
}

/// What one pump of the link saw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkUpdate {
    /// The device's connection changed (the last state is
    /// [`RepositoryLink::is_connected`]).
    pub connection_changed: bool,
    /// ADD and REMOVE messages, in the order they arrived.
    pub changes: Vec<RepositoryChange>,
}

/// One repository rundown's connection to the repository.
pub struct RepositoryLink {
    url: String,
    subscription: Option<(String, String)>,
    device: RepositoryDevice,
    events: UnboundedReceiver<RepositoryEvent>,
}

impl RepositoryLink {
    /// `openRundownFromUrl`'s device: created for the URL's host on
    /// [`DEFAULT_PORT`] and told to connect. The device runs on `runtime`.
    pub fn open(url: &str, runtime: &Handle) -> Self {
        Self::open_at(url, DEFAULT_PORT, runtime)
    }

    /// As [`RepositoryLink::open`], on another port (tests run a fake
    /// repository on a free one).
    pub fn open_at(url: &str, port: u16, runtime: &Handle) -> Self {
        let _guard = runtime.enter();
        let (device, events) = RepositoryDevice::new(&repository_host(url), port);
        device.connect_device();
        Self {
            url: url.to_string(),
            subscription: subscription(url),
            device,
            events,
        }
    }

    /// As [`RepositoryLink::open_at`] with the device's retry interval
    /// shortened, for tests.
    pub fn open_with_retry(
        url: &str,
        port: u16,
        retry: std::time::Duration,
        runtime: &Handle,
    ) -> Self {
        let _guard = runtime.enter();
        let (device, events) =
            RepositoryDevice::with_reconnect_interval(&repository_host(url), port, retry);
        device.connect_device();
        Self {
            url: url.to_string(),
            subscription: subscription(url),
            device,
            events,
        }
    }

    /// The rundown's URL (`activeRundown`).
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The address the device connects to.
    pub fn address(&self) -> &str {
        self.device.address()
    }

    /// `isConnected` of the device.
    pub fn is_connected(&self) -> bool {
        self.device.is_connected()
    }

    /// `repositoryConnectionStateChanged`: subscribe again.
    fn connection_changed(&self) {
        tracing::debug!(
            "RundownTreeWidget::repositoryConnectionStateChanged {} ({})",
            self.device.address(),
            if self.device.is_connected() {
                "connected"
            } else {
                "disconnected"
            }
        );
        if let Some((rundown, profile)) = &self.subscription {
            self.device.subscribe(rundown, profile);
        }
    }

    fn handle(&self, event: RepositoryEvent, update: &mut LinkUpdate) {
        match event {
            RepositoryEvent::ConnectionStateChanged { .. } => {
                update.connection_changed = true;
                self.connection_changed();
            }
            RepositoryEvent::RepositoryChanged(change) => update.changes.push(change),
        }
    }

    /// Everything the device reported since the last call, without waiting.
    /// Subscribes on each connection change, as the original's slot does.
    pub fn pump(&mut self) -> LinkUpdate {
        let mut update = LinkUpdate::default();
        while let Ok(event) = self.events.try_recv() {
            self.handle(event, &mut update);
        }
        update
    }

    /// Waits for the next ADD or REMOVE, subscribing on the way on every
    /// connection change. `None` once the device is gone.
    pub async fn next_change(&mut self) -> Option<RepositoryChange> {
        loop {
            let event = self.events.recv().await?;
            let mut update = LinkUpdate::default();
            self.handle(event, &mut update);
            if let Some(change) = update.changes.pop() {
                return Some(change);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_subscription_come_from_the_url() {
        let url = "http://newsroom:8080/rundowns/web/news-1800";
        assert_eq!(repository_host(url), "newsroom");
        assert_eq!(
            subscription(url),
            Some(("news-1800".to_string(), "web".to_string()))
        );
        assert_eq!(subscription("no-slash"), None);
        // A trailing slash gives an empty rundown, as takeLast() does.
        assert_eq!(
            subscription("http://h/p/"),
            Some((String::new(), "p".to_string()))
        );
    }
}
