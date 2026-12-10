//! Settings → Update This Client and the server release rows, end to end:
//! the real dialog on the real database, then what `caspar-updater` reads.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::sync::Arc;

use caspar_common::{client_release, server_releases};
use caspar_core::client::{open_database, DatabaseSource};
use caspar_core::EventManager;
use caspar_panel_settings::host::SettingsServices;
use caspar_panel_settings::rules::{CommonLayoutRules, CommonPanels};
use caspar_panel_settings::settings_dialog::{text_placeholder, Env, Outcome, SettingsDialog};
use caspar_ui::host::help::DbSettings;
use caspar_ui::settings_host::{CoreServices, DbBackend};
use caspar_ui::settings_services::updates::UpdateServices;
use caspar_updater::client_update;
use caspar_updater::http::scripted::ScriptedHttp;
use caspar_updater::release_watcher::{self, ServerReleaseWatcher};

struct Client {
    database: Arc<caspar_db::Database>,
    backend: DbBackend,
    services: CoreServices,
}

fn client() -> Client {
    let database = Arc::new(open_database(&DatabaseSource::Memory).unwrap());
    let mut services = CoreServices::new(Arc::new(EventManager::new()), None);
    services.updates = UpdateServices::on_database(database.clone());
    Client {
        backend: DbBackend::new(database.clone()),
        database,
        services,
    }
}

/// Opens the dialog, lets `change` edit it, presses OK.
fn change_in_dialog(c: &mut Client, change: impl FnOnce(&mut SettingsDialog)) {
    let mut env = Env {
        backend: &mut c.backend,
        services: &mut c.services,
        rules: &CommonLayoutRules,
        panels: &CommonPanels,
    };
    let mut dialog = SettingsDialog::open(&mut env, "");
    change(&mut dialog);
    assert!(matches!(dialog.accept(&mut env), Outcome::Accepted { .. }));
}

fn settings(c: &Client) -> DbSettings {
    DbSettings(c.database.clone())
}

#[test]
fn the_update_source_combo_offers_exactly_the_built_in_sources() {
    let c = client();
    let offered = c.services.update_sources();
    assert_eq!(
        offered,
        client_release::allowed_sources()
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
    );
    // Nothing stored: the first allowed one, as the update dialog would ask.
    assert_eq!(c.services.update_source(), client_release::default_source());
}

#[test]
fn choosing_an_update_source_is_what_the_next_update_check_asks_first() {
    let mut c = client();
    let last = c.services.update_sources().last().unwrap().clone();
    change_in_dialog(&mut c, |d| d.ok_fields.update_source = last.clone());

    assert_eq!(client_update::source(&settings(&c)), last);
    assert_eq!(client_update::sources(&settings(&c))[0], last);
    // And the dialog opens on it next time.
    assert_eq!(c.services.update_source(), last);
}

#[test]
fn a_stored_source_off_the_allowlist_shows_as_the_default() {
    let c = client();
    c.database
        .update_configuration(&caspar_db::ConfigurationModel::new(
            0,
            "UpdateSource",
            "someone/else",
        ));
    assert_eq!(c.services.update_source(), client_release::default_source());
}

#[test]
fn the_update_token_reaches_the_updater_trimmed_and_comes_back() {
    let mut c = client();
    change_in_dialog(&mut c, |d| {
        d.ok_fields
            .text
            .insert("UpdateToken", "  ghp_secret  ".to_string());
    });
    // The dialog writes it trimmed, as the original's accepted handler does.
    assert_eq!(client_update::token(&settings(&c)), "ghp_secret");
    assert_eq!(c.services.update_token(), "ghp_secret");

    let mut seen = String::new();
    change_in_dialog(&mut c, |d| seen = d.ok_fields.text["UpdateToken"].clone());
    assert_eq!(seen, "ghp_secret");
}

#[test]
fn the_release_rows_show_the_addresses_used_when_empty() {
    let c = client();
    assert_eq!(
        text_placeholder(&c.services, "ServerReleasesUrl", ""),
        server_releases::GITHUB_API
    );
    assert_eq!(
        text_placeholder(&c.services, "ServerNightliesUrl", ""),
        server_releases::NIGHTLY_ROOT
    );
    assert_eq!(
        release_watcher::releases_url(&settings(&c)),
        server_releases::GITHUB_API
    );
    assert_eq!(
        release_watcher::nightlies_url(&settings(&c)),
        server_releases::NIGHTLY_ROOT
    );
    assert_eq!(text_placeholder(&c.services, "StreamParameters", "x"), "x");
}

const RELEASES: &str = r#"[{"tag_name":"v2.5.1","name":"CasparCG Server 2.5.1","prerelease":false,"draft":false,"published_at":"2026-11-01T10:00:00Z","assets":[{"name":"casparcg-server-v2.5.1-windows.zip","size":1,"browser_download_url":"http://x/a.zip"}]}]"#;

#[test]
fn the_release_notice_checkbox_turns_the_watcher_off_and_on() {
    let mut c = client();
    assert!(c.services.server_release_notice_enabled());

    let http = ScriptedHttp::new();
    http.route("GET", server_releases::GITHUB_API, 200, RELEASES);
    let watcher = ServerReleaseWatcher::new(Arc::new(settings(&c)), Arc::new(http.clone()));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    runtime.block_on(watcher.check());
    assert_eq!(watcher.latest_stable(), "2.5.1");

    c.services.set_server_release_notice(false);
    assert_eq!(
        c.database
            .get_configuration_by_name("ServerReleaseCheck")
            .value,
        "false"
    );
    assert!(!c.services.server_release_notice_enabled());
    let asked = http.requests().len();
    runtime.block_on(watcher.check());
    assert_eq!(watcher.latest_stable(), "", "the mark is cleared");
    assert_eq!(http.requests().len(), asked, "nothing is fetched while off");

    c.services.set_server_release_notice(true);
    assert_eq!(
        c.database
            .get_configuration_by_name("ServerReleaseCheck")
            .value,
        "true"
    );
    runtime.block_on(watcher.check());
    assert_eq!(watcher.latest_stable(), "2.5.1");
}

#[test]
fn a_release_mirror_typed_in_the_dialog_is_where_the_watcher_looks() {
    let mut c = client();
    let mirror = "http://mirror.local/releases";
    let mut env = Env {
        backend: &mut c.backend,
        services: &mut c.services,
        rules: &CommonLayoutRules,
        panels: &CommonPanels,
    };
    let mut dialog = SettingsDialog::open(&mut env, "");
    dialog.write(&mut env, "ServerReleasesUrl", mirror);
    dialog.accept(&mut env);

    let http = ScriptedHttp::new();
    http.route("GET", mirror, 200, RELEASES);
    let watcher = ServerReleaseWatcher::new(Arc::new(settings(&c)), Arc::new(http.clone()));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(watcher.check());
    assert_eq!(http.requests()[0].url, mirror);
    assert_eq!(watcher.latest_stable(), "2.5.1");
}
