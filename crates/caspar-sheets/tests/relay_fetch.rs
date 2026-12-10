//! Added by mutation testing (item 365): what a poll fetches, how it counts
//! and says it, which tree entries it leaves alone, the check-in body, and
//! Test Connection, against a scripted server on 127.0.0.1.

use caspar_sheets::relay::RelayClient;
use caspar_sheets::{InstallerPacks, MemorySettings, Settings, TemplatePacks};
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::broadcast;

type Answer = Arc<dyn Fn(&str) -> (u16, Vec<u8>) + Send + Sync>;

/// Every request the server saw: its path and query, and its body.
type Seen = Arc<Mutex<Vec<(String, String)>>>;

async fn serve(answer: Answer) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/relay.php", listener.local_addr().unwrap());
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
                let head = String::from_utf8_lossy(&request[..head_end]).to_ascii_lowercase();
                let length = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                while request.len() < head_end + length {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => break,
                        Ok(read) => request.extend_from_slice(&buffer[..read]),
                    }
                }
                let line = String::from_utf8_lossy(&request).into_owned();
                let path = line.split(' ').nth(1).unwrap_or_default().to_string();
                let body = String::from_utf8_lossy(&request[head_end..]).into_owned();
                log.lock().unwrap().push((path.clone(), body));
                let (status, body) = answer(&path);
                let mut reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                reply.extend_from_slice(&body);
                let _ = socket.write_all(&reply).await;
            });
        }
    });
    (address, seen)
}

fn client(url: &str, templates: &std::path::Path) -> (RelayClient, Arc<MemorySettings>) {
    let settings = Arc::new(MemorySettings::new());
    settings.set("TemplatePushPath", templates.to_str().unwrap());
    settings.set("RelayEnabled", "true");
    settings.set("RelayUrl", url);
    settings.set("RelayToken", "a-download-token-long-enough");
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

fn sha1_hex(bytes: &[u8]) -> String {
    hex::encode(Sha1::digest(bytes))
}

/// A relay manifest of one pack, SEVILLE, with these (path, sha1) files.
fn manifest(files: &[(&str, String)]) -> Vec<u8> {
    let files: Vec<String> = files
        .iter()
        .map(|(p, s)| format!(r#"{{"path":"{p}","sha1":"{s}","bytes":1}}"#))
        .collect();
    format!(
        r#"{{"relay":"Test","packs":[{{"name":"SEVILLE","version":"v1","files":[{}]}}]}}"#,
        files.join(",")
    )
    .into_bytes()
}

/// A relay serving `manifest` and the files in `files` by path; any other
/// file answers `other`.
fn relay(manifest: Vec<u8>, files: Vec<(&'static str, Vec<u8>)>, other: u16) -> Answer {
    Arc::new(move |path: &str| {
        if path.contains("action=manifest") {
            return (200, manifest.clone());
        }
        if path.contains("action=checkin") {
            return (200, b"{}".to_vec());
        }
        for (name, body) in &files {
            if path.ends_with(&format!("&path={name}")) {
                return (200, body.clone());
            }
        }
        (other, Vec::new())
    })
}

fn fetches(seen: &Seen) -> Vec<String> {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|(p, _)| p.contains("action=fetch"))
        .map(|(p, _)| p.clone())
        .collect()
}

#[tokio::test]
async fn a_poll_counts_installed_deferred_and_failed_files() {
    let dir = tempfile::tempdir().unwrap();
    let files = vec![
        ("a.html", b"A".to_vec()),
        ("b.html", b"B".to_vec()),
        ("c.html", b"C".to_vec()),
    ];
    let listed: Vec<(&str, String)> = files.iter().map(|(p, b)| (*p, sha1_hex(b))).collect();
    let (address, seen) = serve(relay(manifest(&listed), files.clone(), 404)).await;
    let (relay_client, settings) = client(&address, dir.path());
    settings.set("RelayFilesPerPoll", "1");
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "1 file(s) installed, 2 still to come - press Check now for the rest"
    );
    assert_eq!(fetches(&seen).len(), 1);

    settings.set("RelayFilesPerPoll", "");
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "2 file(s) installed"
    );
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "already up to date"
    );

    // The check-in names the pack and what the poll did.
    let check_ins: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|(p, _)| p.contains("action=checkin"))
        .map(|(_, b)| b.clone())
        .collect();
    assert!(!check_ins.is_empty());
    assert!(
        check_ins[0].contains(r#""failed":0"#) && check_ins[0].contains(r#""installed":1"#),
        "{}",
        check_ins[0]
    );
}

#[tokio::test]
async fn refused_wrong_and_unwritable_files_are_failures() {
    let dir = tempfile::tempdir().unwrap();
    // 401: the token, said as such.
    let (address, _) = serve(relay(manifest(&[("a.html", sha1_hex(b"A"))]), vec![], 401)).await;
    let (relay_client, _) = client(&address, dir.path());
    let mut rx = relay_client.subscribe();
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "0 installed, 1 failed"
    );
    assert!(lines(&mut rx).contains(&"  SEVILLE / a.html failed: wrong or missing token".into()));

    // Bytes that are not the listed ones.
    let (address, _) = serve(relay(
        manifest(&[("a.html", sha1_hex(b"A"))]),
        vec![("a.html", b"not A".to_vec())],
        404,
    ))
    .await;
    let (relay_client, _) = client(&address, dir.path());
    let mut rx = relay_client.subscribe();
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "0 installed, 1 failed"
    );
    assert!(lines(&mut rx).contains(
        &"  SEVILLE / a.html refused: the bytes do not match the digest it was listed with".into()
    ));

    // A file where the pack needs a folder cannot be installed.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("SEVILLE")).unwrap();
    std::fs::write(dir.path().join("SEVILLE/sub"), b"a file").unwrap();
    let (address, _) = serve(relay(
        manifest(&[("sub/x.html", sha1_hex(b"X"))]),
        vec![("sub/x.html", b"X".to_vec())],
        404,
    ))
    .await;
    let (relay_client, _) = client(&address, dir.path());
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "0 installed, 1 failed"
    );
}

#[tokio::test]
async fn a_file_that_does_not_answer_is_tried_twice_more() {
    let dir = tempfile::tempdir().unwrap();
    let (address, seen) = serve(relay(manifest(&[("a.html", sha1_hex(b"A"))]), vec![], 503)).await;
    let (relay_client, _) = client(&address, dir.path());
    let mut rx = relay_client.subscribe();
    let started = std::time::Instant::now();
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "0 installed, 1 failed"
    );
    assert!(started.elapsed() >= std::time::Duration::from_secs(6));
    assert_eq!(fetches(&seen).len(), 3);
    let said = lines(&mut rx);
    assert!(
        said.contains(&"  SEVILLE / a.html no answer, trying again in 2s".into()),
        "{said:?}"
    );
    assert!(
        said.contains(&"  SEVILLE / a.html no answer, trying again in 4s".into()),
        "{said:?}"
    );
}

#[tokio::test]
async fn as_many_files_as_may_be_offered_are_taken() {
    let dir = tempfile::tempdir().unwrap();
    let many: Vec<(String, String)> = (0..caspar_sheets::relay::MAXIMUM_FILES_OFFERED)
        .map(|i| (format!("f{i}.html"), sha1_hex(format!("{i}").as_bytes())))
        .collect();
    let listed: Vec<(&str, String)> = many.iter().map(|(p, s)| (p.as_str(), s.clone())).collect();
    let (address, _) = serve(relay(manifest(&listed), vec![], 404)).await;
    let (relay_client, settings) = client(&address, dir.path());
    settings.set("RelayFilesPerPoll", "1");
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "0 installed, 1 failed",
        "taken, one now"
    );
}

/// A GitHub tree: protected files and entries without a hash are not
/// fetched, and named packs the repository lacks are counted.
#[tokio::test]
async fn github_entries_that_are_never_fetched() {
    let dir = tempfile::tempdir().unwrap();
    let (address, seen) = serve(Arc::new(|path: &str| {
        if path.contains("/git/trees/") {
            (
                200,
                br#"{"tree":[{"type":"blob","path":"SEVILLE/project.js","sha":"s1"},
                    {"type":"blob","path":"SEVILLE/a.html","sha":""}]}"#
                    .to_vec(),
            )
        } else {
            (404, Vec::new())
        }
    }))
    .await;
    let (relay_client, settings) = client("github:mock/templates", dir.path());
    settings.set("RelayGitHubApi", address.trim_end_matches("/relay.php"));
    settings.set("RelayPacks", "SEVILLE,MADRID");
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "already up to date (1 named pack(s) not in the repository)"
    );
    settings.set("RelayPacks", "");
    assert_eq!(
        relay_client.check_now().await.unwrap(),
        "already up to date"
    );
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|(p, _)| p.contains("/git/trees/")),
        "nothing but the tree was asked for"
    );
}

#[test]
fn the_check_in_body_names_a_version_only_when_known() {
    let dir = tempfile::tempdir().unwrap();
    let (relay_client, _) = client("http://127.0.0.1:1/relay.php", dir.path());
    let versions = BTreeMap::from([("SEVILLE".to_string(), "v1".to_string())]);
    let body = relay_client.check_in_body(&versions, &BTreeSet::new(), "ok", 0, 0);
    assert!(!body.contains("version") && !body.contains("build"));
    relay_client.set_client_version("2.3.1", "322");
    let body = relay_client.check_in_body(&versions, &BTreeSet::new(), "ok", 0, 0);
    use caspar_common::qt_json::JsonValue;
    assert_eq!(body.get("version").str(), "2.3.1");
    assert_eq!(body.get("build").str(), "322");
}

fn answering(status: u16, body: &'static str) -> Answer {
    Arc::new(move |_: &str| (status, body.as_bytes().to_vec()))
}

#[tokio::test]
async fn test_connection_says_what_answered() {
    let dir = tempfile::tempdir().unwrap();
    let (relay_client, settings) = client("", dir.path());
    assert_eq!(relay_client.ping().await, "No address or no token.");
    settings.set("RelayUrl", "http://127.0.0.1:1/relay.php");
    settings.set("RelayToken", "");
    assert_eq!(relay_client.ping().await, "No address or no token.");

    for (status, body, github, line) in [
        (
            200,
            r#"{"relay":"Venue","packs":3}"#,
            false,
            "Relay: reached \"Venue\", 3 pack(s) available.",
        ),
        (401, "", false, "Source: the token was refused"),
        (
            403,
            "",
            false,
            "Source: refused, which on GitHub usually means the rate limit",
        ),
        (
            200,
            r#"{"full_name":"mock/templates","default_branch":"main","private":true}"#,
            true,
            "GitHub: reached mock/templates, default branch main, private.",
        ),
        (
            200,
            r#"{"full_name":"mock/templates","default_branch":"main"}"#,
            true,
            "GitHub: reached mock/templates, default branch main, PUBLIC \u{2014} templates here are visible to anyone.",
        ),
        (
            404,
            "",
            true,
            "Source: no such repository, or this token cannot see it",
        ),
    ] {
        let (address, _) = serve(answering(status, body)).await;
        let (relay_client, settings) = if github {
            let (c, s) = client("github:mock/templates", dir.path());
            s.set("RelayGitHubApi", address.trim_end_matches("/relay.php"));
            (c, s)
        } else {
            client(&address, dir.path())
        };
        let _ = settings;
        assert_eq!(relay_client.ping().await, line);
    }
    // A relay's 404 is not GitHub's.
    let (address, _) = serve(answering(404, "")).await;
    let (relay_client, _) = client(&address, dir.path());
    let line = relay_client.ping().await;
    assert!(
        line.starts_with("Source: ") && !line.contains("repository"),
        "{line}"
    );
}

#[tokio::test]
async fn test_check_in_says_whether_it_is_a_relay_with_a_download_token() {
    let dir = tempfile::tempdir().unwrap();
    let (relay_client, _) = client("github:mock/templates", dir.path());
    assert_eq!(
        relay_client.ping_check_in().await,
        (
            "Templates come from GitHub, which has no check-in. Set a check-in address to report to a relay instead.".into(),
            false
        )
    );

    for (status, body, answer, good) in [
        (
            401,
            "",
            "The relay refused the token. This needs the relay's DOWNLOAD_TOKEN - line 60 of relay.php - not the GitHub one.".to_string(),
            false,
        ),
        (
            500,
            "",
            "Answered 500, which a relay does not do. Is that the address of relay.php?".into(),
            false,
        ),
        (
            200,
            "{}",
            "Something answered, but it is not a relay. Check the address ends in relay.php.".into(),
            false,
        ),
        (
            200,
            r#"{"relay":"Venue","canUpload":true}"#,
            "Reached \"Venue\", but that is the UPLOAD token. A venue should hold the DOWNLOAD_TOKEN - line 60 of relay.php. Swap it before leaving this machine.".into(),
            false,
        ),
    ] {
        let (address, seen) = serve(answering(status, body)).await;
        let (relay_client, _) = client(&address, dir.path());
        assert_eq!(relay_client.ping_check_in().await, (answer, good));
        assert!(seen.lock().unwrap()[0].0.ends_with("?action=ping"));
    }

    let (address, _) = serve(answering(200, r#"{"relay":"Venue"}"#)).await;
    let (relay_client, _) = client(&address, dir.path());
    let (answer, good) = relay_client.ping_check_in().await;
    assert!(good);
    assert!(
        answer.starts_with(
            "Reached \"Venue\". Download token accepted. This machine will report as "
        ),
        "{answer}"
    );

    // Nothing listening.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (relay_client, _) = client(&format!("http://127.0.0.1:{port}/relay.php"), dir.path());
    let (answer, good) = relay_client.ping_check_in().await;
    assert!(!good);
    assert!(answer.starts_with("Could not reach it: "), "{answer}");
}
