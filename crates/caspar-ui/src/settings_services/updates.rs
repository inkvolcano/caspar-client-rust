//! Settings → Update This Client and Settings → Servers' release rows, on
//! `caspar-updater`.
//!
//! | Dialog | Original | Here |
//! |---|---|---|
//! | Update source combo items | `ClientRelease::allowedSources()` | [`caspar_common::client_release::allowed_sources`] |
//! | Update source combo choice | `UpdateDialog::source()` | [`caspar_updater::client_update::source`] |
//! | Update token field | `UpdateDialog::token()` | [`caspar_updater::client_update::token`] |
//! | "Server releases from:" placeholder | `ServerReleases::GITHUB_API` | [`caspar_common::server_releases::GITHUB_API`] |
//! | "Nightly builds from:" placeholder | `ServerReleases::NIGHTLY_ROOT` | [`caspar_common::server_releases::NIGHTLY_ROOT`] |
//! | "Tell me about new stable server releases" | `ServerReleaseWatcher::enabled` / `setEnabled` | [`caspar_updater::release_watcher::enabled`] / [`set_enabled`](caspar_updater::release_watcher::set_enabled) |
//!
//! All of them read and write the Configuration table the updater itself
//! reads (`UpdateSource`, `UpdateToken`, `ServerReleaseCheck`), so a change
//! in the dialog is what the next update check and the next daily release
//! check see. Both release sources stay what the build was compiled with
//! (`CASPAR_UPDATE_SOURCE`): the combo offers them, it never adds one.

use std::sync::Arc;

use caspar_common::{client_release, server_releases};
use caspar_updater::client_update;
use caspar_updater::deps::Settings;
use caspar_updater::release_watcher;

use crate::host::help::{DbSettings, MemorySettings};

/// The update and server-release calls of `SettingsServices`.
#[derive(Clone)]
pub struct UpdateServices {
    settings: Arc<dyn Settings>,
}

impl Default for UpdateServices {
    /// Settings kept in memory, for hosts without a database (the examples
    /// and tests).
    fn default() -> Self {
        Self::new(Arc::new(MemorySettings::default()))
    }
}

impl UpdateServices {
    /// On any updater settings store.
    pub fn new(settings: Arc<dyn Settings>) -> Self {
        Self { settings }
    }

    /// On the client's Configuration table.
    pub fn on_database(database: Arc<caspar_db::Database>) -> Self {
        Self::new(Arc::new(DbSettings(database)))
    }

    /// `ClientRelease::allowedSources()`: the combo's items.
    pub fn update_sources(&self) -> Vec<String> {
        client_release::allowed_sources()
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    /// `UpdateDialog::source()`: the stored source if it is allowed, else the
    /// first allowed one.
    pub fn update_source(&self) -> String {
        client_update::source(self.settings.as_ref())
    }

    /// `UpdateDialog::token()`.
    pub fn update_token(&self) -> String {
        client_update::token(self.settings.as_ref())
    }

    /// `ServerReleaseWatcher::enabled()`.
    pub fn server_release_notice_enabled(&self) -> bool {
        release_watcher::enabled(self.settings.as_ref())
    }

    /// `ServerReleaseWatcher::setEnabled(on)`: written at once, as the
    /// original's checkbox does; the watcher reads it at its next check.
    pub fn set_server_release_notice(&self, on: bool) {
        release_watcher::set_enabled(self.settings.as_ref(), on);
    }

    /// `ServerReleases::GITHUB_API`, the placeholder of "Server releases
    /// from:".
    pub fn server_releases_api(&self) -> String {
        server_releases::GITHUB_API.to_string()
    }

    /// `ServerReleases::NIGHTLY_ROOT`, the placeholder of "Nightly builds
    /// from:".
    pub fn server_nightlies_root(&self) -> String {
        server_releases::NIGHTLY_ROOT.to_string()
    }
}
