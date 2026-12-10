//! SheetCacheServer's and SheetDataResolver's log lines
//! (docs/log-messages.md).

use std::sync::{Arc, RwLock};

use caspar_log::capture;
use caspar_sheets::cache_server::{cache_directory, CacheContext, SheetCacheServer};
use caspar_sheets::project::{SheetsProject, SheetsProjectRegistry};
use caspar_sheets::resolver::{warm_key, SheetDataResolver};
use caspar_sheets::rows::{SheetRowsOrigin, Source};
use caspar_sheets::{InstallerPacks, MemorySettings, Settings, TemplatePacks};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn context(settings: Arc<MemorySettings>) -> CacheContext {
    let settings: Arc<dyn Settings> = settings;
    let resolver = SheetDataResolver::new(
        settings.clone(),
        Arc::new(RwLock::new(SheetsProjectRegistry::new())),
    );
    let packs: Arc<dyn TemplatePacks> = Arc::new(InstallerPacks::new(settings.clone()));
    CacheContext {
        settings,
        resolver,
        packs,
        run_sheet: None,
    }
}

#[tokio::test(flavor = "current_thread")]
async fn hosting_the_cache_says_where_or_why_not() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let settings = Arc::new(MemorySettings::new());
    settings.set("SheetsHostCache", "true");
    settings.set("SheetsHostCachePort", &port.to_string());
    settings.set("WebServerAddress", "127.0.0.1");
    settings.set(
        "SheetsCacheDirectory",
        &dir.path().join("cache").to_string_lossy(),
    );

    capture::start();
    let server = SheetCacheServer::new();
    server.start(context(settings.clone())).await.unwrap();
    let files = cache_directory(&*settings);
    assert_eq!(
        capture::taken(),
        [format!(
            "[D] Hosting the sheet cache on port {port}, files in {files}"
        )]
    );

    // A second server on the same port cannot have it.
    let second = SheetCacheServer::new();
    assert!(second.start(context(settings)).await.is_err());
    let logged = capture::taken();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(
        logged[0].starts_with(&format!(
            "[W] Unable to host the sheet cache on port {port}: "
        )),
        "{}",
        logged[0]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn an_unreachable_sheet_answers_from_the_held_copy_and_says_so() {
    let dead = format!("http://127.0.0.1:{}", free_port());
    let settings = Arc::new(MemorySettings::new());
    settings.set("SheetsCacheUrl", &format!("{dead}/cache"));
    let settings: Arc<dyn Settings> = settings;
    let resolver = SheetDataResolver::new(
        settings,
        Arc::new(RwLock::new(SheetsProjectRegistry::new())),
    );
    resolver.set_sheets_api(&dead);
    let project = SheetsProject {
        spreadsheet_id: "SHEET1".into(),
        api_key: "key".into(),
        ..Default::default()
    };
    let rows = vec![[("Name".to_string(), "Ada".to_string())]
        .into_iter()
        .collect()];
    let origin = SheetRowsOrigin {
        source: Source::Sheet,
        cached_at_ms: Some(0),
        columns: vec!["Name".into()],
    };
    resolver.state().hold(
        warm_key("SHEET1", "Crew"),
        rows.clone(),
        origin,
        chrono::Utc::now().timestamp_millis(),
    );

    capture::start();
    let (answer, origin) = resolver.fetch_rows(&project, "Crew", true).await.unwrap();
    assert_eq!(answer, rows);
    assert_eq!(origin.source, Source::Memory);
    let logged = capture::taken();
    assert_eq!(logged.len(), 1, "{logged:?}");
    let epoch = chrono::DateTime::from_timestamp_millis(0)
        .unwrap()
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    assert!(
        logged[0].starts_with("[W] Sheet SHEET1 tab Crew unreachable (")
            && logged[0].ends_with(&format!("); answering from the copy held since {epoch}")),
        "{}",
        logged[0]
    );
}
