//! The Settings dialog's relay calls on the client's one
//! [`caspar_sheets::relay::RelayClient`] (`RelayClient::getInstance()` in the
//! original).
//!
//! The client polls on its own once started ([`RelayService::start`], called
//! from `Main.cpp`'s place in [`crate::services::Services::start_background`]
//! unless the start is a safe one), and again whenever the Templates tab is
//! accepted. Test, Check now, Get packs and the check-in Test run on the
//! core's tokio runtime; what they report comes back through
//! [`RelayService::poll`] as the dialog's `ServiceEvent`s, in the order the
//! original's signals arrive: every `progress` line, then `packsListed` and
//! `checkInTested`.
//!
//! The values the dialog shows are read through the same functions the
//! client polls with, so a field shows what the client will use.

use std::sync::mpsc;
use std::sync::Arc;

use caspar_panel_settings::deps::ServiceEvent;
use caspar_panel_status::server_status::RelayStatus;
use caspar_sheets::relay::{self, RelayClient};
use caspar_sheets::{InstallerPacks, MemorySettings, Settings, TemplatePacks};
use tokio::sync::broadcast;

/// The relay client and what the dialog has not heard from it yet.
pub struct RelayService {
    client: RelayClient,
    settings: Arc<dyn Settings>,
    packs: Arc<dyn TemplatePacks>,
    runtime: Option<tokio::runtime::Handle>,
    progress: broadcast::Receiver<String>,
    results: mpsc::Receiver<ServiceEvent>,
    send: mpsc::Sender<ServiceEvent>,
}

impl RelayService {
    /// The relay on `settings` (the client's database), installing through
    /// the template installer on the same settings. Without a runtime nothing
    /// reaches the network: the calls that would are refused.
    pub fn new(settings: Arc<dyn Settings>, runtime: Option<tokio::runtime::Handle>) -> Self {
        let packs: Arc<dyn TemplatePacks> = Arc::new(InstallerPacks::new(settings.clone()));
        Self::with_packs(settings, packs, runtime)
    }

    /// [`RelayService::new`] with another installer (tests).
    pub fn with_packs(
        settings: Arc<dyn Settings>,
        packs: Arc<dyn TemplatePacks>,
        runtime: Option<tokio::runtime::Handle>,
    ) -> Self {
        let client = RelayClient::new(settings.clone(), packs.clone());
        // MainWindow's constructor: the check-in reports which build this is.
        use crate::shell::version;
        client.set_client_version(
            &format!(
                "{}.{}.{}",
                version::MAJOR,
                version::MINOR,
                version::REVISION
            ),
            version::DEV_BUILD_ID,
        );
        let progress = client.subscribe();
        let (send, results) = mpsc::channel();
        Self {
            client,
            settings,
            packs,
            runtime,
            progress,
            results,
            send,
        }
    }

    /// No database: settings in memory, nothing configured.
    pub fn detached() -> Self {
        Self::new(Arc::new(MemorySettings::new()), None)
    }

    /// The client itself, for whatever else reads it.
    pub fn client(&self) -> &RelayClient {
        &self.client
    }

    fn s(&self) -> &dyn Settings {
        &*self.settings
    }

    // ── What the dialog shows ────────────────────────────────

    /// `RelayEnabled`.
    pub fn enabled(&self) -> bool {
        relay::is_enabled(self.s())
    }
    /// `RelayUrl`, trimmed.
    pub fn url(&self) -> String {
        relay::url(self.s())
    }
    /// `RelayToken`, trimmed.
    pub fn token(&self) -> String {
        relay::token(self.s())
    }
    /// Minutes between polls (15 unless set).
    pub fn poll_minutes(&self) -> i32 {
        relay::poll_minutes(self.s())
    }
    /// Files fetched per poll (500 unless set).
    pub fn files_per_poll(&self) -> i32 {
        relay::files_per_poll(self.s()) as i32
    }
    /// The packs this machine follows by its own setting; empty means all.
    pub fn pack_filter(&self) -> Vec<String> {
        relay::pack_filter(self.s())
    }
    /// `RelayPacksLocal`: ignore what the source assigns.
    pub fn packs_decided_locally(&self) -> bool {
        relay::packs_decided_locally(self.s())
    }
    /// Where this machine reports what it holds.
    pub fn check_in_url(&self) -> String {
        relay::check_in_url(self.s())
    }
    /// The check-in relay's download token.
    pub fn check_in_token(&self) -> String {
        relay::check_in_token(self.s())
    }
    /// Minutes this machine may stay quiet before it reports anyway; 0 is off.
    pub fn heartbeat_minutes(&self) -> i32 {
        relay::heartbeat_minutes(self.s())
    }
    /// `lastSummary()`: empty until a poll has finished, as in the original.
    pub fn last_summary(&self) -> String {
        self.client.last_summary()
    }
    /// The source as a status line names it, without the token.
    pub fn source_label(&self) -> String {
        relay::source_label(self.s())
    }

    // ── What the dialog starts ───────────────────────────────

    /// `start()`: (re)starts the poll timer when the relay is on and has an
    /// address and a token; stops it otherwise.
    pub fn start(&self) {
        match &self.runtime {
            Some(runtime) => {
                let _inside = runtime.enter();
                self.client.start();
            }
            None => self.client.stop(),
        }
    }

    /// `ping()`: the answer arrives as a progress line.
    pub fn ping(&self) {
        let client = self.client.clone();
        self.spawn(async move {
            client.ping().await;
        });
    }

    /// `checkNow()`: false when a poll is running or it cannot start one
    /// (no address, no token, no template folder); the reason why goes out
    /// as a progress line, as the original's `say` does.
    pub fn check_now(&self) -> bool {
        if self.client.is_busy() || self.runtime.is_none() {
            return false;
        }
        let configured = !self.url().is_empty()
            && !self.token().is_empty()
            && !self.packs.templates_root().is_empty();
        // Not configured: the client says why and ends at once.
        let client = self.client.clone();
        self.spawn(async move {
            client.check_now().await;
        });
        configured
    }

    /// `listPacks()`: answered with `ServiceEvent::PacksListed`.
    pub fn list_packs(&self) {
        let client = self.client.clone();
        let send = self.send.clone();
        self.spawn(async move {
            let event = match client.list_packs().await {
                Ok(listed) => ServiceEvent::PacksListed {
                    packs: listed
                        .packs
                        .into_iter()
                        .map(|p| caspar_panel_settings::deps::PackListing {
                            name: p.name,
                            version: p.version,
                            files: p.files as i32,
                        })
                        .collect(),
                    assigned_here: listed.assigned_here,
                    source_assigns: listed.source_assigns,
                    error: String::new(),
                },
                Err(error) => ServiceEvent::PacksListed {
                    packs: Vec::new(),
                    assigned_here: Vec::new(),
                    source_assigns: false,
                    error,
                },
            };
            let _ = send.send(event);
        });
    }

    /// `pingCheckIn()`: answered with `ServiceEvent::CheckInTested`.
    pub fn ping_check_in(&self) {
        let client = self.client.clone();
        let send = self.send.clone();
        self.spawn(async move {
            let (line, ok) = client.ping_check_in().await;
            let _ = send.send(ServiceEvent::CheckInTested { line, ok });
        });
    }

    fn spawn(&self, work: impl std::future::Future<Output = ()> + Send + 'static) {
        if let Some(runtime) = &self.runtime {
            runtime.spawn(work);
        }
    }

    /// What the client said and answered since the last call.
    pub fn poll(&mut self) -> Vec<ServiceEvent> {
        let mut events = Vec::new();
        loop {
            match self.progress.try_recv() {
                Ok(line) => events.push(ServiceEvent::RelayProgress(line)),
                Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
        events.extend(self.results.try_iter());
        events
    }

    /// What the Server Status panel's relay row reads.
    pub fn status(&self, now: chrono::DateTime<chrono::Local>) -> RelayStatus {
        RelayStatus {
            enabled: self.enabled(),
            busy: self.client.is_busy(),
            is_github: relay::is_github(self.s()),
            seconds_since_last_run: self.client.last_run().map(|at| (now - at).num_seconds()),
            last_check_ok: self.client.last_check_ok(),
            source_label: self.source_label(),
            last_summary: self.last_summary(),
        }
    }
}
