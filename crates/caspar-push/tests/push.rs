//! tools/test-push.cpp: a push, from the tool to a client, driven through the
//! same calls the buttons make. Plus the same conversation with a relay and a
//! repository, which the original exercised only by hand.
//!
//! The receiving end is a local server that behaves as the client's template
//! endpoint does (SheetCacheServer + TemplateInstaller): a token, a manifest
//! with a sha1 per file, and a PUT that checks X-Content-Sha1 before it writes.

mod common;

use caspar_push::http::Network;
use caspar_push::job::sha1_hex;
use caspar_push::settings::{Saved, Store, TargetRow};
use caspar_push::window::PushWindow;
use common::{percent_decode, query, write_file, Handler, Seen, Server, TempDir};

type RelayFiles = Arc<Mutex<Vec<(String, Vec<u8>)>>>;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TOKEN: &str = "the-client-push-token";

#[derive(Default, Clone)]
struct MemoryStore(Arc<Mutex<Saved>>);

impl Store for MemoryStore {
    fn load(&self) -> Saved {
        self.0.lock().unwrap().clone()
    }
    fn save(&self, saved: &Saved) {
        *self.0.lock().unwrap() = saved.clone();
    }
}

fn read(path: &std::path::Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

/// "pack/path=state", sorted, as the original's statesFrom.
fn states(window: &PushWindow) -> Vec<String> {
    let mut rows: Vec<String> = window
        .results
        .iter()
        .map(|job| format!("{}/{}={}", job.pack, job.relative_path, job.state_text()))
        .collect();
    rows.sort();
    rows
}

fn wait(window: &mut PushWindow) {
    window.wait_idle(Duration::from_secs(15));
}

/// The client's template endpoint, over a folder.
fn client(root: std::path::PathBuf) -> Arc<Handler> {
    Arc::new(move |request: &Seen| {
        if request.header("X-Template-Token") != TOKEN {
            return (
                401,
                r#"{"error":"Missing or wrong X-Template-Token"}"#.to_string(),
            );
        }
        let path = request.target.split('?').next().unwrap_or("");
        let remainder = path.strip_prefix("/templates/").unwrap_or("");
        if remainder == "info" {
            return (
                200,
                r#"{"host":"STUDIO","os":"Linux","packs":1,"templatesRoot":"/srv/t"}"#.to_string(),
            );
        }
        let (pack, relative) = match remainder.split_once('/') {
            Some((pack, relative)) => (percent_decode(pack), percent_decode(relative)),
            None => (percent_decode(remainder), String::new()),
        };
        if relative.is_empty() {
            let dir = root.join(&pack);
            if !dir.is_dir() {
                return (404, format!(r#"{{"name":"{pack}"}}"#));
            }
            let mut files = Vec::new();
            fn walk(dir: &std::path::Path, prefix: &str, out: &mut Vec<String>) {
                for entry in std::fs::read_dir(dir).unwrap().flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let rel = if prefix.is_empty() {
                        name
                    } else {
                        format!("{prefix}/{name}")
                    };
                    if entry.path().is_dir() {
                        walk(&entry.path(), &rel, out);
                    } else {
                        let sha = sha1_hex(&std::fs::read(entry.path()).unwrap());
                        out.push(format!(r#"{{"path":"{rel}","sha1":"{sha}"}}"#));
                    }
                }
            }
            walk(&dir, "", &mut files);
            return (
                200,
                format!(r#"{{"name":"{pack}","files":[{}]}}"#, files.join(",")),
            );
        }
        if request.method != "PUT" {
            return (405, r#"{"error":"Method not allowed"}"#.to_string());
        }
        let expected = request.header("X-Content-Sha1");
        if !expected.is_empty() && !expected.eq_ignore_ascii_case(&sha1_hex(&request.body)) {
            return (422, r#"{"error":"digest mismatch"}"#.to_string());
        }
        write_file(&root.join(&pack).join(&relative), &request.body);
        (200, r#"{"ok":true}"#.to_string())
    })
}

fn window_for(store: &MemoryStore) -> PushWindow {
    let mut window = PushWindow::new(Box::new(store.clone()), Arc::new(Network::new()));
    window.retry_unit = Duration::from_millis(20);
    window
}

#[test]
fn a_push_to_a_client() {
    let sandbox = TempDir::new("client");
    let client_templates = sandbox.join("client");
    std::fs::create_dir_all(&client_templates).unwrap();
    let server = Server::start(client(client_templates.clone()));
    assert!(
        std::net::TcpStream::connect(("127.0.0.1", server.port)).is_ok(),
        "a client is listening to be pushed to"
    );

    // ---- what the dev machine holds ----
    let dev = sandbox.join("dev");
    write_file(&dev.join("SEVILLE/calendar.html"), b"<h1>one</h1>");
    write_file(&dev.join("SEVILLE/css/site.css"), b"body{}");
    // Never sent, and refused if it were. This is the operator's own file.
    write_file(&dev.join("SEVILLE/project.js"), b"var apiKey='secret';");

    let store = MemoryStore::default();
    let mut window = window_for(&store);

    // ---- fill it in the way an operator would ----
    window.source = dev.to_string_lossy().into_owned();
    window.refresh_packs();

    assert_eq!(
        window.packs.len(),
        1,
        "the pack was discovered in the folder"
    );
    window.packs[0].ticked = true;

    assert!(
        !window.targets.is_empty(),
        "a fresh window offers one client row"
    );
    window.targets[0] = TargetRow {
        send: true,
        name: "Test client".into(),
        address: format!("127.0.0.1:{}", server.port),
        token: TOKEN.into(),
    };

    // Compare
    window.start_compare();
    wait(&mut window);

    let first = states(&window);
    assert!(
        first.contains(&"SEVILLE/calendar.html=new".to_string()),
        "a file the client does not have is new: {first:?}"
    );
    assert!(
        first.contains(&"SEVILLE/css/site.css=new".to_string()),
        "and so is a nested one"
    );
    assert!(
        first.iter().all(|row| !row.contains("project.js")),
        "project.js is never even offered"
    );

    // Push
    window.start_push();
    wait(&mut window);

    assert_eq!(
        read(&client_templates.join("SEVILLE/calendar.html")),
        b"<h1>one</h1>",
        "the file arrived on the client with the right bytes"
    );
    assert_eq!(
        read(&client_templates.join("SEVILLE/css/site.css")),
        b"body{}",
        "so did the nested one"
    );
    assert!(
        !client_templates.join("SEVILLE/project.js").exists(),
        "and the operator's own project.js was not sent"
    );

    let after_push = states(&window);
    assert!(
        after_push.contains(&"SEVILLE/calendar.html=sent".to_string()),
        "the row says it was sent"
    );
    assert!(
        window.rows.iter().all(|row| !row.send),
        "and a sent row unticks itself"
    );

    // Compare again
    window.start_compare();
    wait(&mut window);

    let second = states(&window);
    assert!(
        second.contains(&"SEVILLE/calendar.html=unchanged".to_string()),
        "a file that matches is listed as unchanged rather than resent"
    );
    assert!(
        second.contains(&"SEVILLE/css/site.css=unchanged".to_string()),
        "and so is the nested one"
    );

    // After an edit on the dev machine
    write_file(&dev.join("SEVILLE/calendar.html"), b"<h1>two</h1>");
    window.start_compare();
    wait(&mut window);

    let third = states(&window);
    assert!(
        third.contains(&"SEVILLE/calendar.html=changed".to_string()),
        "an edited file is listed as changed"
    );
    assert!(
        third.contains(&"SEVILLE/css/site.css=unchanged".to_string()),
        "and the one beside it is not"
    );

    window.start_push();
    wait(&mut window);
    assert_eq!(
        read(&client_templates.join("SEVILLE/calendar.html")),
        b"<h1>two</h1>",
        "and pushing it replaces the old bytes"
    );

    // With the wrong token
    window.targets[0].token = "not-the-token".into();
    window.start_compare();
    wait(&mut window);
    assert!(
        window.rows.is_empty(),
        "a refused compare lists nothing rather than guessing"
    );
    assert!(
        window.log_text().contains("wrong or missing token"),
        "and says why: {}",
        window.log_text()
    );
    assert_eq!(
        read(&client_templates.join("SEVILLE/calendar.html")),
        b"<h1>two</h1>",
        "and the client keeps what it already had"
    );

    // Every upload carried the digest of what was read off disk.
    for request in server.requests().iter().filter(|r| r.method == "PUT") {
        assert_eq!(request.header("X-Content-Sha1"), sha1_hex(&request.body));
        assert_eq!(request.header("Content-Type"), "application/octet-stream");
    }

    // The settings were saved by Compare, as the original's saveSettings.
    let saved = store.load();
    assert_eq!(saved.source, dev.to_string_lossy());
    assert_eq!(
        saved.targets[0].address,
        format!("127.0.0.1:{}", server.port)
    );
}

// difference: push/identify-answers
#[test]
fn identify_names_the_client_and_its_folder() {
    let sandbox = TempDir::new("identify");
    let server = Server::start(client(sandbox.join("client")));
    let mut window = window_for(&MemoryStore::default());
    window.targets[0] = TargetRow {
        send: true,
        name: "".into(),
        address: format!("127.0.0.1:{}", server.port),
        token: TOKEN.into(),
    };

    window.identify_targets();
    let start = std::time::Instant::now();
    while window.log.len() < 2 && start.elapsed() < Duration::from_secs(10) {
        window.pump();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        window.log_text(),
        format!("Asking 1 client(s) who they are\n  http://127.0.0.1:{} \u{2192} STUDIO on Linux, 1 pack(s) in /srv/t", server.port)
    );
}

#[test]
fn nothing_ticked_says_so() {
    let mut window = window_for(&MemoryStore::default());
    window.start_push();
    assert_eq!(
        window.log_text(),
        "Nothing to push: press Compare first, so what would change can be seen before it does."
    );

    window.targets[0].send = false;
    window.start_compare();
    assert!(window.log_text().ends_with("No clients ticked."));
}

/// A relay that holds one pack, takes uploads by POST, and can remove.
fn relay(files: RelayFiles, fail_first: Arc<Mutex<u32>>) -> Arc<Handler> {
    Arc::new(move |request: &Seen| {
        if request.header("X-Relay-Token") != "upload" {
            return (401, r#"{"error":"bad token"}"#.to_string());
        }
        let q = query(&request.target);
        match q.get("action").map(String::as_str) {
            Some("manifest") => {
                let list: Vec<String> = files
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|(path, body)| {
                        format!(r#"{{"path":"{path}","sha1":"{}"}}"#, sha1_hex(body))
                    })
                    .collect();
                (200, format!(r#"{{"files":[{}]}}"#, list.join(",")))
            }
            Some("upload") => {
                let mut left = fail_first.lock().unwrap();
                if *left > 0 {
                    *left -= 1;
                    return (503, r#"{"error":"busy"}"#.to_string());
                }
                let path = q["path"].clone();
                let mut files = files.lock().unwrap();
                files.retain(|(p, _)| *p != path);
                files.push((path, request.body.clone()));
                (200, r#"{"ok":true}"#.to_string())
            }
            Some("remove") => {
                let path = q["path"].clone();
                files.lock().unwrap().retain(|(p, _)| *p != path);
                (200, r#"{"ok":true}"#.to_string())
            }
            _ => (400, r#"{"error":"unknown action"}"#.to_string()),
        }
    })
}

#[test]
fn a_relay_retries_a_busy_moment_and_clears_what_only_it_has() {
    let sandbox = TempDir::new("relay");
    let dev = sandbox.join("dev");
    write_file(&dev.join("SEVILLE/index.html"), b"<p>new</p>");

    let files = Arc::new(Mutex::new(vec![(
        "old.html".to_string(),
        b"<p>old</p>".to_vec(),
    )]));
    let fail_first = Arc::new(Mutex::new(1));
    let server = Server::start(relay(files.clone(), fail_first));

    let mut window = window_for(&MemoryStore::default());
    window.source = dev.to_string_lossy().into_owned();
    window.refresh_packs();
    window.packs[0].ticked = true;
    window.targets[0] = TargetRow {
        send: true,
        name: "".into(),
        address: format!("http://127.0.0.1:{}/relay.php", server.port),
        token: "upload".into(),
    };

    window.start_compare();
    wait(&mut window);
    assert_eq!(
        states(&window),
        vec!["SEVILLE/index.html=new", "SEVILLE/old.html=only there"]
    );
    assert!(window.has_extras && window.can_clear(), "Clear is offered");
    assert!(
        window.log_text().ends_with(
            "2 file(s) listed, 1 ticked to send, 0 already current.\n\
         1 file(s) exist only at the far end \u{2014} renamed or dropped from the pack. \
         Nothing deletes them by itself; tick them and press Clear to take them off a relay."
        ),
        "{}",
        window.log_text()
    );

    // The extra is not ticked by Compare, and Push never sends it even when ticked.
    window.tick_all();
    window.start_push();
    wait(&mut window);
    let log = window.log_text();
    assert!(log.contains("Pushing 1 file(s)"), "{log}");
    assert!(
        log.contains("HTTP 503, trying again in 0s (1 of 2)"),
        "a busy relay is tried again: {log}"
    );
    assert!(log.contains("Done. 1 sent, 0 failed."), "{log}");
    assert!(
        server
            .requests()
            .iter()
            .any(|r| r.method == "POST" && r.target.contains("action=upload")),
        "uploads are POSTs to a relay"
    );

    // Clear asks first, and No leaves it alone.
    window.remove_extras();
    let question = window
        .removal_question
        .clone()
        .expect("Clear asks before it destroys anything");
    assert!(question.text.starts_with("Take 1 file(s) off the relay?"));
    window.answer_removal(false);
    assert!(window.log_text().ends_with("Left alone."));

    window.remove_extras();
    window.answer_removal(true);
    wait(&mut window);
    assert!(
        window.log_text().ends_with("Done. 1 cleared, 0 failed."),
        "{}",
        window.log_text()
    );
    assert!(!window.has_extras, "nothing is left to clear");
    assert!(
        files.lock().unwrap().iter().all(|(p, _)| p != "old.html"),
        "the relay no longer has it"
    );
    assert_eq!(
        states(&window),
        vec!["SEVILLE/index.html=sent", "SEVILLE/old.html=removed"]
    );
}

#[test]
fn a_refusal_is_not_retried() {
    let sandbox = TempDir::new("refusal");
    let dev = sandbox.join("dev");
    write_file(&dev.join("P/a.html"), b"a");
    let server = Server::start(Arc::new(|request: &Seen| {
        if request.method == "GET" {
            (200, r#"{"files":[]}"#.to_string())
        } else {
            (413, String::new())
        }
    }));

    let mut window = window_for(&MemoryStore::default());
    window.source = dev.to_string_lossy().into_owned();
    window.refresh_packs();
    window.packs[0].ticked = true;
    window.targets[0].address = format!("127.0.0.1:{}", server.port);

    window.start_compare();
    wait(&mut window);
    window.start_push();
    wait(&mut window);

    let log = window.log_text();
    assert!(
        log.contains(
            "  refused Gallery / a.html \u{2014} the far end would not take a file this size"
        ),
        "{log}"
    );
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|r| r.method == "PUT")
            .count(),
        1,
        "one attempt only"
    );
    assert_eq!(states(&window), vec!["P/a.html=failed"]);
}

/// Answers every request with the same reply.
struct Always(caspar_push::http::Reply);

impl caspar_push::http::Http for Always {
    fn send(&self, request: caspar_push::http::Request) -> caspar_push::http::Reply {
        let mut reply = self.0.clone();
        reply.url = request.url;
        reply
    }
}

fn answering(status: u16, reason: &str, body: &str) -> PushWindow {
    let reply = caspar_push::http::Reply {
        status,
        reason: reason.into(),
        body: body.as_bytes().to_vec(),
        transport_error: None,
        url: String::new(),
    };
    let mut window = PushWindow::new(Box::new(MemoryStore::default()), Arc::new(Always(reply)));
    window.retry_unit = Duration::from_millis(1);
    window
}

/// One file only the far end has, ticked, at `address`.
fn an_extra_at(window: &mut PushWindow, address: &str) {
    use caspar_push::job::{PushJob, State};
    use caspar_push::target::PushTarget;
    let mut job = PushJob::new(PushTarget::from_address(address), "P", "old.html");
    job.state = State::Extra;
    job.remote_id = "f00".into();
    window.results.push(job);
    window.rows.push(caspar_push::window::FileRow {
        send: true,
        dimmed: false,
        state_colour: None,
    });
}

// difference: push/clear-s-confirmation-says-relay-even
#[test]
fn clearing_from_a_repository_still_says_relay() {
    let mut window = answering(200, "OK", "{}");
    an_extra_at(&mut window, "github:acme/templates");
    window.remove_extras();
    let question = window.removal_question.clone().expect("Clear asks first");
    assert_eq!(question.title, "Clear from the relay");
    assert!(question.text.starts_with("Take 1 file(s) off the relay?"));
}

// difference: push/removal-failures-quote-relay-s-error
#[test]
fn a_failed_removal_quotes_the_relays_error_never_githubs_message() {
    let mut window = answering(
        422,
        "Unprocessable Entity",
        r#"{"message":"sha wasn't supplied"}"#,
    );
    an_extra_at(&mut window, "github:acme/templates");
    window.remove_extras();
    window.answer_removal(true);
    wait(&mut window);
    let log = window.log_text();
    assert!(
        log.contains(
            "  could not clear old.html \u{2014} Error transferring https://api.github.com/"
        ),
        "{log}"
    );
    assert!(!log.contains("sha wasn't supplied"), "{log}");

    let mut window = answering(409, "Conflict", r#"{"error":"locked","message":"no"}"#);
    an_extra_at(&mut window, "https://r.example/relay.php");
    window.remove_extras();
    window.answer_removal(true);
    wait(&mut window);
    assert!(
        window
            .log_text()
            .contains("  could not clear old.html \u{2014} locked"),
        "{}",
        window.log_text()
    );
}

// difference: push/no-n-re-substitution-log-lines
// difference: push/retry-counts-persist-row-file-used
#[test]
fn a_busy_far_end_is_retried_with_the_name_as_written_and_only_once_per_row() {
    let sandbox = TempDir::new("percent");
    let dev = sandbox.join("dev");
    write_file(&dev.join("P/50%4.html"), b"a");
    let server = Server::start(Arc::new(|request: &Seen| {
        if request.method == "GET" {
            (200, r#"{"files":[]}"#.to_string())
        } else {
            (503, String::new())
        }
    }));
    let puts = || {
        server
            .requests()
            .iter()
            .filter(|r| r.method == "PUT")
            .count()
    };

    let mut window = window_for(&MemoryStore::default());
    window.source = dev.to_string_lossy().into_owned();
    window.refresh_packs();
    window.packs[0].ticked = true;
    window.targets[0].address = format!("127.0.0.1:{}", server.port);
    window.start_compare();
    wait(&mut window);
    window.start_push();
    wait(&mut window);
    let log = window.log_text();
    assert!(
        log.contains("Gallery / 50%4.html \u{2014} HTTP 503, trying again in 0s (1 of 2)"),
        "{log}"
    );
    let first = puts();
    assert_eq!(first, 3, "one try and two retries");
    assert_eq!(states(&window), vec!["P/50%4.html=failed"]);

    // Pressed again without a Compare: the row's retries are used up.
    window.tick_all();
    window.start_push();
    wait(&mut window);
    assert_eq!(puts() - first, 1, "{}", window.log_text());
}

// difference: push/assignments-packs-no-templates-folder
#[test]
fn with_no_templates_folder_assignments_offer_no_local_packs() {
    let mut window = answering(200, "OK", "{}");
    window.source = String::new();
    window.refresh_packs();
    assert!(window
        .pack_problem
        .as_deref()
        .unwrap()
        .starts_with("No templates folder is set"));
    window.targets[0] = TargetRow {
        send: true,
        name: "".into(),
        address: "https://r.example/relay.php".into(),
        token: "t".into(),
    };
    window.show_assignments();
    let (_, packs) = window
        .assignments_request
        .clone()
        .expect("the dialog opens");
    assert!(packs.is_empty(), "{packs:?}");
}

// difference: push/templates-root-refuses-every-pack-templateroot
#[cfg(unix)]
#[test]
fn a_templates_root_of_slash_refuses_every_pack() {
    use caspar_common::template_root::{pack_path, resolve};
    let root = resolve("/");
    assert!(root.usable);
    assert_eq!(pack_path(&root, "tmp"), "");
    assert_eq!(pack_path(&root, "SEVILLE"), "");
}
