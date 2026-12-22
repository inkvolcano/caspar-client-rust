//! The client updater end to end (work item 36): Check for Updates, Download,
//! the SHA256 check, Install and Restart, and Put Back Previous Build, against
//! a GitHub releases API on a real socket (tests/common/release_server.rs, the
//! rules of tools/mock-github.php plus the release routes), through the real
//! HTTP client and, on Windows, the real batch scripts.
//!
//! The Windows case starts from a C++ client installation (Qt DLLs, a
//! platforms folder, a settings database) running build 2.3.1-321, and updates
//! it to a Rust build. The C++ client's own updater writes the same script,
//! byte for byte (tests/golden, from the original's source), and takes the same
//! decisions (tests/oracle.rs), so this is the path a venue on the C++ client
//! takes to the Rust one. It then puts the C++ build back from the Rust client.
//!
//! No test harness: this binary is also the "client" being updated. Copied into
//! the installation as casparcg-client.exe and started with
//! `CASPAR_E2E_ROLE=client`, it appends its build (build.txt beside it) to
//! `CASPAR_E2E_LOG` and exits, or with `--stay-until <file>` keeps running until
//! that file exists, like a client the operator has open.
//!
//! With `CASPAR_E2E_PACKAGE=<zip>` and `CASPAR_E2E_VERSION=<2.3.1-322>` the
//! Windows case installs that real package (release-windows.yml passes the zip
//! it has just built) instead of one made here, so the real casparcg-client.exe
//! is what gets put in place and started.
//!
//! With `CASPAR_DRY_RUN_DIST=<dir>` and `CASPAR_DRY_RUN_VERSION=<2.3.1-322>`
//! the `release_dry_run` case serves a whole release as release.yml assembled
//! it (every asset and its own SHA256SUMS.txt, not one written here) and has a
//! build 321 updater find it, download this platform's package and verify it
//! (docs/release.md).
//!
//! Run one case: `cargo test -p caspar-updater --test end_to_end -- <name>`.

#[path = "common/release_server.rs"]
mod release_server;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use caspar_common::client_release as cr;
use caspar_updater::client_update::{ClientUpdater, UpdaterEnv};
use caspar_updater::host::Settings;
use caspar_updater::http::ReqwestHttp;
use release_server::{sha256sums, Asset, Release, ReleaseServer, Serve, TOKEN};

const ROLE: &str = "CASPAR_E2E_ROLE";
const LOG: &str = "CASPAR_E2E_LOG";

/// The last C++ build (Version.h.in DEV_BUILD_ID at the time of the port).
const CPP_VERSION: (i32, i32, i32, i32) = (2, 3, 1, 321);
/// A Rust build newer than it.
const RUST_TAG: &str = "v2.3.1-322";

// ---- the fake client ---------------------------------------------------------

fn fake_client() {
    let exe = std::env::current_exe().unwrap();
    let dir = exe.parent().unwrap();
    let build = std::fs::read_to_string(dir.join("build.txt")).unwrap_or_else(|_| "?".into());
    if let Some(log) = std::env::var_os(LOG) {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        writeln!(file, "started {}", build.trim()).unwrap();
    }
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--stay-until") {
        let until = PathBuf::from(&args[i + 1]);
        let started = std::time::Instant::now();
        while !until.exists() && started.elapsed().as_secs() < 300 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

// ---- the harness --------------------------------------------------------------

type Case = (&'static str, fn());

fn main() {
    if std::env::var_os(ROLE).is_some() {
        fake_client();
        return;
    }

    let cases: &[Case] = &[
        (
            "check_download_and_verify_over_http",
            check_download_and_verify_over_http,
        ),
        (
            "the_sources_are_the_ones_compiled_in",
            the_sources_are_the_ones_compiled_in,
        ),
        (
            "a_private_source_needs_its_token",
            a_private_source_needs_its_token,
        ),
        (
            "a_tampered_package_is_thrown_away",
            a_tampered_package_is_thrown_away,
        ),
        (
            "a_dropped_download_keeps_nothing",
            a_dropped_download_keeps_nothing,
        ),
        (
            "a_build_numbered_like_the_cpp_one_is_not_offered",
            a_build_numbered_like_the_cpp_one_is_not_offered,
        ),
        ("cpp_install_to_rust_and_back", cpp_install_to_rust_and_back),
        ("release_dry_run", release_dry_run),
    ];

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--list") {
        for (name, _) in cases {
            println!("{name}: test");
        }
        return;
    }
    let filters: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();

    let mut failed = Vec::new();
    let mut ran = 0;
    for (name, case) in cases {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        ran += 1;
        println!("test {name} ...");
        if std::panic::catch_unwind(case).is_err() {
            println!("test {name} ... FAILED");
            failed.push(*name);
        } else {
            println!("test {name} ... ok");
        }
    }
    println!(
        "\nend to end: {} passed, {} failed",
        ran - failed.len(),
        failed.len()
    );
    if !failed.is_empty() {
        for name in failed {
            println!("  FAILED {name}");
        }
        std::process::exit(1);
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

// ---- helpers --------------------------------------------------------------------

#[derive(Default)]
struct MapSettings(Mutex<HashMap<String, String>>);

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

fn settings(server: &ReleaseServer, extra: &[(&str, &str)]) -> Arc<MapSettings> {
    let s = MapSettings::default();
    s.set("RelayGitHubApi", &server.api_base());
    for (k, v) in extra {
        s.set(k, v);
    }
    Arc::new(s)
}

fn slashed(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn env_at(root: &Path, version: (i32, i32, i32, i32)) -> UpdaterEnv {
    let app = root.join("CasparCG Client");
    std::fs::create_dir_all(&app).unwrap();
    UpdaterEnv {
        app_dir: slashed(&app),
        app_exe: slashed(&app.join("casparcg-client.exe")),
        home: slashed(&root.join("home")),
        version,
        platform: cr::platform_key().to_string(),
        can_install: cfg!(windows),
    }
}

fn updater(env: UpdaterEnv, settings: Arc<MapSettings>) -> ClientUpdater {
    ClientUpdater::new(env, settings, Arc::new(ReqwestHttp::new()))
}

/// This platform's package name, as release-windows.yml / release-unix.yml
/// name it.
fn package_name(tag: &str) -> String {
    match cr::platform_key() {
        "windows" => format!("casparcg-client-{tag}-windows.zip"),
        "macos-arm64" => format!("casparcg-client-{tag}-macos-arm64.dmg"),
        "macos-x86_64" => format!("casparcg-client-{tag}-macos-x86_64.dmg"),
        _ => format!("casparcg-client-{tag}-linux-amd64.deb"),
    }
}

/// Every asset release.yml publishes, with `package` as this platform's, and
/// SHA256SUMS.txt over all of them.
fn release(tag: &str, package: Vec<u8>) -> Release {
    let mine = package_name(tag);
    let mut assets: Vec<Asset> = [
        format!("casparcg-client-{tag}-linux-amd64.deb"),
        format!("casparcg-client-{tag}-linux-x86_64.AppImage"),
        format!("casparcg-client-{tag}-macos-arm64.dmg"),
        format!("casparcg-client-{tag}-macos-x86_64.dmg"),
        format!("casparcg-client-{tag}-symbols.zip"),
        format!("casparcg-client-{tag}-windows.zip"),
        "install-update.cmd".to_string(),
        "server-php.zip".to_string(),
    ]
    .into_iter()
    .map(|name| Asset {
        bytes: if name == mine {
            package.clone()
        } else {
            format!("{name} for another platform").into_bytes()
        },
        name,
    })
    .collect();
    let sums = sha256sums(&assets);
    assets.push(sums);
    Release {
        tag: tag.into(),
        body: format!("## {tag}\n\nWhat changed in {tag}."),
        draft: false,
        prerelease: false,
        assets,
    }
}

/// A package of some size, so the download arrives in pieces.
fn some_package(tag: &str) -> Vec<u8> {
    let mut bytes = format!("PK pretend package {tag}\n").into_bytes();
    bytes.extend((0..3 * 1024 * 1024).map(|i| (i % 251) as u8));
    bytes
}

/// The releases a venue sees: the C++ builds, then a Rust build on top, plus
/// a draft and a pre-release that must not be offered.
fn publish_history(server: &ReleaseServer, repo: &str, rust_package: Vec<u8>) {
    server.publish(repo, release("v2.3.1-320", some_package("v2.3.1-320")));
    server.publish(repo, release("v2.3.1-321", some_package("v2.3.1-321")));
    server.publish(repo, release(RUST_TAG, rust_package));
    let mut draft = release("v2.3.1-400", some_package("v2.3.1-400"));
    draft.draft = true;
    server.publish(repo, draft);
    let mut pre = release("v2.3.1-399", some_package("v2.3.1-399"));
    pre.prerelease = true;
    server.publish(repo, pre);
}

fn source() -> String {
    cr::default_source().to_string()
}

fn staging(env: &UpdaterEnv) -> PathBuf {
    PathBuf::from(&env.app_dir).join("updates")
}

fn sha(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}

// ---- the cases on every platform ---------------------------------------------------

fn check_download_and_verify_over_http() {
    runtime().block_on(async {
        let server = ReleaseServer::start().await;
        let package = some_package(RUST_TAG);
        publish_history(&server, &source(), package.clone());
        server.make_private();

        let dir = tempfile::tempdir().unwrap();
        let env = env_at(dir.path(), CPP_VERSION);
        let mut u = updater(env.clone(), settings(&server, &[("UpdateToken", TOKEN)]));

        u.check().await;
        assert!(!u.said.problem, "the check worked: {:?}", u.said);
        let tags: Vec<&str> = u.offers.iter().map(|o| o.tag.as_str()).collect();
        assert_eq!(
            tags,
            [RUST_TAG, "v2.3.1-321", "v2.3.1-320"],
            "every published build, newest first; no draft, no pre-release"
        );
        assert_eq!(u.offers[0].asset_name, package_name(RUST_TAG));
        assert_eq!(
            u.said.text,
            "2.3.1 build 322 is available. You are on 2.3.1 build 321."
        );
        assert!(u.buttons().download, "Download is offered");

        let listing = &server.seen()[0];
        assert_eq!(
            listing.target,
            format!("/repos/{}/releases?per_page=50", source()),
            "the compiled-in source is asked"
        );
        assert_eq!(listing.header("user-agent"), Some("CasparCG-Client"));
        assert_eq!(
            listing.header("accept"),
            Some("application/vnd.github+json")
        );
        assert_eq!(listing.header("x-github-api-version"), Some("2022-11-28"));
        assert_eq!(
            listing.header("authorization"),
            Some(format!("Bearer {TOKEN}").as_str())
        );

        let sums_url = u.offers[0].sums_url.clone();
        server.forget_seen();
        u.download().await;
        assert!(!u.said.problem, "the download worked: {:?}", u.said);
        assert!(u.said.text.starts_with("Downloaded and verified."));

        let kept = staging(&env).join(package_name(RUST_TAG));
        assert_eq!(std::fs::read(&kept).unwrap(), package, "the package, whole");
        let record = std::fs::read_to_string(staging(&env).join("downloaded.txt")).unwrap();
        assert!(record.contains(&sha(&package)), "and remembered: {record}");
        assert!(u.verify_downloaded().is_ok());

        // Through the redirect: the token went to the API and not to the CDN.
        let seen = server.seen();
        let cdn: Vec<_> = seen.iter().filter(|s| s.host == "cdn").collect();
        assert_eq!(cdn.len(), 2, "the sums and the package came from the CDN");
        assert!(cdn.iter().all(|s| s.header("authorization").is_none()));
        let api: Vec<_> = seen.iter().filter(|s| s.host == "api").collect();
        assert!(api
            .iter()
            .all(|s| s.header("accept") == Some("application/octet-stream")));
        let sums_path = sums_url
            .split_once("://")
            .and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_string()))
            .unwrap();
        assert_eq!(api[0].target, sums_path, "the checksums first");

        // Opening the window again finds it waiting.
        let again = updater(env.clone(), settings(&server, &[("UpdateToken", TOKEN)]));
        assert!(again.downloaded_path().ends_with(&package_name(RUST_TAG)));
        if cfg!(windows) {
            assert!(again
                .said
                .text
                .starts_with("2.3.1 build 322 was downloaded and verified on "));
            assert!(again.buttons().install);
        } else {
            assert!(again
                .said
                .text
                .contains("Installing from this window works on Windows only"));
            assert!(!again.buttons().install_visible);
        }
    });
}

// difference: updater/update-sources-set-when-client-compiled
fn the_sources_are_the_ones_compiled_in() {
    runtime().block_on(async {
        let server = ReleaseServer::start().await;
        let compiled: Vec<&str> = cr::allowed_sources();
        // The same history in every compiled-in repository and in one that is
        // not, so only the paths asked tell them apart.
        for source in &compiled {
            publish_history(&server, source, some_package(RUST_TAG));
        }
        let other = "someone-else/casparcg-builds";
        publish_history(&server, other, some_package("other"));

        let dir = tempfile::tempdir().unwrap();
        // A stored source that is not on the list is cleared, and said to be.
        let stored = settings(&server, &[("UpdateSource", other)]);
        let mut u = updater(env_at(dir.path(), CPP_VERSION), stored.clone());
        assert!(u
            .said
            .text
            .starts_with("A different update source was configured, and has been cleared"));
        assert_eq!(stored.get("UpdateSource"), "");
        u.check().await;
        assert!(!u.said.problem, "{}", u.said.text);
        let asked: Vec<String> = server.seen().iter().map(|r| r.target.clone()).collect();
        let expected: Vec<String> = compiled
            .iter()
            .map(|s| format!("/repos/{s}/releases?per_page=50"))
            .collect();
        assert_eq!(asked, expected, "every compiled-in source, and only those");

        // The C++ client's row, on a venue upgraded from it: never a warning,
        // and kept for the C++ client to read after a rollback.
        let cpp_row = settings(
            &server,
            &[("UpdateSource", "github:inkvolcano/casparcg-builds@main")],
        );
        let u = updater(env_at(dir.path(), CPP_VERSION), cpp_row.clone());
        assert!(!u.said.problem, "{}", u.said.text);
        assert_eq!(
            cpp_row.get("UpdateSource"),
            "github:inkvolcano/casparcg-builds@main"
        );
        println!(
            "  compiled-in sources: {} (CASPAR_UPDATE_SOURCE={:?})",
            compiled.join(", "),
            option_env!("CASPAR_UPDATE_SOURCE")
        );
    });
}

fn a_private_source_needs_its_token() {
    runtime().block_on(async {
        let server = ReleaseServer::start().await;
        publish_history(&server, &source(), some_package(RUST_TAG));
        server.make_private();
        let dir = tempfile::tempdir().unwrap();

        let mut u = updater(env_at(dir.path(), CPP_VERSION), settings(&server, &[]));
        u.check().await;
        assert!(u.said.problem);
        assert_eq!(
            u.said.text,
            "No such repository, or it is private and needs a token."
        );
        assert!(u.offers.is_empty());
    });
}

fn a_tampered_package_is_thrown_away() {
    runtime().block_on(async {
        let server = ReleaseServer::start().await;
        publish_history(&server, &source(), some_package(RUST_TAG));
        server.serve(&package_name(RUST_TAG), Serve::Tampered);
        let dir = tempfile::tempdir().unwrap();
        let env = env_at(dir.path(), CPP_VERSION);

        let mut u = updater(env.clone(), settings(&server, &[]));
        u.check().await;
        u.download().await;
        assert!(u.said.problem);
        assert_eq!(
            u.said.text,
            "The download does not match the checksum the release published, so it has been thrown away. Nothing was kept."
        );
        let left: Vec<_> = std::fs::read_dir(staging(&env))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert!(left.is_empty(), "nothing in the updates folder: {left:?}");
        assert!(!u.buttons().install);
    });
}

fn a_dropped_download_keeps_nothing() {
    runtime().block_on(async {
        let server = ReleaseServer::start().await;
        publish_history(&server, &source(), some_package(RUST_TAG));
        server.serve(&package_name(RUST_TAG), Serve::Dropped);
        let dir = tempfile::tempdir().unwrap();
        let env = env_at(dir.path(), CPP_VERSION);

        let mut u = updater(env.clone(), settings(&server, &[]));
        u.check().await;
        u.download().await;
        assert!(u.said.problem);
        assert!(
            u.said.text.starts_with("The download failed: "),
            "{:?}",
            u.said
        );
        let left: Vec<_> = std::fs::read_dir(staging(&env))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert!(left.is_empty(), "no part file, no record: {left:?}");
    });
}

/// A Rust build published under the C++ client's last number is "the one
/// running now" to a venue on that C++ build: it is never offered. The first
/// Rust release for C++ venues needs a higher DEV_BUILD_ID.
// difference: updater/rust-build-published-under-c-client
fn a_build_numbered_like_the_cpp_one_is_not_offered() {
    runtime().block_on(async {
        let server = ReleaseServer::start().await;
        server.publish(&source(), release("v2.3.1-320", some_package("320")));
        server.publish(&source(), release("v2.3.1-321", some_package("rust 321")));
        let dir = tempfile::tempdir().unwrap();
        let mut u = updater(env_at(dir.path(), CPP_VERSION), settings(&server, &[]));
        u.check().await;
        assert_eq!(
            u.said.text,
            "Up to date. 2.3.1 build 321 is the newest published build. Choose an older one in the list to roll back."
        );
        assert!(!u.buttons().download);
    });
}

// ---- a release dry run -------------------------------------------------------------

/// A release as release.yml's dry run leaves it (docs/release.md): the
/// packages of every platform and the SHA256SUMS.txt written over them, served
/// as GitHub serves a published release, on top of the C++ history. A build
/// 321 updater (a venue on the last C++ build, or a Rust build before this one)
/// must be offered it, pick this platform's package, download it and verify
/// it against that SHA256SUMS.txt.
fn release_dry_run() {
    let Some(dist) = std::env::var_os("CASPAR_DRY_RUN_DIST").map(PathBuf::from) else {
        println!("  CASPAR_DRY_RUN_DIST not set: no release to try, skipped");
        return;
    };
    let version = std::env::var("CASPAR_DRY_RUN_VERSION")
        .expect("CASPAR_DRY_RUN_VERSION goes with CASPAR_DRY_RUN_DIST");
    let tag = format!("v{}", version.trim_start_matches('v'));

    let mut assets: Vec<Asset> = std::fs::read_dir(&dist)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| Asset {
            name: p.file_name().unwrap().to_string_lossy().into_owned(),
            bytes: std::fs::read(&p).unwrap(),
        })
        .collect();
    assets.sort_by(|a, b| a.name.cmp(&b.name));
    let names: Vec<&str> = assets.iter().map(|a| a.name.as_str()).collect();
    println!("  {tag}: {}", names.join(", "));

    // The release is whole: SHA256SUMS.txt lists every other asset with the
    // hash it has, and every platform finds its package in it.
    let sums = &assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .expect("the release has a SHA256SUMS.txt")
        .bytes;
    let sums = String::from_utf8(sums.clone()).unwrap();
    for asset in assets.iter().filter(|a| a.name != "SHA256SUMS.txt") {
        assert_eq!(
            cr::sha256_for(&asset.name, &sums).as_deref(),
            Some(sha(&asset.bytes).as_str()),
            "SHA256SUMS.txt has {}'s hash",
            asset.name
        );
    }
    assert_eq!(
        sums.lines().count(),
        assets.len() - 1,
        "SHA256SUMS.txt lists the assets and nothing else"
    );
    for platform in ["windows", "linux", "macos-arm64", "macos-x86_64"] {
        let found = cr::asset_for(platform, &names);
        assert!(found.is_some(), "no package for {platform} in {names:?}");
        assert!(
            found.unwrap().contains(&tag),
            "{platform}'s package {found:?} is named for {tag}"
        );
    }
    let mine = cr::asset_for(cr::platform_key(), &names)
        .unwrap()
        .to_string();
    let package = assets
        .iter()
        .find(|a| a.name == mine)
        .unwrap()
        .bytes
        .clone();

    runtime().block_on(async {
        let server = ReleaseServer::start().await;
        server.publish(&source(), release("v2.3.1-320", some_package("v2.3.1-320")));
        server.publish(&source(), release("v2.3.1-321", some_package("v2.3.1-321")));
        server.publish(
            &source(),
            Release {
                tag: tag.clone(),
                body: format!("## {tag}\n\nThe dry run."),
                draft: false,
                prerelease: false,
                assets: assets.clone(),
            },
        );

        let dir = tempfile::tempdir().unwrap();
        let env = env_at(dir.path(), CPP_VERSION);
        let mut u = updater(env.clone(), settings(&server, &[]));
        u.check().await;
        assert!(!u.said.problem, "the check worked: {:?}", u.said);
        assert_eq!(u.offers[0].tag, tag, "the dry run is the newest build");
        assert_eq!(u.offers[0].asset_name, mine);
        println!("  found: {}", u.said.text);
        assert!(u.buttons().download, "Download is offered");

        u.download().await;
        assert!(!u.said.problem, "the download worked: {:?}", u.said);
        assert!(u.said.text.starts_with("Downloaded and verified."));
        let kept = staging(&env).join(&mine);
        assert_eq!(std::fs::read(&kept).unwrap(), package, "the package, whole");
        assert!(u.verify_downloaded().is_ok());
        println!(
            "  downloaded and verified {mine} ({} bytes, sha256 {})",
            package.len(),
            sha(&package)
        );

        // Opening the window again finds it waiting; installing from the
        // window is Windows only, as in the C++ client (apt or the dmg elsewhere).
        let again = updater(env.clone(), settings(&server, &[]));
        assert!(again.downloaded_path().ends_with(&mine));
        if cfg!(windows) {
            assert!(again.buttons().install);
        } else {
            assert!(again
                .said
                .text
                .contains("Installing from this window works on Windows only"));
            assert!(!again.buttons().install_visible);
        }
    });
}

// ---- Windows: install, restart, put back ----------------------------------------------

#[cfg(not(windows))]
fn cpp_install_to_rust_and_back() {
    println!("  Install and Restart and Put Back run batch scripts: Windows only, skipped");
}

// difference: updater/installing-over-c-installation-leaves-c
#[cfg(windows)]
fn cpp_install_to_rust_and_back() {
    windows_case::run();
}

#[cfg(windows)]
mod windows_case {
    use super::*;
    use std::io::Write;
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn image_running() -> bool {
        let out = Command::new("tasklist")
            .args(["/fi", "IMAGENAME eq casparcg-client.exe"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        out.contains("casparcg-client.exe")
    }

    fn wait_for(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < limit, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn log_lines(log: &Path) -> Vec<String> {
        std::fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// A C++ client installation as its zip leaves it, plus what running it
    /// leaves behind.
    fn cpp_installation(app: &Path, home: &Path) {
        let me = std::env::current_exe().unwrap();
        std::fs::copy(&me, app.join("casparcg-client.exe")).unwrap();
        std::fs::write(app.join("build.txt"), "2.3.1-321 c++").unwrap();
        for dll in [
            "Qt6Core.dll",
            "Qt6Gui.dll",
            "Qt6Widgets.dll",
            "Qt6Network.dll",
            "Processing.NDI.Lib.x64.dll",
        ] {
            std::fs::write(app.join(dll), format!("c++ {dll}")).unwrap();
        }
        std::fs::create_dir_all(app.join("platforms")).unwrap();
        std::fs::write(app.join("platforms/qwindows.dll"), "c++ platform plugin").unwrap();
        let profile = home.join(".CasparCG/Client");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join("Database.s3db"), "the venue's settings").unwrap();
    }

    /// A Rust package shaped as packaging/windows/package.ps1 shapes it: one
    /// folder named for the build.
    fn rust_package(tag: &str) -> Vec<u8> {
        let me = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let mut bytes = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
            let options = zip::write::SimpleFileOptions::default();
            let folder = format!("casparcg-client-{tag}");
            for (name, content) in [
                ("casparcg-client.exe", me.as_slice()),
                (
                    "build.txt",
                    format!("{} rust", tag.trim_start_matches('v')).as_bytes(),
                ),
                (
                    "Processing.NDI.Lib.x64.dll",
                    b"rust's ndi runtime".as_slice(),
                ),
            ] {
                zip.start_file(format!("{folder}/{name}"), options).unwrap();
                zip.write_all(content).unwrap();
            }
            zip.finish().unwrap();
        }
        bytes
    }

    fn zip_entry(zip: &[u8], suffix: &str) -> Vec<u8> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).unwrap();
            if file.name().unwrap().replace('\\', "/").ends_with(suffix) {
                let mut out = Vec::new();
                std::io::Read::read_to_end(&mut file, &mut out).unwrap();
                return out;
            }
        }
        panic!("{suffix} is not in the package");
    }

    /// What an operator would see when Install and Restart does not finish:
    /// the update window's state, what was unpacked and kept so far, and the
    /// script's own words when it is run again with its output kept (its
    /// `pause` lines read an empty stdin and go on).
    fn explain_stuck_update(app: &Path, updates: &Path) {
        println!("  --- the update did not finish; what is there ---");
        let windows = Command::new("tasklist")
            .args(["/v", "/fi", "IMAGENAME eq cmd.exe"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        println!("  cmd.exe windows:\n{windows}");
        println!("  casparcg-client.exe running: {}", image_running());
        fn list(dir: &Path, depth: usize) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                println!("  {} (cannot read)", dir.display());
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                println!("  {}{} ({size} bytes)", "  ".repeat(depth), path.display());
                if path.is_dir() && depth < 2 {
                    list(&path, depth + 1);
                }
            }
        }
        list(app, 0);
        let script = updates.join("apply-update.cmd");
        println!(
            "  {}:\n{}",
            script.display(),
            String::from_utf8_lossy(&std::fs::read(&script).unwrap_or_default())
        );
        // Whatever still runs it would hold the files: end it first.
        let _ = Command::new("taskkill")
            .args(["/f", "/fi", "WINDOWTITLE eq CasparCG Client update*"])
            .output();
        match Command::new("cmd.exe")
            .arg("/c")
            .arg(&script)
            .stdin(std::process::Stdio::null())
            .output()
        {
            Ok(out) => println!(
                "  run again: {}\n  stdout:\n{}\n  stderr:\n{}",
                out.status,
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            Err(error) => println!("  could not run it again: {error}"),
        }
        let _ = Command::new("taskkill")
            .args(["/f", "/im", "casparcg-client.exe"])
            .output();
    }

    pub fn run() {
        if image_running() {
            println!("  a casparcg-client.exe is running on this machine, and the scripts wait for it: skipped");
            return;
        }

        // The real package, when release-windows.yml hands one over.
        let real = std::env::var_os("CASPAR_E2E_PACKAGE").map(PathBuf::from);
        let (tag, package) = match &real {
            Some(zip) => {
                let version = std::env::var("CASPAR_E2E_VERSION")
                    .expect("CASPAR_E2E_VERSION goes with CASPAR_E2E_PACKAGE");
                (
                    format!("v{}", version.trim_start_matches('v')),
                    std::fs::read(zip).unwrap(),
                )
            }
            None => (RUST_TAG.to_string(), rust_package(RUST_TAG)),
        };
        let rust_version = cr::parse(&tag);
        // The C++ build the venue runs: 321, or the one before a real
        // package's number so it is an upgrade whatever the package says.
        let cpp_version = if real.is_some() {
            (
                rust_version.major,
                rust_version.minor,
                rust_version.revision,
                rust_version.build - 1,
            )
        } else {
            CPP_VERSION
        };
        let cpp_text = format!(
            "{}.{}.{} build {}",
            cpp_version.0, cpp_version.1, cpp_version.2, cpp_version.3
        );
        println!(
            "  {cpp_text} (C++) -> {tag} (Rust){}",
            if real.is_some() {
                ", the real package"
            } else {
                ""
            }
        );

        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("started.log");
        let env = env_at(dir.path(), cpp_version);
        let app = PathBuf::from(&env.app_dir);
        let home = PathBuf::from(&env.home);
        cpp_installation(&app, &home);

        let rt = runtime();
        let server = rt.block_on(ReleaseServer::start());
        rt.block_on(async {
            server.publish(
                &source(),
                release(
                    &format!(
                        "v{}.{}.{}-{}",
                        cpp_version.0, cpp_version.1, cpp_version.2, cpp_version.3
                    ),
                    some_package("c++"),
                ),
            );
            server.publish(&source(), release(&tag, package.clone()));
        });

        // The scripts start the client they put in place; it inherits this.
        std::env::set_var(ROLE, "client");
        std::env::set_var(LOG, &log);
        // A test step under PowerShell 7 (pwsh) hands down its PSModulePath;
        // the Windows PowerShell 5.1 that apply-update.cmd starts then loads
        // PowerShell 7's Archive module, Expand-Archive fails ("Cannot find an
        // overload for ExtractToDirectory") and the script waits at `pause`.
        // A client started from the Start menu or Explorer has no such path.
        std::env::remove_var("PSModulePath");
        // Under Git's bash its own `find` comes before Windows', so the script's
        // `tasklist | find` never sees the client running and does not wait.
        // For a client started from Explorer the system folder comes first.
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path = std::iter::once(system).chain(std::env::split_paths(&path));
        std::env::set_var("PATH", std::env::join_paths(path).unwrap());

        // The C++ client is open.
        let quit = dir.path().join("quit");
        let mut running = Command::new(app.join("casparcg-client.exe"))
            .arg("--stay-until")
            .arg(&quit)
            .spawn()
            .unwrap();
        wait_for("the C++ client to start", Duration::from_secs(30), || {
            log_lines(&log).len() == 1
        });

        // Help > Check for Updates > Download > Install and Restart.
        let mut cpp = updater(env.clone(), settings(&server, &[]));
        rt.block_on(cpp.check());
        assert_eq!(cpp.offers[0].tag, tag, "{:?}", cpp.said);
        assert!(cpp.buttons().download, "{:?}", cpp.said);
        rt.block_on(cpp.download());
        assert!(!cpp.said.problem, "{:?}", cpp.said);
        assert!(cpp.buttons().install);
        let confirm = cpp
            .prepare_install()
            .expect("asks before closing the client");
        assert_eq!(confirm.title, "Install and restart");
        assert_eq!(
            confirm.text,
            format!(
                "Close the client and install {}?",
                cr::describe(&rust_version)
            )
        );
        assert!(cpp.start_install(), "{:?}", cpp.said);
        assert!(
            !staging(&env).join("downloaded.txt").exists(),
            "the record no longer describes something waiting"
        );

        // The script waits for the client: it has not touched anything yet.
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(
            std::fs::read_to_string(app.join("build.txt")).unwrap(),
            "2.3.1-321 c++"
        );

        // The client quits, as it does after start_install returns true.
        std::fs::write(&quit, "").unwrap();
        running.wait().unwrap();

        let new_exe = zip_entry(&package, "/casparcg-client.exe");
        if real.is_some() {
            // The real client is a window: seen started, then closed.
            let in_place = || {
                std::fs::read(app.join("casparcg-client.exe"))
                    .ok()
                    .as_deref()
                    == Some(new_exe.as_slice())
            };
            let started = Instant::now();
            while !in_place() {
                if started.elapsed() > Duration::from_secs(180) {
                    explain_stuck_update(&app, &staging(&env));
                    panic!("timed out waiting for the Rust client to be put in place");
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            wait_for(
                "the Rust client to start",
                Duration::from_secs(60),
                image_running,
            );
            std::thread::sleep(Duration::from_secs(5));
            assert!(
                image_running(),
                "the Rust client started and is still running"
            );
            let _ = Command::new("taskkill")
                .args(["/f", "/im", "casparcg-client.exe"])
                .output();
            wait_for("the Rust client to close", Duration::from_secs(30), || {
                !image_running()
            });
        } else {
            wait_for("the Rust build to start", Duration::from_secs(180), || {
                log_lines(&log).len() == 2
            });
            assert_eq!(log_lines(&log)[1], "started 2.3.1-322 rust");
            assert_eq!(
                std::fs::read_to_string(app.join("build.txt")).unwrap(),
                "2.3.1-322 rust"
            );
        }

        // In place, and the C++ build kept.
        assert_eq!(
            std::fs::read(app.join("casparcg-client.exe")).unwrap(),
            new_exe
        );
        assert_eq!(
            std::fs::read(app.join("Processing.NDI.Lib.x64.dll")).unwrap(),
            zip_entry(&package, "/Processing.NDI.Lib.x64.dll"),
            "the package's NDI runtime replaced the C++ one"
        );
        assert!(
            !app.join(format!("casparcg-client-{tag}")).exists(),
            "the folder inside the package was not copied in as a folder"
        );
        // robocopy adds and overwrites; it never deletes. The C++ build's Qt
        // files stay beside the Rust exe, which does not load them.
        assert!(app.join("Qt6Core.dll").exists());
        assert!(app.join("platforms/qwindows.dll").exists());
        let previous = staging(&env).join("previous");
        assert_eq!(
            std::fs::read_to_string(previous.join("build.txt")).unwrap(),
            "2.3.1-321 c++",
            "the C++ build is kept whole"
        );
        assert_eq!(
            std::fs::read_to_string(previous.join("update-backup-of.txt"))
                .unwrap()
                .trim(),
            cpp_text
        );
        assert_eq!(
            std::fs::read_to_string(previous.join("Database-at-update.s3db")).unwrap(),
            "the venue's settings",
            "the settings as they were, kept beside the replaced build"
        );
        assert!(
            !previous.join("updates").exists(),
            "the backup did not copy itself"
        );

        // Now the Rust client: Put Back Previous Build.
        let rust_env = UpdaterEnv {
            version: (
                rust_version.major,
                rust_version.minor,
                rust_version.revision,
                rust_version.build,
            ),
            ..env.clone()
        };
        let mut rust = updater(rust_env, settings(&server, &[]));
        assert!(rust.buttons().previous, "Put Back is offered");
        assert_eq!(rust.previous_build_text(), cpp_text);
        let confirm = rust.prepare_restore().expect("asks first");
        assert_eq!(
            confirm.text,
            format!("Close the client and put back {cpp_text}?")
        );
        let lines_before = log_lines(&log).len();
        assert!(rust.start_restore(), "{:?}", rust.said);
        wait_for(
            "the C++ build to start again",
            Duration::from_secs(180),
            || log_lines(&log).len() == lines_before + 1,
        );
        assert_eq!(log_lines(&log).last().unwrap(), "started 2.3.1-321 c++");
        assert_eq!(
            std::fs::read_to_string(app.join("build.txt")).unwrap(),
            "2.3.1-321 c++"
        );
        assert_eq!(
            std::fs::read(app.join("Processing.NDI.Lib.x64.dll")).unwrap(),
            b"c++ Processing.NDI.Lib.x64.dll",
            "the C++ build's files are back"
        );
        // The two traded places: the Rust build is now the one kept.
        assert_eq!(
            std::fs::read(previous.join("casparcg-client.exe")).unwrap(),
            new_exe
        );
        assert_eq!(
            std::fs::read_to_string(previous.join("update-backup-of.txt"))
                .unwrap()
                .trim(),
            cr::describe(&rust_version)
        );
        assert_eq!(
            std::fs::read_to_string(home.join(".CasparCG/Client/Database.s3db")).unwrap(),
            "the venue's settings",
            "settings stay as they are"
        );

        std::env::remove_var(ROLE);
        drop(server);
    }
}
