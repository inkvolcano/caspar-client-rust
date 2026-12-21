//! Download CasparCG Server: listing, checking, unpacking beside the current
//! install, carrying the config over and pointing the server at the new
//! folder, against a scripted GitHub and nightly site.

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use caspar_updater::host::{DeviceModel, Devices, Settings};
use caspar_updater::http::scripted::ScriptedHttp;
use caspar_updater::process_control::Processes;
use caspar_updater::server_download::{size_text, InstallOutcome, Row, ServerDownload};
use sha2::{Digest, Sha256};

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

#[derive(Default)]
struct DeviceList {
    devices: Mutex<Vec<DeviceModel>>,
    connected: Mutex<Vec<String>>,
}
impl Devices for DeviceList {
    fn all(&self) -> Vec<DeviceModel> {
        self.devices.lock().unwrap().clone()
    }
    fn set_server_path(&self, name: &str, path: &str) {
        for d in self.devices.lock().unwrap().iter_mut() {
            if d.name == name {
                d.server_path = path.to_string();
            }
        }
    }
    fn connect_if_disconnected(&self, name: &str) {
        self.connected.lock().unwrap().push(name.to_string());
    }
}

/// Pretend processes: what runs from where, and what will stop.
#[derive(Default)]
struct Pretend {
    running: Mutex<Vec<(u32, String)>>,
    stubborn: Vec<u32>,
    started: Mutex<Vec<String>>,
}
impl Processes for Pretend {
    fn running_from(&self, executable: &str) -> Vec<u32> {
        self.running
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, p)| caspar_updater::process_control::same_path(p, executable))
            .map(|(pid, _)| *pid)
            .collect()
    }
    fn is_running(&self, pid: u32) -> bool {
        self.running.lock().unwrap().iter().any(|(p, _)| *p == pid)
    }
    fn terminate(&self, pid: u32) -> bool {
        if self.stubborn.contains(&pid) {
            return false;
        }
        self.running.lock().unwrap().retain(|(p, _)| *p != pid);
        true
    }
    fn is_file(&self, path: &str) -> bool {
        std::path::Path::new(path).is_file()
    }
    fn start_detached(&self, executable: &str) -> bool {
        self.started.lock().unwrap().push(executable.to_string());
        true
    }
    fn supported(&self) -> bool {
        true
    }
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
    }
    out.into_inner()
}

const RELEASES: &str = "https://api.github.com/repos/CasparCG/server/releases?per_page=40";
const NIGHTLIES: &str = "https://casparcg.com/builds/CasparCG%20Server/";

struct Setup {
    _dir: tempfile::TempDir,
    root: String,
    old: String,
    http: ScriptedHttp,
    devices: Arc<DeviceList>,
}

fn setup(zip: &[u8], digest: &str) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_string_lossy().replace('\\', "/");
    let old = format!("{root}/CasparCG Server 2.4.3");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(format!("{old}/casparcg.exe"), b"old server").unwrap();
    std::fs::write(
        format!("{old}/casparcg.config"),
        "<configuration><paths><media-path>media/</media-path><log-path>log/</log-path></paths></configuration>",
    )
    .unwrap();

    let http = ScriptedHttp::new();
    http.route(
        "GET",
        RELEASES,
        200,
        format!(
            r#"[{{"tag_name":"v2.5.1-stable","name":"CasparCG Server 2.5.1","published_at":"2025-09-01T10:00:00Z","body":"Release notes","assets":[{{"name":"casparcg-server-v2.5.1-windows.zip","size":{},"browser_download_url":"https://github.com/dl/2.5.1.zip","digest":"{digest}"}}]}},
               {{"tag_name":"v2.6.0-rc1","prerelease":true,"published_at":"2026-01-01T10:00:00Z","assets":[{{"name":"casparcg-server-v2.6.0-rc1-windows.zip","size":5,"browser_download_url":"https://github.com/dl/rc1.zip"}}]}}]"#,
            zip.len()
        ),
    );
    http.route("GET", "https://github.com/dl/2.5.1.zip", 200, zip.to_vec());
    http.route(
        "GET",
        &format!("{NIGHTLIES}master/"),
        200,
        r#"<a href="casparcg-server-fe19ac0d1-windows.zip">x</a>   2026-10-15 03:12  296M"#,
    );
    http.route("GET", &format!("{NIGHTLIES}v2.5.x/"), 500, "");
    http.route(
        "GET",
        NIGHTLIES,
        200,
        r#"<a href="v2.5.x/">v2.5.x/</a> <a href="master/">master/</a>"#,
    );

    let devices = Arc::new(DeviceList::default());
    devices.devices.lock().unwrap().push(DeviceModel {
        name: "Studio".into(),
        version: "2.4.3 abc Stable".into(),
        server_path: old.clone(),
        ..DeviceModel::default()
    });

    Setup {
        _dir: dir,
        root,
        old,
        http,
        devices,
    }
}

/// `QDir::toNativeSeparators`.
fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn stable(d: &ServerDownload) -> usize {
    d.builds.iter().position(|b| b.version == "2.5.1").unwrap()
}

fn dialog(s: &Setup) -> ServerDownload {
    let mut d = ServerDownload::new(
        "Studio",
        Arc::new(MapSettings::default()),
        s.devices.clone(),
        Arc::new(s.http.clone()),
    );
    d.install_supported = true;
    d
}

// difference: updater/network-error-texts-close-qt-s
#[tokio::test]
async fn the_list_and_what_it_says() {
    let zip = zip_of(&[("casparcg.exe", b"new")]);
    let s = setup(&zip, "");
    let mut d = dialog(&s);
    assert_eq!(
        d.current_text(),
        format!(
            "'Studio' runs from {} and reports version 2.4.3 abc Stable.",
            native(&s.old)
        )
    );
    assert!(d.keep_config, "a config there is kept by default");
    assert_eq!(
        d.parent_folder,
        caspar_updater::platform::to_native_separators(&s.root),
        "builds go beside the current one"
    );

    d.refresh().await;
    assert!(d.said.problem);
    assert_eq!(
        d.said.text,
        "Nightly builds of v2.5.x could not be listed: Error transferring https://casparcg.com/builds/CasparCG%20Server/v2.5.x/?C=M;O=D - server replied: Internal Server Error"
    );

    let rows = d.rows();
    assert_eq!(rows[0], Row::Heading("Releases".into()));
    match &rows[1] {
        Row::Build { title, size, .. } => {
            assert_eq!(title, "CasparCG Server 2.5.1  (Stable)");
            assert_eq!(size, &size_text(zip.len() as i64));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        rows[2],
        Row::Heading("Nightly builds: master".into()),
        "pre-releases are hidden until asked for"
    );
    d.show_prereleases = true;
    assert!(
        matches!(&d.rows()[1], Row::Build { title, .. } if title == "2.6.0 rc1  (Pre-release)"),
        "newest first"
    );

    let notes = d.choose(Some(stable(&d)));
    assert_eq!(
        notes,
        "# CasparCG Server 2.5.1\n\nGitHub publishes no checksum for this download, so it is checked for its full size.\n\nInstalls into a new folder, **CasparCG Server 2.5.1**.\n\n---\n\nRelease notes"
    );
    let nightly = d.builds.iter().position(|b| b.branch == "master").unwrap();
    let notes = d.choose(Some(nightly));
    assert!(notes.contains("commit [fe19ac0](https://github.com/CasparCG/server/commit/fe19ac0)"));
    assert!(notes.contains("**CasparCG Server master 2026-10-15 fe19ac0**"));
}

#[tokio::test]
async fn install_carry_config_point_and_switch() {
    let zip = zip_of(&[
        ("casparcg.exe", b"new server"),
        ("scanner.exe", b"new scanner"),
        ("casparcg.config", b"<shipped/>"),
    ]);
    let digest = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(&zip)).to_uppercase()
    );
    let s = setup(&zip, &digest);
    let mut d = dialog(&s);
    d.refresh().await;
    d.choose(Some(stable(&d)));

    let plan = d.prepare_install().expect("a plan");
    let target = format!("{}/CasparCG Server 2.5.1", s.root);
    assert_eq!(
        plan.question,
        format!(
            "Download CasparCG Server 2.5.1 ({}).\n\nUnpack it into {}\n\nCopy this server's casparcg.config into it, after a dated backup beside the original.\n\nPoint 'Studio' at the new folder.\n\nThe running server is not stopped or changed.",
            size_text(zip.len() as i64),
            caspar_updater::platform::to_native_separators(&target)
        )
    );

    let job = d.begin_install().unwrap();
    let outcome = job.run(|_| {}).await;
    assert_eq!(outcome, InstallOutcome::Installed(target.clone()));

    let processes = Pretend::default();
    processes
        .running
        .lock()
        .unwrap()
        .push((11, format!("{}/casparcg.exe", s.old)));
    processes
        .running
        .lock()
        .unwrap()
        .push((12, format!("{}/scanner.exe", s.old)));
    std::fs::write(format!("{}/scanner.exe", s.old), b"old scanner").unwrap();

    let switch = d.finish_install(outcome, &processes);
    assert!(!d.said.problem, "{}", d.said.text);
    let lines: Vec<&str> = d.said.text.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "Installed CasparCG Server 2.5.1 in {}.",
            caspar_updater::platform::to_native_separators(&target)
        )
    );
    assert!(lines[1].starts_with("casparcg.config carried over (backup: casparcg.config."));
    assert_eq!(
        lines[2],
        "These relative paths now point at the old folder, where their files are:"
    );
    assert_eq!(
        lines[3],
        format!("  media-path: media/ -> {}/media/", s.old)
    );

    let carried = std::fs::read_to_string(format!("{target}/casparcg.config")).unwrap();
    assert!(carried.contains(&format!(
        "<media-path>{}/media/</media-path><log-path>log/</log-path>",
        s.old
    )));
    assert_eq!(
        std::fs::read(format!("{target}/casparcg.config.shipped")).unwrap(),
        b"<shipped/>"
    );
    let backups: Vec<_> = std::fs::read_dir(&s.old)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
        .collect();
    assert_eq!(backups.len(), 1, "a dated backup beside the original");
    assert!(
        !std::path::Path::new(&format!("{target}.zip")).exists(),
        "the zip is cleared away"
    );

    assert_eq!(
        s.devices.by_name("Studio").unwrap().server_path,
        caspar_updater::platform::to_native_separators(&target),
        "a folder stays a folder"
    );

    let (old_exe, new_exe) =
        switch.expect("the old server is still running, so a switch is offered");
    assert!(d
        .switch_question()
        .contains("Every output of 'Studio' stops until the new server is up."));
    d.switch_server(&processes, &old_exe, &new_exe).await;
    assert_eq!(
        d.said.text,
        format!(
            "Switched: 'Studio' now runs from {}.",
            caspar_updater::platform::to_native_separators(&target)
        )
    );
    assert!(
        processes.running.lock().unwrap().is_empty(),
        "the old server and scanner were stopped"
    );
    assert_eq!(
        *processes.started.lock().unwrap(),
        vec![
            format!("{target}/scanner.exe"),
            format!("{target}/casparcg.exe")
        ],
        "the scanner first, then the server"
    );
    assert_eq!(
        *s.devices.connected.lock().unwrap(),
        vec!["Studio".to_string()]
    );

    // A second install of the same build gets a folder of its own.
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    assert_eq!(d.target_folder, format!("{target} (2)"));
}

#[tokio::test]
async fn a_download_that_fails_its_check_is_thrown_away() {
    let zip = zip_of(&[("casparcg.exe", b"new")]);
    let s = setup(
        &zip,
        "sha256:0000000000000000000000000000000000000000000000000000000000000000",
    );
    let mut d = dialog(&s);
    d.refresh().await;
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    let outcome = d.begin_install().unwrap().run(|_| {}).await;
    assert_eq!(
        outcome,
        InstallOutcome::Failed {
            text: "The download does not match the checksum GitHub published for it. It has been thrown away; nothing was installed.".into(),
            problem: true
        }
    );
    let left: Vec<_> = std::fs::read_dir(&s.root)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(
        left.len(),
        1,
        "only the old server folder is there: {left:?}"
    );
}

// difference: updater/server-zips-unpacked-zip-crate-not
#[tokio::test]
async fn not_a_zip_and_no_server_in_it() {
    let s = setup(b"<html>an error page</html>", "");
    let mut d = dialog(&s);
    d.refresh().await;
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    let outcome = d.begin_install().unwrap().run(|_| {}).await;
    assert!(
        matches!(outcome, InstallOutcome::Failed { ref text, .. } if text == "What arrived is not a zip file. It has been thrown away; nothing was installed.")
    );

    let zip = zip_of(&[("readme.txt", b"no server here")]);
    let s = setup(&zip, "");
    let mut d = dialog(&s);
    d.refresh().await;
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    let outcome = d.begin_install().unwrap().run(|_| {}).await;
    assert!(
        matches!(outcome, InstallOutcome::Failed { ref text, .. } if text == "The zip holds no casparcg.exe, so nothing was installed.")
    );
    assert!(
        !std::path::Path::new(&format!("{}/CasparCG Server 2.5.1", s.root)).exists(),
        "the folder it made is removed"
    );

    // One folder inside is followed down.
    let zip = zip_of(&[("CasparCG Server/casparcg.exe", b"x")]);
    let s = setup(&zip, "");
    let mut d = dialog(&s);
    d.refresh().await;
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    let outcome = d.begin_install().unwrap().run(|_| {}).await;
    assert_eq!(
        outcome,
        InstallOutcome::Installed(format!("{}/CasparCG Server 2.5.1/CasparCG Server", s.root))
    );

    // An entry that climbs out is refused.
    let zip = zip_of(&[("../escape.exe", b"x")]);
    let s = setup(&zip, "");
    let mut d = dialog(&s);
    d.refresh().await;
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    let outcome = d.begin_install().unwrap().run(|_| {}).await;
    assert!(
        matches!(outcome, InstallOutcome::Failed { ref text, .. } if text.starts_with("The zip could not be unpacked: "))
    );
    assert!(!std::path::Path::new(&format!("{}/escape.exe", s.root)).exists());
}

#[tokio::test]
async fn a_server_that_will_not_stop_is_not_doubled() {
    let processes = Pretend {
        stubborn: vec![7],
        ..Pretend::default()
    };
    processes
        .running
        .lock()
        .unwrap()
        .push((7, "/srv/old/casparcg.exe".into()));
    let problem = caspar_updater::process_control::stop_then_start(
        &processes,
        &["/srv/old/casparcg.exe".into()],
        &["/srv/new/casparcg.exe".into()],
    )
    .await;
    assert_eq!(problem, "casparcg.exe did not stop. It may run as administrator or as a Windows service, which a client running as a normal user cannot stop. Nothing was started.");
    assert!(processes.started.lock().unwrap().is_empty());
}

#[test]
fn installing_is_refused_off_windows_when_unsupported() {
    let s = setup(b"", "");
    let mut d = dialog(&s);
    d.install_supported = false;
    assert!(d.prepare_install().is_none());
    assert_eq!(
        d.said.text,
        "Installing a server build is only done on Windows. Download the zip from the CasparCG website instead."
    );
}

// difference: updater/n-inside-names-not-re-substituted
#[test]
fn percent_numbers_in_names_are_shown_as_written() {
    let s = setup(&zip_of(&[("casparcg.exe", b"x")]), "");
    {
        let mut devices = s.devices.devices.lock().unwrap();
        devices[0].name = "%2 Studio".into();
        devices[0].version = "2.4.3 %1".into();
    }
    let d = ServerDownload::new(
        "%2 Studio",
        Arc::new(MapSettings::default()),
        s.devices.clone(),
        Arc::new(s.http.clone()),
    );
    // Chained QString::arg would fill the %2 and %1 again.
    assert_eq!(
        d.current_text(),
        format!(
            "'%2 Studio' runs from {} and reports version 2.4.3 %1.",
            native(&s.old)
        )
    );
}

#[test]
fn sizes_read_as_the_original_writes_them() {
    assert_eq!(size_text(0), "");
    assert_eq!(size_text(312_345_678), "298 MB");
    assert_eq!(size_text(1024 * 1024 * 1024 + 200 * 1024 * 1024), "1.2 GB");
    // An exact tie: Qt rounds it away from zero, not to even.
    assert_eq!(size_text(1280 * 1024 * 1024), "1.3 GB");
    assert_eq!(
        size_text(1024 * 1024 / 2),
        "1 MB",
        "a half rounds up, as qRound64 does"
    );
}

/// Added by mutation testing (item 364): a server that takes one poll to
/// stop is waited for, and the new one started.
#[tokio::test]
async fn a_server_that_stops_after_a_poll_is_replaced() {
    struct Slow {
        polls: Mutex<u32>,
        started: Mutex<Vec<String>>,
    }
    impl Processes for Slow {
        fn running_from(&self, executable: &str) -> Vec<u32> {
            if executable.contains("/old/") {
                vec![7]
            } else {
                Vec::new()
            }
        }
        fn is_running(&self, _: u32) -> bool {
            let mut polls = self.polls.lock().unwrap();
            *polls += 1;
            *polls == 1
        }
        fn terminate(&self, _: u32) -> bool {
            true
        }
        fn is_file(&self, _: &str) -> bool {
            true
        }
        fn start_detached(&self, executable: &str) -> bool {
            self.started.lock().unwrap().push(executable.to_string());
            true
        }
        fn supported(&self) -> bool {
            true
        }
    }
    let processes = Slow {
        polls: Mutex::new(0),
        started: Mutex::new(Vec::new()),
    };
    let problem = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        caspar_updater::process_control::stop_then_start(
            &processes,
            &["/srv/old/casparcg.exe".into()],
            &["/srv/new/casparcg.exe".into()],
        ),
    )
    .await
    .expect("started as soon as the old one stopped");
    assert_eq!(problem, "");
    assert_eq!(*processes.polls.lock().unwrap(), 2);
    assert_eq!(
        *processes.started.lock().unwrap(),
        ["/srv/new/casparcg.exe"]
    );
}

#[test]
fn blank_paths_are_never_the_same_file() {
    use caspar_updater::process_control::same_path;
    assert!(!same_path("", ""));
    assert!(!same_path("  ", "  "));
    assert!(!same_path("", "C:/x.exe"));
    // "." loses its trailing dot and is blank too, but only after the check.
    assert!(!same_path("", "."));
    assert!(!same_path(".", ""));
    assert!(same_path("C:/X.EXE.", "c:/x.exe"));
}

/// The zip URL answered by hand, everything else by the scripted sites:
/// a size announced other than what arrives, or none at all.
struct OddZip {
    sites: ScriptedHttp,
    body: Vec<u8>,
    announced: Option<u64>,
    status: u16,
}
impl caspar_updater::http::Http for OddZip {
    fn send(
        &self,
        request: caspar_updater::http::Request,
    ) -> futures_util::future::BoxFuture<'static, Result<caspar_updater::http::Response, String>>
    {
        use futures_util::{FutureExt, StreamExt};
        if !request.url.ends_with("2.5.1.zip") {
            return self.sites.send(request);
        }
        let body = self.body.clone();
        let announced = self.announced;
        let status = self.status;
        async move {
            Ok(caspar_updater::http::Response {
                status,
                reason: if status == 404 { "Not Found" } else { "OK" }.into(),
                content_length: announced,
                url: None,
                body: futures_util::stream::iter(vec![Ok(body)]).boxed(),
            })
        }
        .boxed()
    }
}

async fn install_with(s: &Setup, zip: OddZip) -> (InstallOutcome, Vec<u8>) {
    let mut d = ServerDownload::new(
        "Studio",
        Arc::new(MapSettings::default()),
        s.devices.clone(),
        Arc::new(zip),
    );
    d.install_supported = true;
    d.refresh().await;
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    let percents = Mutex::new(Vec::new());
    let outcome = d
        .begin_install()
        .unwrap()
        .run(|e| {
            if let caspar_updater::server_download::JobEvent::Percent(p) = e {
                percents.lock().unwrap().push(p);
            }
        })
        .await;
    (outcome, percents.into_inner().unwrap())
}

/// Added by mutation testing (item 364): progress is counted against the
/// announced size, else GitHub's; a short download, a refused one and a
/// stopped one each say so.
#[tokio::test]
async fn progress_short_refused_and_stopped_downloads() {
    let zip = zip_of(&[("casparcg.exe", b"new")]);
    // GitHub lists it four times bigger than it is.
    let s = setup(&vec![0u8; zip.len() * 4], "");
    let (outcome, percents) = install_with(
        &s,
        OddZip {
            sites: s.http.clone(),
            body: zip.clone(),
            announced: Some(zip.len() as u64),
            status: 200,
        },
    )
    .await;
    assert!(
        matches!(outcome, InstallOutcome::Installed(_)),
        "{outcome:?}"
    );
    assert_eq!(percents, [100], "against the announced size");

    let s = setup(&vec![0u8; zip.len() * 4], "");
    let (outcome, percents) = install_with(
        &s,
        OddZip {
            sites: s.http.clone(),
            body: zip.clone(),
            announced: None,
            status: 200,
        },
    )
    .await;
    assert!(
        matches!(outcome, InstallOutcome::Installed(_)),
        "{outcome:?}"
    );
    assert_eq!(
        percents,
        [25],
        "against GitHub's size when none is announced"
    );

    // No size anywhere: no progress to show.
    let s = setup(b"", "");
    let (outcome, percents) = install_with(
        &s,
        OddZip {
            sites: s.http.clone(),
            body: zip.clone(),
            announced: None,
            status: 200,
        },
    )
    .await;
    assert!(
        matches!(outcome, InstallOutcome::Installed(_)),
        "{outcome:?}"
    );
    assert!(percents.is_empty(), "{percents:?}");

    let s = setup(&zip, "");
    let (outcome, _) = install_with(
        &s,
        OddZip {
            sites: s.http.clone(),
            body: zip.clone(),
            announced: Some(zip.len() as u64 + 10),
            status: 200,
        },
    )
    .await;
    assert_eq!(
        outcome,
        InstallOutcome::Failed {
            text: format!(
                "The download stopped short: {} of {} bytes arrived. It has been thrown away; nothing was installed.",
                zip.len(),
                zip.len() + 10
            ),
            problem: true
        }
    );

    let s = setup(&zip, "");
    let (outcome, _) = install_with(
        &s,
        OddZip {
            sites: s.http.clone(),
            body: b"gone".to_vec(),
            announced: Some(4),
            status: 404,
        },
    )
    .await;
    assert!(
        matches!(&outcome, InstallOutcome::Failed { text, problem: true } if text.starts_with("The download failed: ") && text.contains("Not Found")),
        "{outcome:?}"
    );

    let s = setup(&zip, "");
    let mut d = dialog(&s);
    d.refresh().await;
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    assert_eq!(d.close_question(), None, "nothing to stop yet");
    let job = d.begin_install().unwrap();
    assert_eq!(
        d.close_question(),
        Some("Stop the download? What has arrived so far is thrown away.")
    );
    job.canceller()
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let outcome = job.run(|_| {}).await;
    assert_eq!(
        outcome,
        InstallOutcome::Failed {
            text: "The download was stopped. Nothing was kept.".into(),
            problem: false
        }
    );
    assert!(!std::path::Path::new(&format!("{}/CasparCG Server 2.5.1", s.root)).exists());
}

/// Added by mutation testing (item 364): GitHub's hourly limit is named,
/// the chosen build survives a refresh, and a choice past the end is none.
#[tokio::test]
async fn listing_limits_choice_and_running_marker() {
    let s = setup(&zip_of(&[("casparcg.exe", b"x")]), "");
    let mut d = dialog(&s);
    assert_eq!(d.title(), "Download CasparCG Server - Studio");
    d.refresh().await;
    let nightly = d.builds.iter().position(|b| b.branch == "master").unwrap();
    d.choose(Some(nightly));
    // A listing that arrives while a build is chosen keeps it chosen.
    let listing = caspar_updater::server_download::list_builds(&s.http, RELEASES, NIGHTLIES).await;
    d.finish_listing(listing);
    assert_eq!(d.chosen, Some(nightly), "kept where it still is");
    assert_eq!(d.choose(Some(d.builds.len())), "");
    assert_eq!(d.chosen, None);

    // The running server's build is marked, a nightly never is.
    for running in ["2.5.1", "2.5.1 abc Stable"] {
        d.running_version = running.into();
        let titles: Vec<String> = d
            .rows()
            .into_iter()
            .filter_map(|r| match r {
                Row::Build { title, .. } => Some(title),
                _ => None,
            })
            .collect();
        assert_eq!(
            titles[0], "CasparCG Server 2.5.1  (Stable)  - running now",
            "{running}"
        );
        assert!(!titles[1].contains("running now"), "{titles:?}");
    }
    d.running_version = "2.5.10".into();
    assert!(matches!(&d.rows()[1], Row::Build { title, .. } if !title.contains("running")));

    d.apply(caspar_updater::server_download::JobEvent::Say(
        "Unpacking".into(),
    ));
    assert_eq!(d.said.text, "Unpacking");
    d.connect_device();
    assert_eq!(*s.devices.connected.lock().unwrap(), ["Studio"]);

    let http = ScriptedHttp::new();
    http.route("GET", RELEASES, 403, "rate limited");
    http.route("GET", NIGHTLIES, 200, "");
    let mut d = ServerDownload::new(
        "Studio",
        Arc::new(MapSettings::default()),
        s.devices.clone(),
        Arc::new(http),
    );
    d.refresh().await;
    assert!(d.said.problem);
    assert!(
        d.said.text.starts_with(
            "GitHub refused to list releases (its hourly limit for this address may be used up)."
        ),
        "{}",
        d.said.text
    );
}

/// Added by mutation testing (item 364): no config, or Keep config off,
/// means nothing is carried; Point off means no switch is offered.
#[tokio::test]
async fn config_and_switch_only_as_ticked() {
    let zip = zip_of(&[("casparcg.exe", b"new"), ("casparcg.config", b"<shipped/>")]);
    let s = setup(&zip, "");
    std::fs::remove_file(format!("{}/casparcg.config", s.old)).unwrap();
    let d = dialog(&s);
    assert!(!d.has_config());
    assert_eq!(
        d.keep_config_tooltip(),
        "There is no casparcg.config in the current server folder to keep."
    );

    let s = setup(&zip, "");
    let mut d = dialog(&s);
    assert!(d.has_config());
    assert_eq!(
        d.keep_config_tooltip(),
        "The new build's own config is kept beside it as casparcg.config.shipped, to look up new options."
    );
    d.refresh().await;
    d.choose(Some(stable(&d)));
    d.keep_config = false;
    d.point_server = false;
    let plan = d.prepare_install().unwrap();
    assert!(
        !plan.question.contains("casparcg.config"),
        "{}",
        plan.question
    );
    assert!(!plan.question.contains("Point"), "{}", plan.question);
    let outcome = d.begin_install().unwrap().run(|_| {}).await;
    let InstallOutcome::Installed(folder) = outcome.clone() else {
        panic!("{outcome:?}")
    };
    let processes = Pretend::default();
    processes
        .running
        .lock()
        .unwrap()
        .push((11, format!("{}/casparcg.exe", s.old)));
    assert_eq!(d.finish_install(outcome, &processes), None, "not pointed");
    assert_eq!(
        d.said.text,
        format!(
            "Installed CasparCG Server 2.5.1 in {}.",
            caspar_updater::platform::to_native_separators(&folder)
        )
    );
    assert_eq!(
        std::fs::read(format!("{folder}/casparcg.config")).unwrap(),
        b"<shipped/>",
        "the new build keeps its own"
    );

    // Pointed, but processes cannot be told here: no switch either.
    struct Blind(Pretend);
    impl Processes for Blind {
        fn running_from(&self, e: &str) -> Vec<u32> {
            self.0.running_from(e)
        }
        fn is_running(&self, pid: u32) -> bool {
            self.0.is_running(pid)
        }
        fn terminate(&self, pid: u32) -> bool {
            self.0.terminate(pid)
        }
        fn is_file(&self, path: &str) -> bool {
            self.0.is_file(path)
        }
        fn start_detached(&self, e: &str) -> bool {
            self.0.start_detached(e)
        }
        fn supported(&self) -> bool {
            false
        }
    }
    d.point_server = true;
    d.choose(Some(stable(&d)));
    d.prepare_install().unwrap();
    let outcome = d.begin_install().unwrap().run(|_| {}).await;
    assert_eq!(d.finish_install(outcome, &Blind(processes)), None);
    assert!(!d.said.problem, "{}", d.said.text);
}

/// Added by mutation testing (item 364): the folder to install into must
/// exist and be absolute.
#[tokio::test]
async fn the_install_folder_must_exist_and_be_absolute() {
    let s = setup(&zip_of(&[("casparcg.exe", b"x")]), "");
    let mut d = dialog(&s);
    d.refresh().await;
    for parent in [format!("{}/missing", s.root), ".".to_string()] {
        d.choose(Some(stable(&d)));
        d.parent_folder = parent.clone();
        assert!(d.prepare_install().is_none(), "{parent}");
        assert_eq!(d.said.text, "Choose an existing folder to install into.");
    }
}

/// `QString::number(x, 'f', 1)` rounds an exact tie away from zero, as
/// `qtcompat::fmt_f` does: 1.25 GB is "1.3 GB", 1.75 GB is "1.8 GB".
#[test]
fn sizes_round_exact_ties_away_from_zero_as_qt_does() {
    use caspar_updater::server_download::size_text;
    const GB: i64 = 1024 * 1024 * 1024;
    assert_eq!(size_text(GB + GB / 4), "1.3 GB");
    assert_eq!(size_text(GB + GB * 3 / 4), "1.8 GB");
    assert_eq!(size_text(2 * GB + GB / 4), "2.3 GB");
}
