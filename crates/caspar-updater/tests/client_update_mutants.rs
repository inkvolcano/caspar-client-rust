//! Check for Updates details the end-to-end tests in client_update.rs do not
//! pin: button states, the source line, progress, rollbacks, the scripts.
//! Added by mutation testing (item 364); the helpers are client_update.rs's.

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
#[allow(dead_code)]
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

/// The release v2.3.1-`build` with checksums, its package `package` bytes.
fn downloadable_build(build: u32, package: &[u8]) -> ScriptedHttp {
    let tag = format!("v2.3.1-{build}");
    let asset = format!("casparcg-client-{tag}-windows.zip");
    let http = github(&[release(&tag, "", true)]);
    http.route(
        "GET",
        &format!("https://api.github.com/assets/{tag}/sums"),
        200,
        format!("{}  {asset}\n", sha(package)),
    );
    http.route(
        "GET",
        &format!("https://api.github.com/assets/{tag}/zip"),
        200,
        package.to_vec(),
    );
    http
}

#[test]
fn paths_and_texts() {
    let dir = tempfile::tempdir().unwrap();
    let e = env(&dir, true);
    assert_eq!(
        e.database_file(),
        format!("{}/.CasparCG/Client/Database.s3db", e.home)
    );
    assert_eq!(
        ClientUpdater::source_tooltip(),
        "Fixed in this build. A build is a program that runs on this machine, so where one may come from is not a setting."
    );
    let u = ClientUpdater::new(e, MapSettings::with(&[]), Arc::new(ScriptedHttp::new()));
    let updater = u.updater_script_text();
    let restore = u.restore_script_text();
    assert!(!updater.is_empty() && !restore.is_empty() && updater != restore);
    assert!(
        restore.contains("title CasparCG Client - put back the previous build\r\n"),
        "{restore}"
    );
    let db = u.env.database_file().replace('/', "\\");
    assert!(
        updater.contains(&db) || updater.contains(&u.env.database_file()),
        "{updater}"
    );
}

#[test]
fn a_stored_source_off_the_list_is_not_used() {
    let off = MapSettings::with(&[("UpdateSource", "somebody/else")]);
    assert_eq!(client_update::source(off.as_ref()), cr::default_source());
    let blank = MapSettings::with(&[("UpdateSource", "   ")]);
    assert_eq!(client_update::source(blank.as_ref()), cr::default_source());
}

#[tokio::test]
async fn the_source_line_names_every_source_then_the_chosen_one() {
    let dir = tempfile::tempdir().unwrap();
    let http = downloadable_build(209, PACKAGE);
    let settings = MapSettings::with(&[]);
    let mut u = updater(&dir, settings.clone(), &http);
    assert_eq!(
        u.shown_source(),
        client_update::sources(settings.as_ref()).join(", ")
    );
    u.check().await;
    assert_eq!(u.shown_source(), cr::ORIGINAL_SOURCE);
}

#[tokio::test]
async fn buttons_follow_what_is_going_on() {
    let dir = tempfile::tempdir().unwrap();
    let http = downloadable_build(209, PACKAGE);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    let b = u.buttons();
    assert!(b.check && !b.download && !b.version_list && !b.install && !b.previous);
    u.check().await;
    let b = u.buttons();
    assert!(b.check && b.download && b.version_list && !b.install);
    let job = u.begin_download().expect("offered");
    assert!(u.busy);
    let b = u.buttons();
    assert!(!b.check && !b.download && !b.version_list && !b.install && !b.previous);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = seen.clone();
    let outcome = job
        .run(move |event| {
            if let client_update::JobEvent::Percent(p) = event {
                keep.lock().unwrap().push(p);
            }
        })
        .await;
    let percents = seen.lock().unwrap().clone();
    assert!(!percents.is_empty());
    assert!(percents.iter().all(|p| *p <= 100), "{percents:?}");
    assert_eq!(percents.last(), Some(&100), "{percents:?}");
    u.finish_download(outcome);
    let b = u.buttons();
    assert!(b.check && b.install && b.reveal && !b.previous);
    // an earlier install left the build it replaced
    let staging = u.env.staging_folder();
    std::fs::create_dir_all(format!("{staging}/previous")).unwrap();
    std::fs::write(format!("{staging}/previous/casparcg-client.exe"), b"old").unwrap();
    assert!(u.buttons().previous);
}

#[test]
fn a_running_download_s_events_are_applied() {
    let dir = tempfile::tempdir().unwrap();
    let mut u = ClientUpdater::new(
        env(&dir, true),
        MapSettings::with(&[]),
        Arc::new(ScriptedHttp::new()),
    );
    u.apply(client_update::JobEvent::Percent(42));
    assert_eq!(u.progress, Some(42));
    u.apply(client_update::JobEvent::Say("Fetching".into()));
    assert_eq!(u.said.text, "Fetching");
    assert!(!u.said.problem);
}

#[tokio::test]
async fn nothing_published_is_not_called_a_missing_package() {
    let dir = tempfile::tempdir().unwrap();
    let http = github(&[]);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    assert!(
        !u.said
            .text
            .starts_with("Nothing published there has a package"),
        "{}",
        u.said.text
    );
}

#[tokio::test]
async fn releases_without_a_version_are_not_called_a_missing_package() {
    let dir = tempfile::tempdir().unwrap();
    let http = github(&[r#"{"tag_name":"latest","assets":[]}"#.to_string()]);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    assert_eq!(
        u.said.text,
        "No release there has a version this understands."
    );
}

#[tokio::test]
async fn an_older_download_is_a_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let http = downloadable_build(207, PACKAGE);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    u.download().await;
    let confirm = u.prepare_install().expect("offered");
    assert_eq!(confirm.title, "Roll back and restart");
    assert_eq!(
        confirm.text,
        "Close the client and roll back to 2.3.1 build 207?"
    );
    assert_eq!(confirm.ok_label, "Close and roll back");
    assert!(confirm
        .informative
        .contains("The older build opens the same settings."));
}

#[tokio::test]
async fn a_kept_package_of_another_size_is_not_offered() {
    let dir = tempfile::tempdir().unwrap();
    let e = env(&dir, true);
    let staging = e.staging_folder();
    let asset = "casparcg-client-v2.3.1-209-windows.zip";
    std::fs::write(format!("{staging}/{asset}"), PACKAGE).unwrap();
    std::fs::write(
        format!("{staging}/downloaded.txt"),
        format!(
            "tag=v2.3.1-209\nasset={asset}\nsha256={}\nsize={}\nwhen=\n",
            sha(PACKAGE),
            PACKAGE.len() + 1
        ),
    )
    .unwrap();
    let u = ClientUpdater::new(e, MapSettings::with(&[]), Arc::new(ScriptedHttp::new()));
    assert!(!u.buttons().install && !u.buttons().reveal);
}

#[cfg(not(windows))]
#[tokio::test]
async fn without_cmd_exe_the_install_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let http = downloadable_build(209, PACKAGE);
    let mut u = updater(&dir, MapSettings::with(&[]), &http);
    u.check().await;
    u.download().await;
    let staging = u.env.staging_folder();
    assert!(!u.start_install(), "nothing to quit for");
    assert!(u.said.problem);
    assert!(
        u.said
            .text
            .starts_with("Could not start the updater. The package is still in "),
        "{}",
        u.said.text
    );
    assert!(std::path::Path::new(&format!("{staging}/apply-update.cmd")).exists());
    assert!(
        std::path::Path::new(&format!("{staging}/downloaded.txt")).exists(),
        "the record stays while nothing was installed"
    );
}

#[cfg(not(windows))]
#[test]
fn without_cmd_exe_the_restore_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut u = ClientUpdater::new(
        env(&dir, true),
        MapSettings::with(&[]),
        Arc::new(ScriptedHttp::new()),
    );
    assert!(!u.start_restore());
    assert!(u.said.problem);
    assert_eq!(
        u.said.text,
        "Could not start the restore script. Nothing has been changed."
    );
    assert!(
        std::path::Path::new(&format!("{}/restore-previous.cmd", u.env.staging_folder())).exists()
    );
}

#[test]
fn same_path_needs_two_paths() {
    use caspar_updater::process_control::{same_path, supported};
    assert!(!same_path("", ""));
    assert!(!same_path("  ", "C:/x.exe"));
    assert!(!same_path("C:/x.exe", ""));
    assert!(same_path("C:/Caspar//Server.EXE.", "c:/caspar/server.exe"));
    assert!(!same_path("C:/a/server.exe", "C:/b/server.exe"));
    assert_eq!(supported(), cfg!(windows));
}
