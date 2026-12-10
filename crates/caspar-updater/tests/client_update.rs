//! Check for Updates, end to end against a scripted GitHub: what is offered,
//! what is said, what is sent, and that nothing unverified is ever kept.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use caspar_common::client_release as cr;
use caspar_updater::client_update::{self, ClientUpdater, UpdaterEnv};
use caspar_updater::host::Settings;
use caspar_updater::http::scripted::ScriptedHttp;
use sha2::{Digest, Sha256};

#[derive(Default)]
struct MapSettings(Mutex<HashMap<String, String>>);

impl MapSettings {
    fn with(pairs: &[(&str, &str)]) -> Arc<Self> {
        let s = MapSettings::default();
        for (k, v) in pairs {
            s.set(k, v);
        }
        Arc::new(s)
    }
}

impl Settings for MapSettings {
    fn get(&self, name: &str) -> String {
        self.0
            .lock()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }
    fn set(&self, name: &str, value: &str) {
        self.0.lock().unwrap().insert(name.into(), value.into());
    }
}

const API: &str = "https://api.github.com/repos/inkvolcano/casparcg-builds/releases?per_page=50";
const PACKAGE: &[u8] = b"PK\x03\x04 pretend this is build 209 of the client";

fn env(dir: &tempfile::TempDir, can_install: bool) -> UpdaterEnv {
    let app = dir
        .path()
        .join("install")
        .to_string_lossy()
        .replace('\\', "/");
    std::fs::create_dir_all(&app).unwrap();
    UpdaterEnv {
        app_exe: format!("{app}/casparcg-client.exe"),
        app_dir: app,
        home: dir.path().join("home").to_string_lossy().replace('\\', "/"),
        version: (2, 3, 1, 208),
        platform: "windows".into(),
        can_install,
    }
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn release(tag: &str, notes: &str, with_sums: bool) -> String {
    let asset = format!("casparcg-client-{tag}-windows.zip");
    let mut assets = vec![
        format!(r#"{{"name":"{asset}","url":"https://api.github.com/assets/{tag}/zip"}}"#),
        format!(
            r#"{{"name":"casparcg-client-{tag}-symbols.zip","url":"https://api.github.com/assets/{tag}/symbols"}}"#
        ),
    ];
    if with_sums {
        assets.push(format!(
            r#"{{"name":"SHA256SUMS.txt","url":"https://api.github.com/assets/{tag}/sums"}}"#
        ));
    }
    format!(
        r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"body":{},"assets":[{}]}}"#,
        serde_json::to_string(notes).unwrap(),
        assets.join(",")
    )
}

/// The release list of a repository.
fn list_url(source: &str) -> String {
    format!("https://api.github.com/repos/{source}/releases?per_page=50")
}

/// The C++ client's repository publishes `releases`; every other source this
/// build asks has published nothing yet.
fn github(releases: &[String]) -> ScriptedHttp {
    github_answering(200, format!("[{}]", releases.join(",")))
}

/// The C++ client's repository answers `status` and `body`; every other source
/// has published nothing yet.
fn github_answering(status: u16, body: String) -> ScriptedHttp {
    let http = ScriptedHttp::new();
    http.route("GET", API, status, body);
    for source in cr::allowed_sources() {
        if source != cr::ORIGINAL_SOURCE {
            http.route("GET", &list_url(source), 200, "[]");
        }
    }
    http
}

/// How many release lists a check asks for before anything else is fetched.
fn lists_asked() -> usize {
    client_update::sources(MapSettings::with(&[]).as_ref()).len()
}

fn updater(
    dir: &tempfile::TempDir,
    settings: Arc<MapSettings>,
    http: &ScriptedHttp,
) -> ClientUpdater {
    ClientUpdater::new(env(dir, true), settings, Arc::new(http.clone()))
}

#[tokio::test]
async fn every_published_build_is_offered_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let http = github(&[
        release("v2.3.1-207", "## What's new\n\n- old", true),
        release(
            "v2.3.1-210",
            "## What's new\n\n- ten\n\n## Fixes\n- x",
            true,
        ),
        release("v2.3.1-208", "running", true),
        release("v2.3.1-209", "## What's new\n\n- nine", true),
        r#"{"tag_name":"v2.3.1-211","draft":false,"prerelease":true,"assets":[]}"#.to_string(),
        r#"{"tag_name":"v9.9.9","draft":true,"assets":[]}"#.to_string(),
        r#"{"tag_name":"not a version","assets":[{"name":"x-windows.zip"}]}"#.to_string(),
    ]);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    assert_eq!(u.said.text, "Nothing has been checked yet.");

    u.check().await;

    assert_eq!(
        u.labels,
        vec![
            "2.3.1 build 210  (newest)",
            "2.3.1 build 209  (newer)",
            "2.3.1 build 208  (running now)",
            "2.3.1 build 207  (older: roll back)",
        ],
        "drafts, pre-releases and unreadable tags are left out"
    );
    assert_eq!(
        u.said.text,
        "2.3.1 build 210 is available. You are on 2.3.1 build 208."
    );
    assert_eq!(
        u.notes.as_deref(),
        Some("# What's new\n\n## 2.3.1 build 210\n\n- ten\n\n## 2.3.1 build 209\n\n- nine"),
        "an operator two builds behind sees both builds' news, newest first"
    );
    assert!(u.buttons().download);

    // The request, header for header, as the original sends it.
    let request = &http.requests()[0];
    assert_eq!(request.url, API);
    assert_eq!(
        request.headers,
        vec![
            (
                "Accept".to_string(),
                "application/vnd.github+json".to_string()
            ),
            ("X-GitHub-Api-Version".to_string(), "2022-11-28".to_string()),
            ("User-Agent".to_string(), "CasparCG-Client".to_string()),
        ],
        "a public repository is asked without a token"
    );

    u.choose(3);
    assert_eq!(u.download_label, "Download to Roll Back");
    assert!(u
        .said
        .text
        .starts_with("2.3.1 build 207 is older than the build running now, 2.3.1 build 208."));
    assert_eq!(
        u.notes.as_deref(),
        Some("## What's new\n\n- old"),
        "a rollback shows its own notes"
    );

    u.choose(2);
    assert_eq!(u.said.text, "2.3.1 build 208 is the build running now.");
    assert!(
        !u.buttons().download,
        "the running build is not downloaded again"
    );
}

#[tokio::test]
async fn up_to_date_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let http = github(&[release("v2.3.1-208", "", true)]);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    assert_eq!(
        u.said.text,
        "Up to date. 2.3.1 build 208 is the newest published build. Choose an older one in the list to roll back."
    );
    assert_eq!(u.notes, None, "no notes, no notes box");
}

// difference: updater/network-error-texts-close-qt-s
#[tokio::test]
async fn failures_are_said_in_the_originals_words() {
    let dir = tempfile::tempdir().unwrap();
    let settings = MapSettings::with(&[("UpdateToken", " secret ")]);

    for (status, said) in [
        (404, "No such repository, or it is private and needs a token."),
        (401, "The token was refused. It needs read access to that repository."),
        (403, "The token was refused. It needs read access to that repository."),
        (
            500,
            "Could not reach it: Error transferring https://api.github.com/repos/inkvolcano/casparcg-builds/releases?per_page=50 - server replied: Internal Server Error",
        ),
    ] {
        let http = github_answering(status, "{}".into());
        let mut u = updater(&dir, settings.clone(), &http);
        u.check().await;
        assert_eq!(u.said.text, said);
        assert!(u.said.problem);
        assert_eq!(
            http.requests()[0].header_value("Authorization"),
            Some("Bearer secret"),
            "a token is sent trimmed"
        );
    }

    let http = ScriptedHttp::new();
    let mut u = updater(&dir, settings.clone(), &http);
    u.check().await;
    assert_eq!(u.said.text, "Could not reach it: Connection refused");

    let http = github(&[]);
    let mut u = updater(&dir, settings.clone(), &http);
    u.check().await;
    assert_eq!(
        u.said.text,
        "That repository has published no releases yet."
    );

    let http =
        github(&[r#"{"tag_name":"v2.3.1-300","assets":[{"name":"casparcg-client.deb"}]}"#.into()]);
    let mut u = updater(&dir, settings, &http);
    u.check().await;
    assert_eq!(
        u.said.text,
        "Nothing published there has a package for windows."
    );
}

// difference: updater/stored-updatesource-not-allowed-cleared
#[tokio::test]
async fn a_source_off_the_list_is_cleared_and_said_to_be() {
    let dir = tempfile::tempdir().unwrap();
    let http = github(&[release("v2.3.1-209", "", true)]);
    let settings = MapSettings::with(&[("UpdateSource", "github:evil/builds")]);
    let mut u = updater(&dir, settings.clone(), &http);
    assert!(u.said.problem);
    assert!(u
        .said
        .text
        .starts_with("A different update source was configured, and has been cleared"));
    assert_eq!(settings.get("UpdateSource"), "", "the row is cleared");
    assert_eq!(u.source(), cr::default_source());
    u.check().await;
    assert!(
        http.requests().iter().all(|r| !r.url.contains("evil")),
        "the fixed sources are asked, not the configured one"
    );

    // Said once: the next opening has nothing to say about it.
    let again = updater(&dir, settings, &http);
    assert_eq!(again.said.text, "Nothing has been checked yet.");

    let u = updater(
        &dir,
        MapSettings::with(&[("UpdateSource", "github:InkVolcano/casparcg-builds@main")]),
        &http,
    );
    assert_eq!(
        u.source(),
        "InkVolcano/casparcg-builds",
        "an allowed source in another case is honoured"
    );
    assert!(!u.said.problem);
}

// difference: updater/stored-updatesource-not-allowed-cleared
#[tokio::test]
async fn the_cpp_clients_update_source_row_is_never_warned_about() {
    // What a venue upgraded from the C++ client may have stored. Whatever this
    // build was compiled to ask, it is not a problem, and the row stays for
    // the C++ client to read after a rollback.
    let dir = tempfile::tempdir().unwrap();
    let http = github(&[release("v2.3.1-209", "", true)]);
    for stored in [
        "inkvolcano/casparcg-builds",
        "github:inkvolcano/casparcg-builds@main",
    ] {
        let settings = MapSettings::with(&[("UpdateSource", stored)]);
        let mut u = updater(&dir, settings.clone(), &http);
        assert_eq!(u.said.text, "Nothing has been checked yet.");
        assert!(!u.said.problem);
        assert_eq!(settings.get("UpdateSource"), stored, "left as it is");
        u.check().await;
        assert!(!u.said.problem, "{}", u.said.text);
    }
}

// difference: updater/every-compiled-source-asked-each-check
#[tokio::test]
async fn every_compiled_in_source_is_asked_and_merged() {
    if cr::allowed_sources().len() < 2 {
        // Releases have one source (KNOWN_SOURCES); CI compiles this test
        // once more with two (ci.yml) to keep the merging tested.
        return;
    }
    let second = cr::allowed_sources()[1];
    let dir = tempfile::tempdir().unwrap();
    let http = ScriptedHttp::new();
    http.route(
        "GET",
        API,
        200,
        format!("[{}]", release("v2.3.1-209", "from builds", true)),
    );
    // Dual-published 209 and a newer 210 only in the second source.
    let in_second = format!(
        "[{},{}]",
        release("v2.3.1-210", "## What's new\n\n- ten", true)
            .replace("/assets/", "/second-assets/"),
        release("v2.3.1-209", "from second", true).replace("/assets/", "/second-assets/"),
    );
    http.route("GET", &list_url(second), 200, in_second);

    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    assert!(u.shown_source().contains(cr::ORIGINAL_SOURCE));
    assert!(u.shown_source().contains(second));
    u.check().await;
    let urls: Vec<String> = http.requests().iter().map(|r| r.url.clone()).collect();
    assert_eq!(
        urls,
        vec![API.to_string(), list_url(second)],
        "the preferred source first"
    );
    assert_eq!(
        u.labels,
        vec!["2.3.1 build 210  (newest)", "2.3.1 build 209  (newer)"],
        "a build published in both places is offered once"
    );
    assert_eq!(u.shown_source(), second, "210 comes from the second source");
    assert!(u.offers[u.chosen.unwrap()]
        .asset_url
        .contains("/second-assets/v2.3.1-210/"));
    u.choose(1);
    assert_eq!(
        u.shown_source(),
        cr::ORIGINAL_SOURCE,
        "and 209 from the preferred source"
    );
    assert!(u.offers[u.chosen.unwrap()]
        .asset_url
        .contains("/assets/v2.3.1-209/"));

    // The preferred source is the stored one, when it is allowed.
    let http2 = ScriptedHttp::new();
    http2.route("GET", API, 200, "[]");
    http2.route("GET", &list_url(second), 200, "[]");
    let mut u = updater(&dir, MapSettings::with(&[("UpdateSource", second)]), &http2);
    u.check().await;
    assert_eq!(http2.requests()[0].url, list_url(second));

    // One source down: the other's builds are still offered.
    let http3 = ScriptedHttp::new();
    http3.route("GET", API, 500, "{}");
    http3.route(
        "GET",
        &list_url(second),
        200,
        format!("[{}]", release("v2.3.1-210", "", true)),
    );
    let mut u = updater(&dir, MapSettings::with(&[]), &http3);
    u.check().await;
    assert!(!u.said.problem, "{}", u.said.text);
    assert_eq!(u.labels, vec!["2.3.1 build 210  (newest)"]);
}

#[tokio::test]
async fn a_verified_download_is_kept_and_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let asset = "casparcg-client-v2.3.1-209-windows.zip";
    let http = github(&[release("v2.3.1-209", "", true)]);
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/sums",
        200,
        format!("{}  {asset}\n{}  other.zip\n", sha(PACKAGE), "0".repeat(64)),
    );
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/zip",
        200,
        PACKAGE,
    );
    let settings = MapSettings::with(&[]);
    let mut u = updater(&dir, settings.clone(), &http);
    u.check().await;
    u.download().await;

    assert!(!u.said.problem, "{}", u.said.text);
    assert!(u
        .said
        .text
        .starts_with("Downloaded and verified.\n\nInstall and Restart will close the client"));
    let staging = u.env.staging_folder();
    let kept = format!("{staging}/{asset}");
    assert_eq!(std::fs::read(&kept).unwrap(), PACKAGE);
    assert!(!std::path::Path::new(&format!("{kept}.part")).exists());
    assert!(u.buttons().install && u.buttons().reveal);

    let requests = http.requests();
    let n = lists_asked();
    assert_eq!(
        requests[n].headers,
        vec![
            ("Accept".to_string(), "application/octet-stream".to_string()),
            ("User-Agent".to_string(), "CasparCG-Client".to_string()),
        ],
        "the checksums are asked for as bytes"
    );
    assert_eq!(
        requests[n + 1].url,
        "https://api.github.com/assets/v2.3.1-209/zip"
    );

    let record = std::fs::read_to_string(format!("{staging}/downloaded.txt")).unwrap();
    assert!(record.starts_with(&format!(
        "tag=v2.3.1-209\nasset={asset}\nsha256={}\nsize={}\nwhen=",
        sha(PACKAGE),
        PACKAGE.len()
    )));

    // Opened again: the download is offered straight away, and checked again
    // before it would be installed.
    let mut again = updater(&dir, settings, &http);
    assert!(again
        .said
        .text
        .starts_with("2.3.1 build 209 was downloaded and verified on "));
    assert!(again
        .said
        .text
        .ends_with("Install and Restart puts it in place; it is checked again first."));
    assert!(again.buttons().install);
    let confirm = again
        .prepare_install()
        .expect("a verified package is offered");
    assert_eq!(confirm.title, "Install and restart");
    assert_eq!(
        confirm.text,
        "Close the client and install 2.3.1 build 209?"
    );
    assert_eq!(confirm.ok_label, "Close and install");

    // Changed on disk since: refused.
    std::fs::write(&kept, b"PK tampered").unwrap();
    assert!(again.prepare_install().is_none());
    assert_eq!(
        again.said.text,
        "The downloaded package has changed since it was verified, so it will not be installed. Download it again."
    );
    assert!(!again.buttons().install);
}

#[tokio::test]
async fn a_download_that_does_not_match_is_thrown_away_whole() {
    let dir = tempfile::tempdir().unwrap();
    let asset = "casparcg-client-v2.3.1-209-windows.zip";
    let http = github(&[release("v2.3.1-209", "", true)]);
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/sums",
        200,
        format!("{}  {asset}\n", sha(b"something else")),
    );
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/zip",
        200,
        PACKAGE,
    );
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    u.download().await;

    assert_eq!(
        u.said.text,
        "The download does not match the checksum the release published, so it has been thrown away. Nothing was kept."
    );
    let staging = u.env.staging_folder();
    let left: Vec<_> = std::fs::read_dir(&staging)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(
        left.is_empty(),
        "nothing at all is left in the updates folder: {left:?}"
    );
    assert!(!u.buttons().install);
}

#[tokio::test]
async fn no_checksums_no_download() {
    let dir = tempfile::tempdir().unwrap();
    let http = github(&[release("v2.3.1-209", "", false)]);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    u.download().await;
    assert_eq!(
        u.said.text,
        "That release publishes no SHA256SUMS.txt, so the download cannot be verified. Refusing rather than installing on trust."
    );
    assert_eq!(
        http.requests().len(),
        lists_asked(),
        "not one byte of the package was asked for"
    );

    // A sums file without the package's line.
    let http = github(&[release("v2.3.1-209", "", true)]);
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/sums",
        200,
        "# empty\n",
    );
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    u.download().await;
    assert_eq!(
        u.said.text,
        "The checksums file has no usable entry for casparcg-client-v2.3.1-209-windows.zip, so there is nothing to verify against."
    );

    // The sums file cannot be fetched.
    let http = github(&[release("v2.3.1-209", "", true)]);
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/sums",
        404,
        "",
    );
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    u.download().await;
    assert!(u
        .said
        .text
        .starts_with("Could not fetch the checksums: Error transferring"));
}

#[tokio::test]
async fn a_failed_transfer_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let asset = "casparcg-client-v2.3.1-209-windows.zip";
    let http = github(&[release("v2.3.1-209", "", true)]);
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/sums",
        200,
        format!("{}  {asset}\n", sha(PACKAGE)),
    );
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/zip",
        502,
        "Bad gateway page",
    );
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    u.download().await;
    assert_eq!(
        u.said.text,
        "The download failed: Error transferring https://api.github.com/assets/v2.3.1-209/zip - server replied: Bad Gateway"
    );
    assert_eq!(
        std::fs::read_dir(u.env.staging_folder()).unwrap().count(),
        0
    );
}

#[tokio::test]
async fn leftovers_and_the_running_build() {
    let dir = tempfile::tempdir().unwrap();
    let e = env(&dir, true);
    let staging = e.staging_folder();
    std::fs::write(format!("{staging}/half.zip.part"), b"half").unwrap();
    std::fs::write(
        format!("{staging}/casparcg-client-v2.3.1-208-windows.zip"),
        PACKAGE,
    )
    .unwrap();
    std::fs::write(
        format!("{staging}/downloaded.txt"),
        format!(
            "tag=v2.3.1-208\nasset=casparcg-client-v2.3.1-208-windows.zip\nsha256={}\nsize={}\nwhen=\n",
            sha(PACKAGE),
            PACKAGE.len()
        ),
    )
    .unwrap();

    let u = ClientUpdater::new(e, MapSettings::with(&[]), Arc::new(ScriptedHttp::new()));
    assert!(
        !std::path::Path::new(&format!("{staging}/half.zip.part")).exists(),
        "a part file is cleared away"
    );
    assert_eq!(
        u.said.text,
        "The build downloaded earlier, 2.3.1 build 208, is the one running now."
    );
    assert!(!u.buttons().install && u.buttons().reveal);
}

#[tokio::test]
async fn off_windows_it_downloads_and_stops() {
    let dir = tempfile::tempdir().unwrap();
    let asset = "casparcg-client-v2.3.1-209-windows.zip";
    let http = github(&[release("v2.3.1-209", "", true)]);
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/sums",
        200,
        format!("{}  {asset}\n", sha(PACKAGE)),
    );
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/zip",
        200,
        PACKAGE,
    );
    let mut u = ClientUpdater::new(
        env(&dir, false),
        MapSettings::with(&[]),
        Arc::new(http.clone()),
    );
    assert!(!u.buttons().install_visible);
    u.check().await;
    u.download().await;
    let staging = u.env.staging_folder();
    assert_eq!(
        u.said.text,
        format!("Downloaded and verified.\n\nInstalling from this window works on Windows only, for now. Install it by hand from {staging}.")
    );
}

#[test]
fn the_previous_build_is_named_from_its_note() {
    let dir = tempfile::tempdir().unwrap();
    let e = env(&dir, true);
    let staging = e.staging_folder();
    let u = ClientUpdater::new(
        e.clone(),
        MapSettings::with(&[]),
        Arc::new(ScriptedHttp::new()),
    );
    assert_eq!(u.previous_build_text(), "");
    assert!(u.prepare_restore().is_none());
    assert!(u.previous_tooltip().starts_with("Nothing to put back yet."));

    std::fs::create_dir_all(format!("{staging}/previous")).unwrap();
    std::fs::write(format!("{staging}/previous/casparcg-client.exe"), b"old").unwrap();
    assert_eq!(
        u.previous_build_text(),
        "an earlier build (its version was not recorded)"
    );

    std::fs::write(
        format!("{staging}/previous/update-backup-of.txt"),
        b"2.3.1 build 207 \r\n",
    )
    .unwrap();
    assert_eq!(u.previous_build_text(), "2.3.1 build 207");
    let confirm = u.prepare_restore().unwrap();
    assert_eq!(
        confirm.text,
        "Close the client and put back 2.3.1 build 207?"
    );
    assert!(confirm
        .informative
        .contains("The build running now, 2.3.1 build 208, is kept in its place"));
}

/// The release v2.3.1-209 with checksums, its package `package` bytes.
fn downloadable(package: &[u8]) -> ScriptedHttp {
    let asset = "casparcg-client-v2.3.1-209-windows.zip";
    let http = github(&[release("v2.3.1-209", "", true)]);
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/sums",
        200,
        format!("{}  {asset}\n", sha(package)),
    );
    http.route(
        "GET",
        "https://api.github.com/assets/v2.3.1-209/zip",
        200,
        package.to_vec(),
    );
    http
}

#[tokio::test]
async fn a_canceled_download_keeps_nothing() {
    // Several 4 KB chunks, so the cancel lands between two of them.
    let package = vec![b'z'; 64 * 1024];
    let dir = tempfile::tempdir().unwrap();
    let http = downloadable(&package);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    let job = u.begin_download().expect("a download is offered");
    let cancel = job.canceller();
    let outcome = job
        .run(move |event| {
            if let client_update::JobEvent::Percent(_) = event {
                cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        })
        .await;
    assert_eq!(
        outcome,
        client_update::DownloadOutcome::Problem("The download failed: Operation canceled".into())
    );
    u.finish_download(outcome);
    assert!(u.said.problem);
    assert!(!u.buttons().install);
    assert_eq!(
        std::fs::read_dir(u.env.staging_folder()).unwrap().count(),
        0,
        "no package, no .part, no record"
    );
}

#[tokio::test]
async fn a_download_canceled_before_the_package_fetches_nothing_more() {
    let dir = tempfile::tempdir().unwrap();
    let http = downloadable(PACKAGE);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    let job = u.begin_download().unwrap();
    job.canceller()
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let outcome = job.run(|_| {}).await;
    assert!(matches!(
        outcome,
        client_update::DownloadOutcome::Problem(_)
    ));
    assert!(!http.requests().iter().any(|r| r.url.ends_with("/zip")));
    assert_eq!(
        std::fs::read_dir(u.env.staging_folder()).unwrap().count(),
        0
    );
}

/// Closing the dialog stops its download, as closing the C++ dialog destroys
/// its QNetworkAccessManager and with it the reply.
// difference: updater/close-cancels-download
#[cfg(feature = "ui")]
#[test]
fn closing_the_update_dialog_cancels_its_download() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let http = downloadable(PACKAGE);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    rt.block_on(u.check());
    let staging = u.env.staging_folder();
    let mut dialog = caspar_updater::ui::UpdateDialog::new(u, rt.handle().clone());
    // Spawned on a current-thread runtime nobody drives yet: nothing has run.
    dialog.download(&egui::Context::default());
    drop(dialog);
    rt.block_on(async { tokio::time::sleep(std::time::Duration::from_millis(300)).await });
    let left: Vec<_> = std::fs::read_dir(&staging)
        .map(|d| d.map(|e| e.unwrap().file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "kept after close: {left:?}");
    assert!(!http.requests().iter().any(|r| r.url.ends_with("/zip")));
}

/// Work item 299: installed where the user may not write (Program Files for
/// a user who is not an administrator). The staging folder beside the
/// application cannot be made, so the package cannot be kept: the dialog
/// says "Could not write to <folder>", as the original's did, and offers no
/// install. Unix only (file modes); skipped where they are not enforced.
#[cfg(unix)]
#[tokio::test]
async fn an_install_folder_the_user_may_not_write_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let http = downloadable(PACKAGE);
    let install = dir.path().join("install");
    std::fs::create_dir_all(&install).unwrap();
    let mode = |m| std::fs::set_permissions(&install, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    if std::fs::create_dir(install.join("probe")).is_ok() {
        eprintln!("file modes are not enforced for this user (root?); skipped");
        mode(0o755);
        return;
    }
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    let staging = u.env.staging_folder();
    let job = u.begin_download().expect("a download is offered");
    let outcome = job.run(|_| {}).await;
    mode(0o755);
    assert_eq!(
        outcome,
        client_update::DownloadOutcome::Problem(format!("Could not write to {staging}"))
    );
    u.finish_download(outcome);
    assert!(u.said.problem);
    assert!(!u.buttons().install);
}

/// Answers like `inner`, except that the package sends its first chunk and
/// then nothing more, as a server that stalls mid-download.
struct StallingHttp {
    inner: ScriptedHttp,
}

impl caspar_updater::http::Http for StallingHttp {
    fn send(
        &self,
        request: caspar_updater::http::Request,
    ) -> futures_util::future::BoxFuture<'static, Result<caspar_updater::http::Response, String>>
    {
        use futures_util::StreamExt;
        let stall = request.url.ends_with("/zip");
        let answer = self.inner.send(request);
        Box::pin(async move {
            let mut response = answer.await?;
            if stall {
                let first = response.body.next().await;
                response.body = futures_util::stream::iter(first)
                    .chain(futures_util::stream::pending())
                    .boxed();
            }
            Ok(response)
        })
    }
}

fn part_files(staging: &str) -> Vec<String> {
    std::fs::read_dir(staging)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".part"))
                .collect()
        })
        .unwrap_or_default()
}

/// A stalled server sends nothing more, so a cancel checked only between
/// chunks would never be seen. The job is raced against the cancel instead,
/// and a second download started meanwhile keeps its own part file.
// difference: updater/close-cancels-download
#[tokio::test]
async fn cancel_stops_a_stalled_download_and_spares_the_next_one() {
    let package = vec![b'z'; 64 * 1024];
    let dir = tempfile::tempdir().unwrap();
    let http = StallingHttp {
        inner: downloadable(&package),
    };
    let http = Arc::new(http);
    let mut u = ClientUpdater::new(env(&dir, true), MapSettings::with(&[]), http.clone());
    u.check().await;
    let staging = u.env.staging_folder();

    let first = u.begin_download().unwrap();
    let first_cancel = first.canceller();
    let first = tokio::spawn(first.run(|_| {}));
    let second = u.begin_download().unwrap();
    let second_cancel = second.canceller();
    let second = tokio::spawn(second.run(|_| {}));

    // Both are now stalled after their first chunk, each with a part file.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while part_files(&staging).len() < 2 {
        assert!(
            std::time::Instant::now() < deadline,
            "{:?}",
            part_files(&staging)
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }

    first_cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    let outcome = tokio::time::timeout(std::time::Duration::from_secs(2), first)
        .await
        .expect("a canceled download ends although the server sends nothing")
        .unwrap();
    assert_eq!(
        outcome,
        client_update::DownloadOutcome::Problem("The download failed: Operation canceled".into())
    );
    assert_eq!(
        part_files(&staging).len(),
        1,
        "the second download's part file is still there"
    );

    second_cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    tokio::time::timeout(std::time::Duration::from_secs(2), second)
        .await
        .unwrap()
        .unwrap();
    assert!(part_files(&staging).is_empty());
}
