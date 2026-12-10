//! Settings > Templates > Pull Packs From A Relay Or GitHub, end to end: the
//! real Settings dialog on the real database, `CoreServices` on the client's
//! real `RelayClient`, and a relay answering on a local socket the way
//! `php/relay/relay.php` does (ping, manifest, fetch, check-in).

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_core::client::{open_database, DatabaseSource};
use caspar_core::EventManager;
use caspar_panel_settings::host::{ServiceEvent, SettingsBackend, SettingsServices};
use caspar_panel_settings::rules::{CommonLayoutRules, CommonPanels};
use caspar_panel_settings::settings_dialog::{Env, SettingsDialog};
use caspar_sheets::Settings;
use caspar_ui::settings_host::{CoreServices, DbBackend};
use caspar_ui::settings_services::relay::RelayService;

const TOKEN: &str = "a-download-token-long-enough";
const FILE: &[u8] = b"<html>news</html>\n";
/// `sha1sum` of [`FILE`].
const FILE_SHA1: &str = "34004edfa91ee932efa4502538a94e297cd2053b";

/// One request as the relay saw it: the path and query, and the token sent.
#[derive(Clone, Debug)]
struct Seen {
    target: String,
    token: String,
}

/// A relay on 127.0.0.1 with one pack, "News", holding one file.
struct Relay {
    url: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Relay {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/relay.php", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut request = Vec::new();
                let mut buf = [0u8; 4096];
                // Headers, then whatever body Content-Length promises.
                loop {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buf[..n]);
                    if let Some(end) = find(&request, b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&request[..end]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&request).to_string();
                let target = text.split(' ').nth(1).unwrap_or("").to_string();
                let token = text
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .starts_with("x-relay-token:")
                            .then(|| l["x-relay-token:".len()..].trim().to_string())
                    })
                    .unwrap_or_default();
                log.lock().unwrap().push(Seen {
                    target: target.clone(),
                    token: token.clone(),
                });
                let (status, body): (&str, Vec<u8>) = if token != TOKEN {
                    ("401 Unauthorized", b"{\"error\":\"token\"}".to_vec())
                } else if target.contains("action=ping") {
                    (
                        "200 OK",
                        br#"{"relay":"Venue relay","packs":1,"canUpload":false}"#.to_vec(),
                    )
                } else if target.contains("action=manifest") {
                    let manifest = format!(
                        r#"{{"packs":[{{"name":"News","version":"7","files":[{{"path":"index.html","sha1":"{}","bytes":{}}}]}}]}}"#,
                        FILE_SHA1,
                        FILE.len()
                    );
                    ("200 OK", manifest.into_bytes())
                } else if target.contains("action=fetch") {
                    ("200 OK", FILE.to_vec())
                } else {
                    ("200 OK", b"{}".to_vec())
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        Relay { url, seen }
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

struct Client {
    runtime: tokio::runtime::Runtime,
    db: Arc<caspar_db::Database>,
    backend: DbBackend,
    services: CoreServices,
    templates: tempfile::TempDir,
}

impl Client {
    fn new() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let db = Arc::new(open_database(&DatabaseSource::Memory).unwrap());
        let templates = tempfile::tempdir().unwrap();
        db.set("TemplatePushPath", templates.path().to_str().unwrap());
        let mut services = CoreServices::new(
            Arc::new(EventManager::new()),
            Some(runtime.handle().clone()),
        );
        services.relay = RelayService::new(db.clone(), Some(runtime.handle().clone()));
        Client {
            runtime,
            backend: DbBackend::new(db.clone()),
            db,
            services,
            templates,
        }
    }

    fn dialog(&mut self) -> SettingsDialog {
        let mut env = Env {
            backend: &mut self.backend,
            services: &mut self.services,
            rules: &CommonLayoutRules,
            panels: &CommonPanels,
        };
        SettingsDialog::open(&mut env, "Templates")
    }

    fn accept(&mut self, dialog: &mut SettingsDialog) {
        let mut env = Env {
            backend: &mut self.backend,
            services: &mut self.services,
            rules: &CommonLayoutRules,
            panels: &CommonPanels,
        };
        dialog.accept(&mut env);
    }

    /// Everything the services report until `done` says so, or 20 s.
    fn wait_for(&mut self, mut done: impl FnMut(&ServiceEvent) -> bool) -> Vec<ServiceEvent> {
        let until = Instant::now() + Duration::from_secs(20);
        let mut events = Vec::new();
        while Instant::now() < until {
            for event in self.services.poll() {
                let finished = done(&event);
                events.push(event);
                if finished {
                    return events;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out; heard {events:#?}");
    }
}

fn progress(event: &ServiceEvent) -> Option<&str> {
    match event {
        ServiceEvent::RelayProgress(line) => Some(line),
        _ => None,
    }
}

#[test]
fn the_dialog_shows_the_settings_as_the_relay_client_reads_them() {
    let mut client = Client::new();
    for (key, value) in [
        ("RelayEnabled", "true"),
        ("RelayUrl", "  github:owner/templates@live  "),
        ("RelayToken", " tok "),
        ("RelayPollMinutes", "0"),
        ("RelayFilesPerPoll", "x"),
        ("RelayPacks", "News, Sport"),
        ("RelayPacksLocal", "true"),
        ("RelayCheckInUrl", " https://relay.example/relay.php "),
        ("RelayCheckInToken", "down"),
        ("RelayCheckInHeartbeat", "-5"),
    ] {
        client.db.set(key, value);
    }
    let s = &mut client.services;
    assert!(s.relay_enabled());
    assert_eq!(s.relay_url(), "github:owner/templates@live");
    assert_eq!(s.relay_token(), "tok");
    assert_eq!(s.relay_poll_minutes(), 15);
    assert_eq!(s.relay_files_per_poll(), 500);
    assert_eq!(s.relay_pack_filter(), ["News", "Sport"]);
    assert!(s.relay_packs_decided_locally());
    assert_eq!(s.relay_check_in_url(), "https://relay.example/relay.php");
    assert_eq!(s.relay_check_in_token(), "down");
    assert_eq!(s.relay_heartbeat_minutes(), 0);
    assert_eq!(s.relay_source_label(), "github.com/owner/templates (live)");
    // RelayClient::lastSummary() before any poll.
    assert_eq!(s.relay_last_summary(), "");

    let dialog = client.dialog();
    let f = &dialog.ok_fields;
    assert_eq!(f.text["RelayUrl"], "github:owner/templates@live");
    assert_eq!(f.int["RelayPollMinutes"], 15);
    assert_eq!(f.int["RelayFilesPerPoll"], 500);
    assert_eq!(f.int["RelayCheckInHeartbeat"], 0);
    assert!(f.check["RelayEnabled"]);
    assert_eq!(f.relay_packs_line.is_empty(), f.relay_packs.is_empty());
    let names: Vec<_> = f.relay_packs.iter().map(|p| p.name.clone()).collect();
    assert_eq!(names, ["News", "Sport"]);
}

#[test]
fn ok_starts_the_relay_and_it_installs_what_the_relay_offers() {
    let relay = Relay::start();
    let mut client = Client::new();
    let mut dialog = client.dialog();
    dialog.ok_fields.check.insert("RelayEnabled", true);
    dialog.ok_fields.text.insert("RelayUrl", relay.url.clone());
    dialog.ok_fields.text.insert("RelayToken", TOKEN.into());
    dialog.ok_fields.int.insert("RelayPollMinutes", 60);
    client.accept(&mut dialog);
    assert_eq!(client.db.get("RelayUrl"), relay.url);
    assert_eq!(client.db.get("RelayEnabled"), "true");

    // Main.cpp's "ask once after five seconds", from the OK alone.
    let started = Instant::now();
    let events = client.wait_for(|e| progress(e) == Some("Relay: 1 file(s) installed"));
    assert!(started.elapsed() >= Duration::from_secs(4));
    assert!(events
        .iter()
        .any(|e| progress(e) == Some("Relay: 1 file(s) to fetch")));
    let installed = client.templates.path().join("News").join("index.html");
    assert_eq!(std::fs::read(&installed).unwrap(), FILE);
    let seen = relay.seen();
    assert!(seen.iter().all(|s| s.token == TOKEN), "{seen:?}");
    assert!(seen[0].target.ends_with("relay.php?action=manifest"));
    assert!(seen
        .iter()
        .any(|s| s.target.contains("action=fetch&pack=News&path=index.html")));

    // The Server Status panel's relay row reads the same client.
    let status = client.services.relay.status(chrono::Local::now());
    assert!(status.enabled && status.last_check_ok && !status.busy && !status.is_github);
    assert_eq!(status.last_summary, "1 file(s) installed");
    assert!(status.seconds_since_last_run.is_some_and(|s| s < 10));
    assert_eq!(client.services.relay_last_summary(), "1 file(s) installed");

    // Check now: nothing has changed since.
    assert!(client.services.relay_check_now());
    client.wait_for(|e| progress(e) == Some("Relay: already up to date"));

    // Off again: OK stops the timer, so nothing more is asked for.
    dialog.ok_fields.check.insert("RelayEnabled", false);
    client.accept(&mut dialog);
    let asked = relay.seen().len();
    std::thread::sleep(Duration::from_secs(6));
    assert_eq!(relay.seen().len(), asked);
    drop(client.runtime);
}

#[test]
fn test_get_packs_and_the_check_in_test_answer_the_dialog() {
    let relay = Relay::start();
    let mut client = Client::new();
    client.db.set("RelayUrl", &relay.url);
    client.db.set("RelayToken", TOKEN);

    client.services.relay_ping();
    client
        .wait_for(|e| progress(e) == Some("Relay: reached \"Venue relay\", 1 pack(s) available."));

    client.services.relay_list_packs();
    let events = client.wait_for(|e| matches!(e, ServiceEvent::PacksListed { .. }));
    let Some(ServiceEvent::PacksListed {
        packs,
        source_assigns,
        error,
        ..
    }) = events.last()
    else {
        unreachable!()
    };
    assert_eq!(error, "");
    assert!(!source_assigns);
    assert_eq!(packs.len(), 1);
    assert_eq!(
        (
            packs[0].name.as_str(),
            packs[0].version.as_str(),
            packs[0].files
        ),
        ("News", "7", 1)
    );

    // The pull relay is its own logbook: the check-in test reaches it.
    client.services.relay_ping_check_in();
    let events = client.wait_for(|e| matches!(e, ServiceEvent::CheckInTested { .. }));
    let Some(ServiceEvent::CheckInTested { line, ok }) = events.last() else {
        unreachable!()
    };
    assert!(*ok, "{line}");
    assert!(line.starts_with("Reached \"Venue relay\". Download token accepted."));

    // A wrong token is reported as the relay's refusal.
    client.db.set("RelayToken", "wrong");
    client.services.relay_ping();
    client.wait_for(|e| progress(e) == Some("Source: the token was refused"));
}

#[test]
fn the_dialog_fills_its_pack_list_from_get_packs() {
    let relay = Relay::start();
    let mut client = Client::new();
    let mut dialog = client.dialog();
    dialog.ok_fields.text.insert("RelayUrl", relay.url.clone());
    dialog.ok_fields.text.insert("RelayToken", TOKEN.into());
    // What Get packs does: write what is typed, then ask.
    dialog.ok_fields.apply_relay_fields(&mut client.backend);
    assert_eq!(client.backend.config("RelayToken"), TOKEN);
    client.services.relay_list_packs();
    let until = Instant::now() + Duration::from_secs(20);
    while dialog.ok_fields.relay_packs.is_empty() && Instant::now() < until {
        let mut env = Env {
            backend: &mut client.backend,
            services: &mut client.services,
            rules: &CommonLayoutRules,
            panels: &CommonPanels,
        };
        dialog.handle_events(&mut env);
        std::thread::sleep(Duration::from_millis(20));
    }
    let names: Vec<_> = dialog
        .ok_fields
        .relay_packs
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(names, ["News"]);
}

#[test]
fn check_now_with_nothing_configured_says_so_and_returns_false() {
    let mut client = Client::new();
    assert!(!client.services.relay_check_now());
    client.wait_for(|e| progress(e) == Some("No address or no token, nothing to poll."));

    // An address and a token but no template folder anywhere.
    let relay = Relay::start();
    client.db.set("RelayUrl", &relay.url);
    client.db.set("RelayToken", TOKEN);
    client.db.set("TemplatePushPath", "");
    assert!(!client.services.relay_check_now());
    client.wait_for(|e| progress(e) == Some("No template folder is configured on this machine."));
    assert!(relay.seen().is_empty());
}

#[test]
fn without_a_runtime_nothing_reaches_the_network() {
    let mut services = CoreServices::new(Arc::new(EventManager::new()), None);
    services.relay_start();
    services.relay_ping();
    assert!(!services.relay_check_now());
    assert!(services.poll().is_empty());
}
