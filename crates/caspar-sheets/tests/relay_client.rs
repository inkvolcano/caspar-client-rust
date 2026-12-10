//! Added by mutation testing (item 365): RelayClient's status, its log lines,
//! its retries and its poll timer, against a scripted HTTP server on 127.0.0.1.

use caspar_sheets::relay::RelayClient;
use caspar_sheets::{InstallerPacks, MemorySettings, Settings, TemplatePacks};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::broadcast;

/// A server answering each request with the next status of `statuses` (the
/// last one repeats), after `delay`. Returns its address and a request count.
async fn server(statuses: Vec<u16>, delay: Duration) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let n = seen.fetch_add(1, Ordering::SeqCst);
            let status = statuses[n.min(statuses.len() - 1)];
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => request.extend_from_slice(&buffer[..read]),
                    }
                }
                tokio::time::sleep(delay).await;
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            });
        }
    });
    (address, count)
}

fn client(
    url: &str,
    token: &str,
    templates: &std::path::Path,
) -> (RelayClient, Arc<MemorySettings>) {
    let settings = Arc::new(MemorySettings::new());
    settings.set("TemplatePushPath", templates.to_str().unwrap());
    settings.set("RelayEnabled", "true");
    settings.set("RelayUrl", url);
    settings.set("RelayToken", token);
    let packs: Arc<dyn TemplatePacks> = Arc::new(InstallerPacks::new(settings.clone()));
    (RelayClient::new(settings.clone(), packs), settings)
}

fn lines(rx: &mut broadcast::Receiver<String>) -> Vec<String> {
    let mut out = Vec::new();
    while let Ok(line) = rx.try_recv() {
        out.push(line);
    }
    out
}

#[tokio::test]
async fn a_new_client_has_not_run_and_counts_as_ok() {
    let dir = tempfile::tempdir().unwrap();
    let (relay, _) = client("", "", dir.path());
    assert!(!relay.is_busy());
    assert!(relay.last_run().is_none());
    assert_eq!(relay.last_summary(), "");
    assert!(relay.last_check_ok());
}

#[tokio::test]
async fn nothing_is_polled_without_an_address_a_token_or_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    for (url, token) in [("", "t"), ("http://127.0.0.1:9/r.php", ""), ("", "")] {
        let (relay, _) = client(url, token, dir.path());
        let mut rx = relay.subscribe();
        assert_eq!(relay.check_now().await, None, "{url:?} {token:?}");
        assert_eq!(lines(&mut rx), ["No address or no token, nothing to poll."]);
    }
    let (relay, settings) = client("http://127.0.0.1:9/r.php", "t", dir.path());
    settings.set("TemplatePushPath", "");
    let mut rx = relay.subscribe();
    assert!(relay_packs_root_is_empty(&settings));
    assert_eq!(relay.check_now().await, None);
    assert_eq!(
        lines(&mut rx),
        ["No template folder is configured on this machine."]
    );
}

/// With no folder set and no servers, InstallerPacks has nowhere to install.
fn relay_packs_root_is_empty(settings: &Arc<MemorySettings>) -> bool {
    InstallerPacks::new(settings.clone())
        .templates_root()
        .is_empty()
}

#[tokio::test]
async fn a_refused_poll_is_reported_and_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let (address, count) = server(vec![401], Duration::ZERO).await;
    let (relay, _) = client(&format!("{address}/relay.php"), "t", dir.path());
    let mut rx = relay.subscribe();
    let summary = relay.check_now().await;
    assert_eq!(summary.as_deref(), Some("wrong or missing token"));
    assert_eq!(count.load(Ordering::SeqCst), 1, "a refusal is not retried");
    assert!(!relay.is_busy());
    assert!(relay.last_run().is_some());
    assert_eq!(relay.last_summary(), "wrong or missing token");
    assert!(!relay.last_check_ok());
    let said = lines(&mut rx);
    assert_eq!(
        said.first().map(String::as_str),
        Some("Relay: asking what is there")
    );
    assert!(
        said.iter().any(|l| l == "Relay: wrong or missing token"),
        "{said:?}"
    );
}

#[tokio::test]
async fn github_lines_say_github() {
    let dir = tempfile::tempdir().unwrap();
    let (address, _) = server(vec![401], Duration::ZERO).await;
    let (relay, settings) = client("github:mock/templates", "t", dir.path());
    settings.set("RelayGitHubApi", &address);
    let mut rx = relay.subscribe();
    relay.check_now().await;
    let said = lines(&mut rx);
    assert_eq!(
        said.first().map(String::as_str),
        Some("GitHub: reading the tree")
    );
    assert!(
        said.iter().any(|l| l == "GitHub: wrong or missing token"),
        "{said:?}"
    );
}

#[tokio::test]
async fn a_server_error_is_tried_again_after_two_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let (address, count) = server(vec![503, 401], Duration::ZERO).await;
    let (relay, _) = client(&format!("{address}/relay.php"), "t", dir.path());
    let mut rx = relay.subscribe();
    let summary = relay.check_now().await;
    assert_eq!(summary.as_deref(), Some("wrong or missing token"));
    assert_eq!(count.load(Ordering::SeqCst), 2);
    assert!(lines(&mut rx)
        .iter()
        .any(|l| l == "Relay: no answer, trying again in 2s"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_poll_is_refused_while_one_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (address, count) = server(vec![401], Duration::from_millis(1500)).await;
    let (relay, _) = client(&format!("{address}/relay.php"), "t", dir.path());
    let running = relay.clone();
    let first = tokio::spawn(async move { running.check_now().await });
    while count.load(Ordering::SeqCst) == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(relay.is_busy());
    assert_eq!(relay.check_now().await, None);
    assert!(first.await.unwrap().is_some());
    assert!(!relay.is_busy());
}

/// One wait covers all four clients: the timer's first poll comes after five
/// seconds, and only the configured, still-running client may make it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_timer_polls_only_a_configured_running_client() {
    let dir = tempfile::tempdir().unwrap();
    let (on, on_count) = server(vec![401], Duration::ZERO).await;
    let (stopped, stopped_count) = server(vec![401], Duration::ZERO).await;
    let (disabled, disabled_count) = server(vec![401], Duration::ZERO).await;

    let (running, _) = client(&format!("{on}/relay.php"), "t", dir.path());
    let (halted, _) = client(&format!("{stopped}/relay.php"), "t", dir.path());
    let (off, off_settings) = client(&format!("{disabled}/relay.php"), "t", dir.path());
    off_settings.set("RelayEnabled", "false");
    let (no_url, _) = client("", "t", dir.path());
    let mut no_url_lines = no_url.subscribe();

    running.start();
    halted.start();
    halted.stop();
    off.start();
    no_url.start();

    tokio::time::sleep(Duration::from_millis(6500)).await;
    assert_eq!(
        on_count.load(Ordering::SeqCst),
        1,
        "one poll after five seconds, the next in 15 minutes"
    );
    assert_eq!(stopped_count.load(Ordering::SeqCst), 0);
    assert_eq!(disabled_count.load(Ordering::SeqCst), 0);
    assert!(lines(&mut no_url_lines).is_empty());
    running.stop();
}

/// A server answering by request path: `answer(path)` gives the status and body.
async fn routed(answer: fn(&str) -> (u16, String)) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            seen.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => request.extend_from_slice(&buffer[..read]),
                    }
                }
                let line = String::from_utf8_lossy(&request).into_owned();
                let path = line.split(' ').nth(1).unwrap_or_default().to_string();
                let (status, body) = answer(&path);
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            });
        }
    });
    (address, count)
}

#[tokio::test]
async fn github_refusals_say_why_and_a_relay_s_say_the_status() {
    let dir = tempfile::tempdir().unwrap();
    for (status, github, summary) in [
        (
            404,
            true,
            "no such repository or branch, or this token cannot see it",
        ),
        (403, true, "refused by GitHub, usually the rate limit"),
        // `reply->errorString()` (RelayClient.cpp): Qt names the URL and
        // the reason the server sent ("X" here).
        (
            404,
            false,
            "could not read the manifest (Error transferring {address}/relay.php?action=manifest - server replied: X)",
        ),
        (
            403,
            false,
            "could not read the manifest (Error transferring {address}/relay.php?action=manifest - server replied: X)",
        ),
    ] {
        let (address, _) = server(vec![status], Duration::ZERO).await;
        let (relay, settings) = if github {
            let (relay, settings) = client("github:mock/templates", "t", dir.path());
            settings.set("RelayGitHubApi", &address);
            (relay, settings)
        } else {
            client(&format!("{address}/relay.php"), "t", dir.path())
        };
        let _ = settings;
        let summary = summary.replace("{address}", &address);
        assert_eq!(relay.check_now().await.as_deref(), Some(summary.as_str()));
    }
}

/// Two retries, two then four seconds apart, then the refusal.
#[tokio::test]
async fn a_server_that_keeps_failing_gets_two_retries() {
    let dir = tempfile::tempdir().unwrap();
    let (address, count) = server(vec![503], Duration::ZERO).await;
    let (relay, _) = client(&format!("{address}/relay.php"), "t", dir.path());
    let mut rx = relay.subscribe();
    let summary = relay.check_now().await.unwrap();
    assert!(
        summary.starts_with("could not read the manifest"),
        "{summary}"
    );
    assert_eq!(count.load(Ordering::SeqCst), 3);
    let said = lines(&mut rx);
    let waits: Vec<&String> = said.iter().filter(|l| l.contains("trying again")).collect();
    assert_eq!(
        waits,
        [
            "Relay: no answer, trying again in 2s",
            "Relay: no answer, trying again in 4s"
        ]
    );
}

#[tokio::test]
async fn listing_packs_needs_an_address_and_a_token() {
    let dir = tempfile::tempdir().unwrap();
    for (url, token) in [("", "t"), ("http://127.0.0.1:9/r.php", "")] {
        let (relay, _) = client(url, token, dir.path());
        assert_eq!(
            relay.list_packs().await.err().as_deref(),
            Some("no address or no token")
        );
    }
}

/// A manifest whose only offered files are unusable entries, and a pack
/// this machine does not follow, leaves nothing to fetch.
#[tokio::test]
async fn unusable_entries_and_unfollowed_packs_leave_nothing_to_fetch() {
    let dir = tempfile::tempdir().unwrap();
    let (address, _) = routed(|_| {
        (
            200,
            r#"{"packs":[{"name":"A","files":[{"path":"","sha1":"ab"},{"path":"a.html","sha1":""}]},
                {"name":"B","files":[{"path":"b.html","sha1":"cd"}]},
                {"name":"C","files":[{"path":"c.html","sha1":"ef"}]}]}"#
                .to_string(),
        )
    })
    .await;
    let (relay, settings) = client(&format!("{address}/relay.php"), "t", dir.path());
    settings.set("RelayPacks", "A");
    settings.set("RelayPacksLocal", "true");
    assert_eq!(
        relay.check_now().await.as_deref(),
        Some("already up to date (2 pack(s) not followed)")
    );
    assert!(relay.last_check_ok(), "up to date is a success");
}

/// GitHub: assignments.json is read from its blob; an unreadable or
/// non-object one is said and the local pack list is used.
#[tokio::test]
async fn github_assignments_that_cannot_be_used_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    for (answer, line) in [
        (
            (|path: &str| {
                if path.contains("/git/trees/") {
                    (
                        200,
                        r#"{"tree":[{"type":"blob","path":"ASSIGNMENTS.json","sha":"s1"}]}"#.into(),
                    )
                } else {
                    (200, "[1]".to_string())
                }
            }) as fn(&str) -> (u16, String),
            "  assignments.json is not a JSON object; using the local pack list",
        ),
        (
            |path: &str| {
                if path.contains("/git/trees/") {
                    (
                        200,
                        r#"{"tree":[{"type":"blob","path":"assignments.json","sha":"s1"}]}"#.into(),
                    )
                } else {
                    (500, String::new())
                }
            },
            "  could not read assignments.json; using the local pack list",
        ),
    ] {
        let (address, _) = routed(answer).await;
        let (relay, settings) = client("github:mock/templates", "t", dir.path());
        settings.set("RelayGitHubApi", &address);
        let mut rx = relay.subscribe();
        relay.check_now().await;
        let said = lines(&mut rx);
        assert!(said.iter().any(|l| l == line), "{said:?}");
    }
    // A tree entry that is not a blob, or another file, is not read.
    let (address, count) = routed(|path| {
        if path.contains("/git/trees/") {
            (
                200,
                r#"{"tree":[{"type":"tree","path":"assignments.json","sha":"s1"},
                    {"type":"blob","path":"other.json","sha":"s2"}]}"#
                    .into(),
            )
        } else {
            (500, String::new())
        }
    })
    .await;
    let (relay, settings) = client("github:mock/templates", "t", dir.path());
    settings.set("RelayGitHubApi", &address);
    relay.check_now().await;
    assert_eq!(
        count.load(Ordering::SeqCst),
        1,
        "only the tree was asked for"
    );
}

/// GitHub: an assignments.json object is what the listing assigns.
#[tokio::test]
async fn github_assignments_are_used_when_they_are_an_object() {
    let dir = tempfile::tempdir().unwrap();
    let (address, _) = routed(|path| {
        if path.contains("/git/trees/") {
            (
                200,
                r#"{"tree":[{"type":"blob","path":"assignments.json","sha":"s1"},
                    {"type":"blob","path":"SEVILLE/a.html","sha":"s2"},
                    {"type":"blob","path":"MARSEILLE/b.html","sha":"s3"}]}"#
                    .into(),
            )
        } else {
            (200, r#"{"*":["SEVILLE"]}"#.to_string())
        }
    })
    .await;
    let (relay, settings) = client("github:mock/templates", "t", dir.path());
    settings.set("RelayGitHubApi", &address);
    let listed = relay.list_packs().await.expect("listed");
    assert_eq!(listed.assigned_here, ["SEVILLE"]);
}
