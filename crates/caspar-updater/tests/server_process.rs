//! tools/test-serverprocess.cpp, and the release watcher.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use caspar_updater::host::Settings;
use caspar_updater::http::scripted::ScriptedHttp;
use caspar_updater::process_control::*;
use caspar_updater::release_watcher::{self, ServerReleaseWatcher};

#[test]
fn paths_and_what_the_menu_offers() {
    if cfg!(windows) {
        assert!(
            same_path(
                r"C:\CasparCG\Server\casparcg.exe",
                "c:/casparcg/server/CASPARCG.EXE"
            ),
            "the same file written two ways is the same"
        );
        assert!(
            !same_path(
                r"C:\CasparCG\Server\casparcg.exe",
                r"C:\CasparCG\Server2\casparcg.exe"
            ),
            "another folder's copy is not"
        );
        assert!(
            same_path(
                &scanner_path_for(r"C:\CasparCG\Server\casparcg.exe"),
                "C:/CasparCG/Server/scanner.exe"
            ),
            "the scanner is beside the server"
        );
    } else {
        assert!(same_path(
            "/srv/CasparCG/Server/casparcg.exe",
            "/srv/casparcg/server//CASPARCG.EXE"
        ));
        assert!(!same_path(
            "/srv/CasparCG/Server/casparcg.exe",
            "/srv/CasparCG/Server2/casparcg.exe"
        ));
        assert!(same_path(
            &scanner_path_for("/srv/CasparCG/Server/casparcg.exe"),
            "/srv/CasparCG/Server/scanner.exe"
        ));
    }
    assert!(!same_path("", r"C:\x.exe"), "an empty path matches nothing");
    assert!(scanner_path_for("").is_empty(), "no server, no scanner");
    assert!(
        server_executable_for("   ").is_empty(),
        "nothing set is no server"
    );
    assert_eq!(
        server_executable_for("C:/CasparCG/Server/casparcg.exe"),
        "C:/CasparCG/Server/casparcg.exe",
        "an executable is kept as it is"
    );

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_string_lossy().replace('\\', "/");
    assert!(
        same_path(
            &server_executable_for(&folder),
            &format!("{folder}/casparcg.exe")
        ),
        "a folder means the casparcg.exe in it"
    );

    let state = availability_for("The server", false, true, 0, 0);
    assert!(
        !state.can_start && !state.can_stop && state.note.contains("not found"),
        "an executable that is not there cannot be started"
    );
    let state = availability_for("The server", true, true, 0, 0);
    assert!(
        state.can_start && !state.can_stop && state.note == "The server is not running",
        "one that is there and not running can"
    );
    let state = availability_for("The server", true, true, 1, 0);
    assert!(
        !state.can_start && state.can_stop && state.note == "The server is running",
        "a running one is stopped, not started again"
    );
    let state = availability_for("The server", true, true, 2, 0);
    assert!(
        state.note.contains("2 of them"),
        "and says when more than one is running"
    );
    let state = availability_for("The server", true, true, 0, 1);
    assert!(
        !state.can_start && !state.can_stop && state.note.contains("another user or as a service"),
        "one running as a service is neither started nor called stopped"
    );
    let state = availability_for("The scanner", true, false, 0, 0);
    assert!(
        state.can_start && !state.can_stop && state.note.contains("Windows only"),
        "without process control, only starting is offered"
    );
}

/// The Windows half: a copy of PING.EXE named casparcg.exe stands in for the server.
#[cfg(windows)]
#[test]
fn a_real_process_is_found_by_its_path_and_stopped() {
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_string_lossy().replace('\\', "/");
    let fake = format!("{root}/casparcg.exe");
    let elsewhere = format!("{root}/other/casparcg.exe");
    std::fs::create_dir_all(format!("{root}/other")).unwrap();
    let ping = format!(
        "{}/System32/PING.EXE",
        std::env::var("SystemRoot").unwrap_or("C:/Windows".into())
    );
    assert!(
        std::fs::copy(&ping, &fake).is_ok() && std::fs::copy(&ping, &elsewhere).is_ok(),
        "a stand-in server is in place"
    );

    assert!(
        same_path(&server_executable_for(&root), &fake),
        "a folder means the casparcg.exe in it"
    );
    assert!(
        running_from(&fake).is_empty(),
        "before starting, nothing runs from that path"
    );
    let args: Vec<String> = ["-n", "60", "127.0.0.1"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(start_detached(&fake, &args), "it starts detached");
    assert!(
        start_detached(&elsewhere, &args),
        "and a copy in another folder starts too"
    );

    let mut pids = Vec::new();
    for _ in 0..50 {
        if !pids.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        pids = running_from(&fake);
    }
    assert!(
        pids.len() == 1,
        "it is found by its path: {} process",
        pids.len()
    );
    assert!(!pids.is_empty() && is_running(pids[0]), "and is running");
    assert!(
        running_named("casparcg.exe").len() >= 2,
        "both copies are found by name"
    );
    let other = running_from(&elsewhere);
    assert!(
        other.len() == 1 && (pids.is_empty() || other[0] != pids[0]),
        "the other folder's copy is a different process"
    );

    assert!(!pids.is_empty() && terminate(pids[0]), "it is stopped");
    let mut gone = false;
    for _ in 0..50 {
        if gone {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        gone = pids.is_empty() || !is_running(pids[0]);
    }
    assert!(gone && running_from(&fake).is_empty(), "and is gone");
    assert_eq!(
        running_from(&elsewhere).len(),
        1,
        "while the copy in the other folder is untouched"
    );

    for pid in running_from(&elsewhere) {
        terminate(pid);
    }
    for _ in 0..50 {
        if running_from(&elsewhere).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        running_from(&elsewhere).is_empty(),
        "the other copy is cleaned up"
    );
}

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

#[tokio::test]
async fn the_watcher_tells_and_only_tells() {
    let settings = Arc::new(MapSettings::default());
    assert!(
        release_watcher::enabled(settings.as_ref()),
        "on unless set to false"
    );
    assert_eq!(
        release_watcher::releases_url(settings.as_ref()),
        "https://api.github.com/repos/CasparCG/server/releases?per_page=40"
    );
    settings.set("ServerNightliesUrl", "https://mirror.example/builds");
    assert_eq!(
        release_watcher::nightlies_url(settings.as_ref()),
        "https://mirror.example/builds/"
    );

    let http = ScriptedHttp::new();
    http.route(
        "GET",
        "https://api.github.com/",
        200,
        r#"[{"tag_name":"v2.5.1-stable","published_at":"2025-09-01T10:00:00Z","assets":[{"name":"casparcg-server-v2.5.1-windows.zip"}]},
            {"tag_name":"v2.6.0-rc1","prerelease":true,"published_at":"2026-01-01T10:00:00Z","assets":[{"name":"x-windows.zip"}]}]"#,
    );
    let watcher = ServerReleaseWatcher::new(settings.clone(), Arc::new(http.clone()));
    let mut changed = watcher.subscribe();
    watcher.check().await;
    assert_eq!(
        watcher.latest_stable(),
        "2.5.1",
        "a pre-release is not what a server is behind"
    );
    assert!(changed.has_changed().unwrap());
    changed.borrow_and_update();
    let request = &http.requests()[0];
    assert_eq!(request.header_value("Authorization"), None, "anonymous");
    assert_eq!(
        request.transfer_timeout,
        Some(std::time::Duration::from_secs(30))
    );

    http.clear_routes();
    watcher.check().await;
    assert_eq!(
        watcher.latest_stable(),
        "2.5.1",
        "a failed check changes nothing"
    );
    assert!(!changed.has_changed().unwrap());

    release_watcher::set_enabled(settings.as_ref(), false);
    assert_eq!(settings.get("ServerReleaseCheck"), "false");
    watcher.check().await;
    assert_eq!(watcher.latest_stable(), "", "turned off, it forgets");
    assert_eq!(http.requests().len(), 2, "and asks nothing");
}

/// Added by mutation testing (item 364): the check runs a minute after
/// start and then once a day, and a reply with no stable release in it
/// leaves what was known alone.
#[tokio::test]
async fn the_watcher_keeps_its_release_when_none_is_stable() {
    assert_eq!(release_watcher::FIRST_CHECK.as_secs(), 60);
    assert_eq!(release_watcher::CHECK_EVERY.as_secs(), 86_400);

    let settings = Arc::new(MapSettings::default());
    let http = ScriptedHttp::new();
    http.route(
        "GET",
        "https://api.github.com/",
        200,
        r#"[{"tag_name":"v2.5.1-stable","published_at":"2025-09-01T10:00:00Z","assets":[{"name":"casparcg-server-v2.5.1-windows.zip"}]}]"#,
    );
    let watcher = ServerReleaseWatcher::new(settings.clone(), Arc::new(http.clone()));
    watcher.check().await;
    assert_eq!(watcher.latest_stable(), "2.5.1");
    let mut changed = watcher.subscribe();
    changed.borrow_and_update();

    http.clear_routes();
    http.route(
        "GET",
        "https://api.github.com/",
        200,
        r#"[{"tag_name":"v2.6.0-rc1","prerelease":true,"published_at":"2026-01-01T10:00:00Z","assets":[{"name":"x-windows.zip"}]}]"#,
    );
    watcher.check().await;
    assert_eq!(
        watcher.latest_stable(),
        "2.5.1",
        "only pre-releases: nothing newer to tell"
    );
    assert!(!changed.has_changed().unwrap());
}
