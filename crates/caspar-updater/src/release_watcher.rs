//! Is a newer stable CasparCG Server out? Ported from
//! src/Widgets/ServerReleaseWatcher.{h,cpp}.
//!
//! Only tells: it never downloads or installs anything. It reads the GitHub
//! release list a minute after the client starts and then once a day,
//! anonymously, and can be turned off (setting ServerReleaseCheck, on unless
//! set to "false").

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::watch;

use crate::deps::Settings;
use crate::http::{self, Http, Request};
use caspar_common::server_releases;

/// The first check runs this long after start.
pub const FIRST_CHECK: Duration = Duration::from_secs(60);
/// Then one check a day.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Whether the daily server release check is on (`ServerReleaseCheck`).
pub fn enabled(settings: &dyn Settings) -> bool {
    settings.get("ServerReleaseCheck") != "false"
}

/// Turns the daily server release check on or off.
pub fn set_enabled(settings: &dyn Settings, on: bool) {
    settings.set("ServerReleaseCheck", if on { "true" } else { "false" });
}

/// The official release list unless Settings names a mirror.
pub fn releases_url(settings: &dyn Settings) -> String {
    let configured = settings.get("ServerReleasesUrl").trim().to_string();
    if configured.is_empty() {
        server_releases::GITHUB_API.to_string()
    } else {
        configured
    }
}

/// The nightly root unless Settings names a mirror; always ends in `/`.
pub fn nightlies_url(settings: &dyn Settings) -> String {
    let mut configured = settings.get("ServerNightliesUrl").trim().to_string();
    if configured.is_empty() {
        return server_releases::NIGHTLY_ROOT.to_string();
    }
    if !configured.ends_with('/') {
        configured.push('/');
    }
    configured
}

/// Checks daily for a new stable CasparCG Server release (`ServerReleaseWatcher`).
pub struct ServerReleaseWatcher {
    settings: Arc<dyn Settings>,
    http: Arc<dyn Http>,
    latest: Mutex<String>,
    changed: watch::Sender<String>,
}

impl ServerReleaseWatcher {
    /// A watcher reading `settings` and using `http`.
    pub fn new(settings: Arc<dyn Settings>, http: Arc<dyn Http>) -> Arc<Self> {
        let (changed, _) = watch::channel(String::new());
        Arc::new(ServerReleaseWatcher {
            settings,
            http,
            latest: Mutex::new(String::new()),
            changed,
        })
    }

    /// Runs the schedule on the current tokio runtime: a minute in, then daily.
    pub fn start(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let watcher = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(FIRST_CHECK).await;
            loop {
                watcher.check().await;
                tokio::time::sleep(CHECK_EVERY).await;
            }
        })
    }

    /// "2.5.1", or empty until a check has found one.
    pub fn latest_stable(&self) -> String {
        self.latest.lock().unwrap().clone()
    }

    /// The `changed()` signal: a receiver that wakes when the latest changes.
    pub fn subscribe(&self) -> watch::Receiver<String> {
        self.changed.subscribe()
    }

    fn set_latest(&self, value: String) {
        *self.latest.lock().unwrap() = value.clone();
        self.changed.send_replace(value);
    }

    /// Checks now; clears what it knew when the check is off.
    pub async fn check(&self) {
        if !enabled(self.settings.as_ref()) {
            if !self.latest_stable().is_empty() {
                self.set_latest(String::new());
            }
            return;
        }

        let mut request = Request::get(releases_url(self.settings.as_ref()))
            .header("User-Agent", "CasparCG-Client")
            .header("Accept", "application/vnd.github+json");
        request.transfer_timeout = Some(Duration::from_millis(30_000));

        let reply = http::fetch(self.http.as_ref(), request).await;
        // A failed check changes nothing: what was known stays known.
        if reply.error.is_some() {
            return;
        }

        let newest =
            server_releases::newest_stable(&server_releases::parse_github_releases(&reply.body));
        if newest.version.is_empty() || newest.version == self.latest_stable() {
            return;
        }
        self.set_latest(newest.version);
    }
}
