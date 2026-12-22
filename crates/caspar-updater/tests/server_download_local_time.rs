//! Added by mutation testing (item 364): the Published column shows a
//! release's UTC date in local time and a nightly's listing time as written.
//! Its own test binary, because it sets TZ for the whole process.

use std::sync::Arc;

use caspar_updater::host::{DeviceModel, Devices, Settings};
use caspar_updater::http::scripted::ScriptedHttp;
use caspar_updater::server_download::{Row, ServerDownload};

struct NoSettings;
impl Settings for NoSettings {
    fn get(&self, _: &str) -> String {
        String::new()
    }
    fn set(&self, _: &str, _: &str) {}
}

struct NoDevices;
impl Devices for NoDevices {
    fn all(&self) -> Vec<DeviceModel> {
        Vec::new()
    }
    fn set_server_path(&self, _: &str, _: &str) {}
    fn connect_if_disconnected(&self, _: &str) {}
}

#[tokio::test]
async fn published_dates_are_local_time() {
    // Two hours ahead of UTC all year (no daylight saving rules given).
    // Edition 2021: set_var is safe, and this binary runs this one test.
    std::env::set_var("TZ", "XYZ-2");
    let http = ScriptedHttp::new();
    http.route(
        "GET",
        "https://api.github.com/",
        200,
        r#"[{"tag_name":"v2.5.1-stable","published_at":"2025-09-01T10:00:00Z","assets":[{"name":"casparcg-server-v2.5.1-windows.zip","size":1,"browser_download_url":"https://github.com/dl/2.5.1.zip"}]}]"#,
    );
    let nightlies = "https://casparcg.com/builds/CasparCG%20Server/";
    http.route(
        "GET",
        &format!("{nightlies}master/"),
        200,
        r#"<a href="casparcg-server-fe19ac0d1-windows.zip">x</a>   2026-10-15 03:12  296M"#,
    );
    http.route("GET", nightlies, 200, r#"<a href="master/">master/</a>"#);
    let mut d = ServerDownload::new(
        "Studio",
        Arc::new(NoSettings),
        Arc::new(NoDevices),
        Arc::new(http),
    );
    d.refresh().await;
    let published: Vec<String> = d
        .rows()
        .into_iter()
        .filter_map(|r| match r {
            Row::Build { published, .. } => Some(published),
            _ => None,
        })
        .collect();
    let local = if cfg!(windows) {
        // TZ means nothing there: this machine's own zone.
        chrono::DateTime::parse_from_rfc3339("2025-09-01T10:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
            .to_string()
    } else {
        "2025-09-01 12:00".to_string()
    };
    assert_eq!(published, [local.as_str(), "2026-10-15 03:12"]);
}
