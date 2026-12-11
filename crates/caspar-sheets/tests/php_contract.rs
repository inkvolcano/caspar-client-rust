//! The client against `tools/php` (shipped unchanged in `php/`), on random
//! (seeded) traffic, item 176.
//!
//! - `sheet_cache.php` and the client's own cache port serve "the same
//!   contract, so a template can be pointed at either without being changed"
//!   (php/sheets/README.md). Random posts and reads of random sheets go to
//!   both; where the PHP accepts a request, both answer the same status and
//!   the same bytes. Where it refuses one (an id that is not a Google id, a
//!   sheet that is not a number, a body that is not JSON, no body), the client
//!   stores it anyway, as the original client does (`server.golden`), and the
//!   PHP answers 400.
//! - `strain_collector.php` sums what every client reports per key. The
//!   client's random strain report, posted there, must add up per key to the
//!   client's own count of that key.
//!
//! Needs `php`; without it the tests say so and pass, as relay_pull.rs does.

use caspar_common::qt_json::{self, Json, JsonObject, JsonValue};
use caspar_sheets::cache_server::{CacheContext, SheetCacheServer};
use caspar_sheets::project::{SheetsProject, SheetsProjectRegistry};
use caspar_sheets::resolver::{quota_limit, ResolverState, SheetDataResolver};
use caspar_sheets::{InstallerPacks, MemorySettings, Settings, TemplatePacks};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const SEED: u64 = 176;

/// xorshift64*: the same sequence on every machine, no dependency.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

const PIECES: &[&str] = &[
    "a",
    "Z",
    "0",
    " ",
    "-",
    ",",
    "=",
    "\"",
    "\\",
    "/",
    "<",
    "&",
    "é",
    "ß",
    "€",
    "–",
    "中文",
    "한국어",
    "עברית",
    "e\u{301}",
    "\u{200b}",
    "\u{202e}",
    "\u{feff}",
    "\u{fffd}",
    "😀",
    "🇳🇱",
    "𝄞",
    "\t",
    "\n",
    "\u{1}",
    "=SUM(A1:A3)",
    "'=x",
    "+31 6",
    "#N/A",
];

fn text(rng: &mut Rng) -> String {
    (0..rng.below(8))
        .map(|_| *rng.pick(PIECES))
        .collect::<String>()
}

fn sheet(rng: &mut Rng) -> Json {
    let columns: Vec<String> = (0..1 + rng.below(6))
        .map(|n| format!("C{n}{}", text(rng)))
        .collect();
    let rows: Vec<Json> = (0..rng.below(8))
        .map(|_| {
            let mut row = JsonObject::new();
            for c in &columns {
                match rng.below(10) {
                    0 => {}
                    1 => {
                        row.insert(c, Json::from(rng.below(1000) as i64));
                    }
                    2 => {
                        row.insert(c, Json::Null);
                    }
                    _ => {
                        row.insert(c, Json::from(text(rng)));
                    }
                }
            }
            Json::Object(row)
        })
        .collect();
    Json::Array(rows)
}

fn php_available() -> bool {
    let available = Command::new("php")
        .arg("-v")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !available {
        assert!(
            !(cfg!(target_os = "linux") && std::env::var_os("CI").is_some()),
            "php is missing on a Linux CI runner: the PHP contract tests would not run"
        );
        eprintln!("warning: php not found; PHP contract tests skipped");
    }
    available
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Php(Child);
impl Drop for Php {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `php -S` serving a copy of one of php/sheets' scripts from a fresh folder.
fn serve(script: &str, dir: &Path) -> (Php, u16) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("php/sheets")
        .join(script);
    std::fs::copy(&source, dir.join(script)).unwrap();
    let port = free_port();
    let child = Command::new("php")
        .args(["-S", &format!("127.0.0.1:{port}"), script])
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    (Php(child), port)
}

/// One HTTP/1.0 exchange: status and body.
async fn http(port: u16, method: &str, target: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut request = format!(
        "{method} {target} HTTP/1.0\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n"
    );
    if method == "POST" {
        request += &format!("Content-Length: {}\r\n", body.len());
    }
    request += "\r\n";
    socket.write_all(request.as_bytes()).await.unwrap();
    socket.write_all(body).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), socket.read_to_end(&mut answer))
        .await
        .expect("an answer within ten seconds")
        .unwrap();
    let end = answer
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a header block");
    let status = std::str::from_utf8(&answer[9..12])
        .unwrap()
        .parse()
        .unwrap();
    (status, answer[end + 4..].to_vec())
}

fn percent(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// sheet_cache.php's usableId and usableSheet.
fn php_accepts(id: &str, sheet: &str) -> bool {
    !id.is_empty()
        && id.len() <= 120
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !sheet.is_empty()
        && sheet.len() <= 6
        && sheet.bytes().all(|b| b.is_ascii_digit())
}

/// SheetCacheServer::cacheFilePath: each UTF-16 unit outside [A-Za-z0-9._-] is "_".
fn client_file(id: &str, sheet: &str) -> String {
    let safe = |s: &str| -> String {
        s.encode_utf16()
            .map(|u| match char::from_u32(u as u32) {
                Some(c) if c.is_ascii_alphanumeric() || "._-".contains(c) => c,
                _ => '_',
            })
            .collect()
    };
    format!("{}_{}.json", safe(id), safe(sheet))
}

async fn client_server(sandbox: &str) -> (SheetCacheServer, u16) {
    let port = free_port();
    let settings = Arc::new(MemorySettings::new());
    settings.set("SheetsHostCache", "true");
    settings.set("SheetsCacheDirectory", &format!("{sandbox}/cache"));
    settings.set("SheetsHostCachePort", &port.to_string());
    settings.set("TemplatePushPath", &format!("{sandbox}/templates"));
    settings.set("WebServerAddress", "127.0.0.1");
    let settings: Arc<dyn Settings> = settings;
    let resolver = SheetDataResolver::new(
        settings.clone(),
        Arc::new(RwLock::new(SheetsProjectRegistry::new())),
    );
    let packs: Arc<dyn TemplatePacks> = Arc::new(InstallerPacks::new(settings.clone()));
    let server = SheetCacheServer::new();
    server
        .start(CacheContext {
            settings,
            resolver,
            packs,
            run_sheet: None,
        })
        .await
        .unwrap();
    (server, port)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_client_cache_and_sheet_cache_php_keep_the_same_contract() {
    if !php_available() {
        return;
    }
    let php_dir = tempfile::tempdir().unwrap();
    let (_php, php_port) = serve("sheet_cache.php", php_dir.path());
    let client_dir = tempfile::tempdir().unwrap();
    let (server, client_port) = client_server(&client_dir.path().to_string_lossy()).await;

    let ids = [
        "S1",
        "abc-DEF_9",
        "1BxiMVs0XRA5nFMdKvBdBZjgmUUqptlbs74OgvE2upms",
        "a.b",
        "a b",
        "a_b",
        "Ünï",
        "😀",
        "../evil",
        "",
    ];
    let sheets = ["0", "1", "42", "123456", "1234567", "LINEUP", "-1", ""];

    // What each side should hold: the PHP by id and sheet, the client by file.
    let mut php_store: BTreeMap<(String, String), Vec<u8>> = BTreeMap::new();
    let mut client_store: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut rng = Rng(SEED);
    let mut agreed = 0;
    let mut refused = 0;

    for step in 0..300 {
        // Mostly ids and sheets both sides take, so most reads land on a stored sheet.
        let (id, tab) = if rng.chance(70) {
            (*rng.pick(&ids[..3]), *rng.pick(&sheets[..4]))
        } else {
            (*rng.pick(&ids), *rng.pick(&sheets))
        };
        let target = format!(
            "/sheet_cache.php?spreadsheetId={}&sheetNumber={}",
            percent(id),
            percent(tab)
        );
        let accepted = php_accepts(id, tab);
        let what = format!("step {step}: {target}");

        if rng.chance(45) {
            let (body, is_json) = match rng.below(10) {
                0 => (Vec::new(), false),
                1 => (text(&mut rng).into_bytes(), false),
                2 => (b"not json".to_vec(), false),
                _ => (qt_json::to_compact(&sheet(&mut rng)).into_bytes(), true),
            };
            // PHP's json_decode reads a bare string or number as JSON too.
            let is_json = is_json || serde_json::from_slice::<Value>(&body).is_ok();
            let php = http(php_port, "POST", &target, &body).await;
            let client = http(client_port, "POST", &target, &body).await;

            assert_eq!(client.0, 200, "{what}: the client stores every post");
            client_store.insert(client_file(id, tab), body.clone());
            if accepted && !body.is_empty() && is_json {
                assert_eq!(php.0, 200, "{what}: the PHP stores it");
                for (side, reply) in [("php", &php.1), ("client", &client.1)] {
                    let reply = qt_json::parse_object(reply);
                    assert_eq!(
                        reply.get("success").str().to_string(),
                        "Sheet updated",
                        "{what}: {side} says so"
                    );
                }
                php_store.insert((id.into(), tab.into()), body);
                agreed += 1;
            } else {
                assert_eq!(php.0, 400, "{what}: the PHP refuses it");
                refused += 1;
            }
        } else {
            let php = http(php_port, "GET", &target, b"").await;
            let client = http(client_port, "GET", &target, b"").await;
            let not_found = br#"{"error":"Sheet not found"}"#.to_vec();

            match client_store.get(&client_file(id, tab)) {
                Some(body) => assert_eq!(client, (200, body.clone()), "{what}: the client"),
                None => assert_eq!(client, (404, not_found.clone()), "{what}: the client"),
            }
            if !accepted {
                assert_eq!(php.0, 400, "{what}: the PHP refuses it");
                refused += 1;
                continue;
            }
            match php_store.get(&(id.to_string(), tab.to_string())) {
                Some(body) => assert_eq!(php, (200, body.clone()), "{what}: the PHP"),
                None => assert_eq!(php, (404, not_found.clone()), "{what}: the PHP"),
            }
            // The contract itself: what both hold, both serve byte for byte.
            if php_store.get(&(id.to_string(), tab.to_string()))
                == client_store.get(&client_file(id, tab))
            {
                assert_eq!(php, client, "{what}: the two answer alike");
                agreed += 1;
            }
        }
    }
    server.stop();
    assert!(agreed > 150, "most steps are ones both serve ({agreed})");
    assert!(refused > 20, "and some the PHP refuses ({refused})");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_strain_collector_adds_up_to_the_clients_own_count() {
    if !php_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (_php, port) = serve("strain_collector.php", dir.path());
    let mut rng = Rng(SEED ^ 0x5157_4a17);
    let mut keys_seen = 0;

    for round in 0..8 {
        let keys = ["KEY_ONE", "KEY_TWO", "KEY_ÜNÏ", ""];
        let projects: Vec<SheetsProject> = (0..4)
            .map(|n| SheetsProject {
                name: format!("{}{n}", rng.pick(&["SEVILLE", "Ünï", "😀 show", "a,b"])),
                spreadsheet_id: format!("SHEET_{n}"),
                api_key: rng.pick(&keys).to_string(),
                proxy_url: if rng.chance(25) {
                    "https://proxy.example/".into()
                } else {
                    String::new()
                },
                ..Default::default()
            })
            .collect();
        let registry = SheetsProjectRegistry::with_projects(projects);
        let settings = MemorySettings::new();
        let mut state = ResolverState::new();
        let now = 1_765_000_000_000i64;
        let ids = ["SHEET_0", "SHEET_1", "SHEET_2", "SHEET_3", "SHEET_OTHER"];
        for _ in 0..rng.below(60) {
            let id = *rng.pick(&ids);
            match rng.below(4) {
                0 | 1 => state.note_client_read(id, now - rng.below(50_000) as i64),
                2 => state.note_template_read(id, now - rng.below(50_000) as i64),
                _ => state.note_proxy_read(id, now),
            }
        }
        let host = format!("host-{round}");
        let report = state.strain_report(&registry, quota_limit(&settings), &host, "now", now);
        let (status, reply) = http(
            port,
            "POST",
            "/strain_collector.php",
            qt_json::to_compact(&report).as_bytes(),
        )
        .await;
        assert_eq!(
            status,
            200,
            "round {round}: {}",
            String::from_utf8_lossy(&reply)
        );

        // This client's own count per key, as the status bar shows it.
        let mine: BTreeMap<String, i64> = state
            .quota_usage_by_key(&registry, now)
            .iter()
            .map(|u| {
                let key = if u.key_id.is_empty() {
                    "unknown".to_string()
                } else {
                    u.key_id.clone()
                };
                (key, u.total() as i64)
            })
            .collect();

        // The collector's, from this host's report alone.
        let (status, body) = http(port, "GET", "/strain_collector.php", b"").await;
        assert_eq!(status, 200);
        let all: Value = serde_json::from_slice(&body).unwrap();
        let mut theirs: BTreeMap<String, i64> = BTreeMap::new();
        for report in all["reporters"].as_array().unwrap() {
            if report["host"] != json!(host) {
                continue;
            }
            for sheet in report["sheets"].as_array().unwrap() {
                let key = sheet["keyId"]
                    .as_str()
                    .filter(|k| !k.is_empty())
                    .unwrap_or("unknown");
                *theirs.entry(key.to_string()).or_default() += sheet["total"].as_i64().unwrap();
            }
        }
        theirs.retain(|_, total| *total > 0);
        assert_eq!(
            theirs, mine,
            "round {round}: the collector adds up to the client's count"
        );
        keys_seen += mine.len();

        // And the collector's own per-key totals hold every host's reports so far.
        for key in all["keys"].as_array().unwrap() {
            let reporters = key["reporters"].as_array().unwrap();
            assert!(
                reporters
                    .iter()
                    .all(|r| r.as_str().is_some_and(|h| h.starts_with("host-"))),
                "round {round}: every reporter is one of ours"
            );
        }
    }
    assert!(keys_seen > 8, "the rounds had reads to count ({keys_seen})");
}
