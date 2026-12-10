//! Settings > Sheets on the real `caspar-sheets`: OK in the dialog starts,
//! moves and stops the sheet cache server, the Live Run Sheet check serves
//! `/runsheet`, and Clear Sheet Cache, the project list and the API key act
//! on the files the Sheets panel reads.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_core::EventManager;
use caspar_panel_settings::host::{SettingsBackend, SettingsServices};
use caspar_panel_settings::rules::CommonPanels;
use caspar_panel_settings::settings_dialog::OkFields;
use caspar_ui::settings_host::{CoreServices, DbBackend};
use caspar_ui::settings_services::sheets::SheetsServices;

struct Client {
    _runtime: tokio::runtime::Runtime,
    backend: DbBackend,
    services: CoreServices,
    sheets: SheetsServices,
    _cache: tempfile::TempDir,
}

fn client() -> Client {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let db = Arc::new(
        caspar_core::client::open_database(&caspar_core::client::DatabaseSource::Memory).unwrap(),
    );
    let mut backend = DbBackend::new(db.clone());
    let cache = tempfile::tempdir().unwrap();
    backend.set_config("SheetsCacheDirectory", &cache.path().to_string_lossy());
    backend.set_config("WebServerAddress", "127.0.0.1");
    let sheets = SheetsServices::new(db, Some(runtime.handle().clone()));
    let mut services = CoreServices::new(
        Arc::new(EventManager::new()),
        Some(runtime.handle().clone()),
    );
    services.sheets = sheets.clone();
    Client {
        _runtime: runtime,
        backend,
        services,
        sheets,
        _cache: cache,
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn get(port: u16, path: &str) -> String {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(socket, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).unwrap();
    answer
}

/// The Sheets tab as the dialog has it at open, with OK pressed after
/// `edit`.
fn ok_on_sheets_tab(c: &mut Client, edit: impl FnOnce(&mut OkFields)) {
    let mut fields = OkFields::load(&c.backend, &c.services, &CommonPanels);
    edit(&mut fields);
    fields.write_sheets(&mut c.backend, &mut c.services);
}

// difference: ui/sheets-web-server-live-run-sheet
#[test]
fn ok_starts_moves_and_stops_the_cache_server() {
    let mut c = client();
    assert_eq!(c.sheets.listening_port(), 0);

    let first = free_port();
    ok_on_sheets_tab(&mut c, |f| {
        f.check.insert("SheetsHostCache", true);
        f.int.insert("SheetsHostCachePort", i32::from(first));
    });
    wait_for("the server on the first port", || {
        c.sheets.listening_port() == first
    });
    assert_eq!(c.services.sheet_cache_port(), i32::from(first));
    let answer = get(first, "/bypass");
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains(r#""bypass":false"#), "{answer}");

    // Another port: the restart moves the listener.
    let second = free_port();
    ok_on_sheets_tab(&mut c, |f| {
        f.int.insert("SheetsHostCachePort", i32::from(second));
        f.check.insert("SheetsCacheBypass", true);
    });
    wait_for("the server on the second port", || {
        c.sheets.listening_port() == second
    });
    assert!(get(second, "/bypass").contains(r#""bypass":true"#));
    wait_for("the first port to close", || {
        TcpStream::connect(("127.0.0.1", first)).is_err()
    });

    // Switched off: nothing listens any more.
    ok_on_sheets_tab(&mut c, |f| {
        f.check.insert("SheetsHostCache", false);
    });
    wait_for("the server to stop", || c.sheets.listening_port() == 0);
    wait_for("the second port to close", || {
        TcpStream::connect(("127.0.0.1", second)).is_err()
    });
}

#[test]
fn the_live_run_sheet_check_serves_the_run_sheet() {
    let mut c = client();
    let port = free_port();
    c.backend
        .set_config("SheetsHostCachePort", &port.to_string());
    assert!(!c.services.live_run_sheet_enabled());

    // The General tab's check: setEnabled, then start.
    c.services.set_live_run_sheet(true);
    c.services.start_web_server();
    assert_eq!(c.backend.config("LiveRunSheet"), "true");
    assert!(c.services.live_run_sheet_enabled());
    wait_for("the server", || c.sheets.listening_port() == port);
    let page = get(port, "/runsheet");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    let json = get(port, "/runsheet.json");
    assert!(json.starts_with("HTTP/1.1 200"), "{json}");

    c.services.set_live_run_sheet(false);
    assert!(get(port, "/runsheet").starts_with("HTTP/1.1 404"));
    // A restart (OK in Settings) lets it go once nothing needs it.
    c.services.restart_web_server();
    wait_for("the server to stop", || c.sheets.listening_port() == 0);
}

#[test]
fn clear_sheet_cache_deletes_the_cached_sheets() {
    let mut c = client();
    let dir = c.services.sheet_cache_directory();
    std::fs::write(format!("{dir}/SHEET_0.json"), b"[[\"a\"]]").unwrap();
    std::fs::write(format!("{dir}/SHEET_1.json"), b"[]").unwrap();
    assert_eq!(c.services.cached_sheet_count(), (2, 9));
    assert_eq!(c.services.clear_sheet_cache(), Ok(2));
    assert_eq!(c.services.cached_sheet_count(), (0, 0));
}

#[test]
fn projects_and_api_keys_are_the_panels() {
    let mut c = client();
    let templates = tempfile::tempdir().unwrap();
    let project = templates.path().join("NEWS");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(
        project.join("project.js"),
        "var spreadsheetId = 'S1';\nvar apiKey = 'K1';\nvar local = false;\n",
    )
    .unwrap();
    let server = caspar_panel_settings::host::DeviceModel {
        name: "Main".into(),
        address: "127.0.0.1".into(),
        port: 5250,
        shadow: "No".into(),
        template_path: templates.path().to_string_lossy().into_owned(),
        ..Default::default()
    };
    assert_eq!(c.backend.insert_device(&server), "");

    let projects = c.services.discover_sheet_projects();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].name, "NEWS");
    let folder = projects[0].folder.clone();
    assert_eq!(c.services.read_api_key(&folder), "K1");

    c.services.write_api_key(&folder, "K2").unwrap();
    assert_eq!(
        std::fs::read_to_string(project.join("project.js")).unwrap(),
        "var spreadsheetId = 'S1';\nvar apiKey = 'K2';\nvar local = false;\n"
    );
    // The resolver the Sheets panel reads from has the new key already.
    let registry = c.sheets.resolver.registry();
    let seen = registry.read().unwrap().project_by_name("NEWS");
    assert_eq!(seen.api_key, "K2");
}

#[test]
fn nothing_listens_until_asked() {
    // A safe start never asks (HostedSheets::new skips start_cache_server),
    // so making the services must not start the server on its own.
    let mut c = client();
    let port = free_port();
    c.backend
        .set_config("SheetsHostCachePort", &port.to_string());
    c.backend.set_config("SheetsHostCache", "true");
    let fresh = SheetsServices::new(c.sheets.settings.clone(), c.sheets.runtime());
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(fresh.listening_port(), 0);
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    fresh.start_web_server();
    wait_for("the server", || fresh.listening_port() == port);
    fresh.server.stop();
}
