//! Added by mutation testing (item 365): the sheet resolver over the network.
//! Reads from the cache service, then the sheet, then the copy held through
//! an outage; warming ahead of demand (through the proxy or within half the
//! budget); the strain report sent out; against a scripted server.

use caspar_common::qt_json;
use caspar_sheets::connection::TemplateSheetConnection;
use caspar_sheets::project::{SheetsProject, SheetsProjectRegistry};
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::rows::{SheetRowsOrigin, Source};
use caspar_sheets::{Device, MemorySettings, Settings};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// (method, path and query, body) of every request.
type Seen = Arc<Mutex<Vec<(String, String, String, String)>>>;
/// method, path -> status, extra headers, body.
type Answer = Arc<dyn Fn(&str, &str) -> (u16, String, String) + Send + Sync>;

async fn serve(answer: Answer) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let answer = answer.clone();
            let log = log.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0u8; 8192];
                let head_end = loop {
                    if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        break at + 4;
                    }
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => request.extend_from_slice(&buffer[..read]),
                    }
                };
                let head = String::from_utf8_lossy(&request[..head_end]).into_owned();
                let length = head
                    .to_ascii_lowercase()
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:").map(str::to_string))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                while request.len() < head_end + length {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => break,
                        Ok(read) => request.extend_from_slice(&buffer[..read]),
                    }
                }
                let mut words = head.split(' ');
                let method = words.next().unwrap_or_default().to_string();
                let path = words.next().unwrap_or_default().to_string();
                let body = String::from_utf8_lossy(&request[head_end..]).into_owned();
                log.lock()
                    .unwrap()
                    .push((method.clone(), path.clone(), body, head.clone()));
                let (status, headers, body) = answer(&method, &path);
                let reply = format!(
                    "HTTP/1.1 {status} X\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            });
        }
    });
    (address, seen)
}

fn resolver(address: &str) -> (SheetDataResolver, Arc<MemorySettings>) {
    let settings = Arc::new(MemorySettings::new());
    settings.set("SheetsCacheUrl", &format!("{address}/cache"));
    let registry = Arc::new(RwLock::new(SheetsProjectRegistry::new()));
    let resolver = SheetDataResolver::new(settings.clone(), registry);
    resolver.set_sheets_api(&format!("{address}/"));
    (resolver, settings)
}

fn project(id: &str) -> SheetsProject {
    SheetsProject {
        name: "LIVE".into(),
        spreadsheet_id: id.into(),
        api_key: "K".into(),
        ..Default::default()
    }
}

const VALUES: &str = r#"{"values":[["NAME","ROLE"],["Ana","host"],["Mia"]]}"#;

fn requests(seen: &Seen, method: &str, part: &str) -> Vec<(String, String)> {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == method && p.contains(part))
        .map(|(_, p, b, _)| (p.clone(), b.clone()))
        .collect()
}

#[tokio::test]
async fn the_cache_answers_first_and_a_moment_later_memory_does() {
    let (address, seen) = serve(Arc::new(|method: &str, path: &str| {
        if method == "GET" && path.starts_with("/cache?spreadsheetId=S1&sheetNumber=LINE%20UP") {
            (
                200,
                "X-Sheet-Cached-At: 2026-09-01T10:00:00Z\r\n".into(),
                r#"[{"NAME":"Ana"},{"NAME":"Mia"}]"#.into(),
            )
        } else {
            (404, String::new(), String::new())
        }
    }))
    .await;
    let (resolver, _) = resolver(&address);
    assert_eq!(resolver.sheets_api(), address);
    assert_eq!(resolver.cache_service_url(), format!("{address}/cache"));

    assert_eq!(
        resolver.fetch_rows(&project(""), "Rows", false).await,
        Err("No sheet project for this template".into())
    );
    assert_eq!(
        resolver.fetch_rows(&project("S1"), "", false).await,
        Err("No sheet project for this template".into())
    );

    let (rows, origin) = resolver
        .fetch_rows(&project("S1"), "LINE UP", false)
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["NAME"], "Mia");
    assert_eq!(origin.source, Source::Cache);
    assert_eq!(origin.cached_at_ms, Some(1_788_256_800_000));
    assert_eq!(origin.columns, ["NAME"]);
    assert!(origin.is_cached());
    assert_eq!(origin.describe(), "cache");
    assert!(
        requests(&seen, "GET", "/v4/").is_empty(),
        "the sheet was not read"
    );
    assert_eq!(resolver.quota_usage().client_calls, 0);

    let again = resolver
        .fetch_rows(&project("S1"), "LINE UP", false)
        .await
        .unwrap();
    assert_eq!(again.0, rows);
    assert_eq!(requests(&seen, "GET", "/cache").len(), 1, "held in memory");
    resolver
        .fetch_rows(&project("S1"), "LINE UP", true)
        .await
        .unwrap();
    assert_eq!(
        requests(&seen, "GET", "/cache").len(),
        2,
        "forced past memory"
    );
}

#[tokio::test]
async fn a_cache_miss_reads_the_sheet_and_warms_the_cache() {
    let (address, seen) = serve(Arc::new(|method: &str, path: &str| {
        if method == "GET" && path.starts_with("/v4/spreadsheets/S1/values/Rows?key=K") {
            (200, String::new(), VALUES.into())
        } else if method == "GET" && path.starts_with("/cache") {
            // An empty copy is a miss too.
            (200, String::new(), "[]".into())
        } else {
            (204, String::new(), String::new())
        }
    }))
    .await;
    let (resolver, _) = resolver(&address);
    let (rows, origin) = resolver
        .fetch_rows(&project("S1"), "Rows", false)
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["ROLE"], "host");
    assert_eq!(rows[1]["ROLE"], "");
    assert_eq!(origin.source, Source::Sheet);
    assert!(!origin.is_cached());
    assert_eq!(origin.describe(), "live");
    assert_eq!(origin.columns, ["NAME", "ROLE"]);

    let warmed = requests(
        &seen,
        "POST",
        "/cache?spreadsheetId=S1&sheetNumber=Rows&via=client",
    );
    assert_eq!(warmed.len(), 1);
    assert_eq!(
        warmed[0].1,
        r#"[{"NAME":"Ana","ROLE":"host"},{"NAME":"Mia","ROLE":""}]"#
    );

    assert_eq!(
        resolver.quota_usage().client_calls,
        1,
        "a sheet read is counted"
    );
    let by_key = resolver.quota_usage_by_key();
    assert_eq!(by_key.len(), 1);
    assert_eq!(by_key[0].key_id, "sheet:S1");
    let strain = qt_json::to_compact(&resolver.strain_report());
    assert!(strain.contains(r#""clientReads":1"#), "{strain}");
}

#[tokio::test]
async fn an_unreachable_sheet_falls_back_to_the_copy_held() {
    let failing = Arc::new(Mutex::new(false));
    let fail = failing.clone();
    let (address, _) = serve(Arc::new(move |method: &str, path: &str| {
        if method == "GET" && path.starts_with("/v4/spreadsheets/S1/values/Rows") {
            if *fail.lock().unwrap() {
                (500, String::new(), String::new())
            } else {
                (200, String::new(), VALUES.into())
            }
        } else if method == "GET" && path.starts_with("/v4/spreadsheets/S1/values/Empty") {
            (200, String::new(), r#"{"values":[["NAME"]]}"#.into())
        } else {
            (404, String::new(), String::new())
        }
    }))
    .await;
    let (resolver, _) = resolver(&address);
    let held = resolver
        .fetch_rows(&project("S1"), "Rows", false)
        .await
        .unwrap();
    *failing.lock().unwrap() = true;
    let (rows, origin) = resolver
        .fetch_rows(&project("S1"), "Rows", true)
        .await
        .unwrap();
    assert_eq!(rows, held.0);
    assert_eq!(origin.source, Source::Memory);
    assert_eq!(origin.describe(), "cache");

    assert_eq!(
        resolver.fetch_rows(&project("S1"), "Other", true).await,
        // `reply->errorString()` (SheetDataResolver.cpp), the key redacted.
        Err(format!(
            "Sheet unreachable: Error transferring {address}/v4/spreadsheets/S1/values/Other?key=REDACTED - server replied: X"
        ))
    );
    assert_eq!(
        resolver.fetch_rows(&project("S1"), "Empty", true).await,
        Err("Tab 'Empty' returned no rows".into())
    );
}

#[tokio::test]
async fn warming_goes_through_the_proxy_or_within_half_the_budget() {
    let (address, seen) = serve(Arc::new(|method: &str, path: &str| {
        if method == "GET" && path.starts_with("/proxy/S1/Rows") {
            (200, String::new(), r#"[{"NAME":"Ana"}]"#.into())
        } else if method == "GET" && path.starts_with("/v4/spreadsheets/S2/values/Rows") {
            (200, String::new(), VALUES.into())
        } else if method == "GET" && path.starts_with("/proxy/S3/") {
            // An error page that happens to look like rows is still an error.
            (500, String::new(), r#"[{"NAME":"error"}]"#.into())
        } else {
            (404, String::new(), String::new())
        }
    }))
    .await;
    let (resolver, settings) = resolver(&address);
    settings.set("SheetsWarmSpacingMs", "10");
    resolver.start();

    // Through the proxy: no budget spent, the rows held and the cache warmed.
    let proxied = SheetsProject {
        proxy_url: format!("{address}/proxy"),
        ..project("S1")
    };
    resolver.note_demand(&proxied, "Rows");
    // A second tab waits its turn behind it.
    resolver.note_demand(&project("S2"), "Rows");
    let mut held = None;
    for _ in 0..100 {
        held = resolver
            .state()
            .fresh_rows("S2|Rows", caspar_sheets::resolver::now_ms());
        if held.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let proxy_rows = resolver
        .state()
        .fresh_rows("S1|Rows", caspar_sheets::resolver::now_ms())
        .expect("warmed through the proxy");
    assert_eq!(proxy_rows.origin.source, Source::Proxy);
    assert_eq!(proxy_rows.origin.describe(), "proxy");
    assert_eq!(
        requests(
            &seen,
            "POST",
            "/cache?spreadsheetId=S1&sheetNumber=Rows&via=client"
        )
        .len(),
        1
    );
    // The budget allows 30 a minute here, so the sheet was read for S2.
    assert!(held.is_some(), "warmed from the sheet within the budget");
    assert_eq!(resolver.quota_usage().client_calls, 1);

    // A proxy that fails leaves the tab to be asked for again.
    let failing = SheetsProject {
        proxy_url: format!("{address}/proxy/"),
        ..project("S3")
    };
    resolver.note_demand(&failing, "Rows");
    for _ in 0..100 {
        if !requests(&seen, "GET", "/proxy/S3/Rows").is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!resolver.state().warmed_at.contains_key("S3|Rows"));

    // Half the budget used: nothing more is read ahead from the sheet.
    // One read by this client and one by a template: two of four.
    resolver.note_template_read("S2");
    settings.set("SheetsQuotaPerMinute", "4");
    assert_eq!(resolver.quota_limit(), 4);
    resolver.note_demand(&project("S2"), "Other");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(requests(&seen, "GET", "/v4/spreadsheets/S2/values/Other").is_empty());
    assert!(resolver.state().warmed_at.contains_key("S2|Other"));
}

#[tokio::test]
async fn strain_goes_out_only_when_there_is_something_to_say() {
    let (address, seen) = serve(Arc::new(|_: &str, _: &str| {
        (200, String::new(), "{}".into())
    }))
    .await;
    let (resolver, settings) = resolver(&address);
    resolver.publish_strain().await;
    assert!(seen.lock().unwrap().is_empty(), "nowhere to send it");

    // Warming the cache needs a sheet, a tab and rows.
    let rows = vec![caspar_sheets::rows::SheetRow::from([(
        "NAME".to_string(),
        "Ana".to_string(),
    )])];
    resolver.warm_cache(&project(""), "Rows", &rows).await;
    resolver.warm_cache(&project("S1"), "", &rows).await;
    resolver.warm_cache(&project("S1"), "Rows", &[]).await;
    assert!(seen.lock().unwrap().is_empty());
    resolver.warm_cache(&project("S1"), "Rows", &rows).await;
    assert_eq!(seen.lock().unwrap().len(), 1);
    seen.lock().unwrap().clear();
    settings.set("SheetsStrainReportUrl", &format!("{address}/strain"));
    assert_eq!(resolver.strain_report_url(), format!("{address}/strain"));
    resolver.publish_strain().await;
    assert!(seen.lock().unwrap().is_empty(), "nothing to say");
    resolver.note_client_read("S1");
    resolver.publish_strain().await;
    let sent = requests(&seen, "POST", "/strain");
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].1.contains(r#""spreadsheetId":"S1""#),
        "{}",
        sent[0].1
    );
}

#[tokio::test]
async fn reads_say_who_they_are_and_a_play_wants_its_tab() {
    let (address, seen) = serve(Arc::new(|_: &str, _: &str| {
        (404, String::new(), String::new())
    }))
    .await;
    let settings: Arc<dyn Settings> = Arc::new(MemorySettings::new());
    let registry = Arc::new(RwLock::new(SheetsProjectRegistry::with_projects(vec![
        project("S1"),
    ])));
    let resolver = SheetDataResolver::new(settings, registry);
    let _ = resolver.http().get(format!("{address}/x")).send().await;
    let head = seen.lock().unwrap()[0].3.to_ascii_lowercase();
    assert!(head.contains("user-agent: casparcg-client"), "{head}");

    resolver.state().connection_cache.insert(
        "Main|LIVE/card".into(),
        TemplateSheetConnection {
            tab: "Rows".into(),
            declared: true,
            blocks: vec![("NAME".into(), 1)],
            ..Default::default()
        },
    );
    assert!(resolver.state().connection_cache["Main|LIVE/card"].is_valid());
    resolver.note_template_played("Main", "LIVE/card");
    assert_eq!(resolver.state().warm_queue_length(), 1);
    assert_eq!(
        resolver.quota_usage().template_calls,
        1,
        "a play stands in for a read"
    );
}

#[test]
fn connections_are_remembered_until_forgotten() {
    let settings: Arc<dyn Settings> = Arc::new(MemorySettings::new());
    let registry = Arc::new(RwLock::new(SheetsProjectRegistry::new()));
    let resolver = SheetDataResolver::new(settings, registry.clone());
    assert!(Arc::ptr_eq(&resolver.registry(), &registry));
    let known = TemplateSheetConnection {
        tab: "Rows".into(),
        declared: true,
        ..Default::default()
    };
    resolver
        .state()
        .connection_cache
        .insert("Main|card".into(), known.clone());
    assert_eq!(resolver.connection_for("Main", "card"), known);
    resolver.forget_connection("Main", "card");
    assert!(!resolver.state().connection_cache.contains_key("Main|card"));
}

#[test]
fn devices_are_found_by_name() {
    let settings = MemorySettings::new();
    settings.set_devices(vec![
        Device {
            name: "Backup".into(),
            template_path: "/b".into(),
        },
        Device {
            name: "Main".into(),
            template_path: "/m".into(),
        },
    ]);
    assert_eq!(settings.device_by_name("Main").template_path, "/m");
    assert_eq!(settings.device_by_name("None"), Device::default());

    let dir = tempfile::tempdir().unwrap();
    let db = caspar_db::Database::open(dir.path().join("Database.s3db")).unwrap();
    let names: Vec<String> = db.get_devices().into_iter().map(|d| d.name).collect();
    let devices: Vec<String> = Settings::devices(&db).into_iter().map(|d| d.name).collect();
    assert_eq!(devices, names);
}

#[test]
fn origins_name_their_source() {
    let origin = |source| SheetRowsOrigin {
        source,
        ..Default::default()
    };
    assert!(origin(Source::Memory).is_cached());
    assert!(!origin(Source::Proxy).is_cached());
    assert_eq!(origin(Source::Memory).describe(), "cache");
}
