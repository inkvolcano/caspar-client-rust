//! AssignmentsDialog's reading and saving against every kind of reply a relay
//! or a repository gives, through a scripted `Http` (no sockets). Added by
//! mutation testing (item 365): the socket tests in assignments.rs only take
//! the happy paths. The wording is the original AssignmentsDialog.cpp's.

use caspar_push::assignments::{load_from_github, load_from_relay, AssignmentsDialog, ANY};
use caspar_push::http::{Http, Reply, Request};
use caspar_push::target::PushTarget;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Answers by the first rule whose text the URL contains; records requests.
struct Scripted {
    rules: Vec<(&'static str, &'static str, u16, &'static str)>,
    seen: Mutex<Vec<Request>>,
}

impl Scripted {
    fn new(rules: Vec<(&'static str, &'static str, u16, &'static str)>) -> Arc<Self> {
        Arc::new(Self {
            rules,
            seen: Mutex::new(Vec::new()),
        })
    }
}

impl Http for Scripted {
    fn send(&self, request: Request) -> Reply {
        let rule = self
            .rules
            .iter()
            .find(|(method, part, _, _)| request.method == *method && request.url.contains(part));
        let reply = match rule {
            Some((_, _, status, body)) => Reply {
                status: *status,
                reason: if *status == 200 { "OK" } else { "Nope" }.to_string(),
                body: body.as_bytes().to_vec(),
                transport_error: None,
                url: request.url.clone(),
            },
            None => Reply {
                transport_error: Some("Connection refused".to_string()),
                url: request.url.clone(),
                ..Default::default()
            },
        };
        self.seen.lock().unwrap().push(request);
        reply
    }
}

fn relay() -> PushTarget {
    PushTarget::from_address("http://relay.test/relay.php")
}

fn github() -> PushTarget {
    PushTarget::from_address("github:acme/templates")
}

fn open(target: PushTarget, http: Arc<Scripted>) -> AssignmentsDialog {
    let mut dialog = AssignmentsDialog::new(target, Vec::new(), http);
    dialog.wait_idle(Duration::from_secs(10));
    dialog
}

#[test]
fn relay_load_failures_name_the_cause() {
    let refused = Scripted::new(vec![("GET", "manifest", 401, "")]);
    assert_eq!(
        load_from_relay(refused.as_ref(), &relay()),
        Err("The relay refused that token.".to_string())
    );
    let broken = Scripted::new(vec![("GET", "manifest", 500, "")]);
    let error = load_from_relay(broken.as_ref(), &relay()).unwrap_err();
    assert!(
        error.starts_with("Could not read the relay: Error transferring "),
        "{error}"
    );
    assert!(error.ends_with("server replied: Nope"), "{error}");

    let mut dialog = open(relay(), refused);
    assert!(!dialog.busy && !dialog.loaded && dialog.status_bad);
    assert_eq!(dialog.status, "The relay refused that token.");
    assert!(!dialog.can_save());
    dialog.save(); // nothing loaded: nothing written
    assert!(!dialog.busy);
}

#[test]
fn relay_packs_and_clients_skip_blanks_and_repeats() {
    let http = Scripted::new(vec![
        (
            "GET",
            "manifest",
            200,
            r#"{"packs":[{"name":"A"},{"name":""},{"name":"A"},{"name":"B"}],"assignments":{"*":["A"]}}"#,
        ),
        (
            "GET",
            "clients",
            200,
            r#"{"clients":[{"host":"X"},{"host":""},{"host":"X"},{"host":"Y"}]}"#,
        ),
    ]);
    let loaded = load_from_relay(http.as_ref(), &relay()).unwrap();
    assert_eq!(loaded.packs, vec!["A", "B"]);
    assert_eq!(loaded.seen_machines, vec!["X", "Y"]);

    // the clients list is optional
    let quiet = Scripted::new(vec![
        (
            "GET",
            "manifest",
            200,
            r#"{"packs":[{"name":"A"}],"assignments":{}}"#,
        ),
        ("GET", "clients", 403, r#"{"clients":[{"host":"X"}]}"#),
    ]);
    let loaded = load_from_relay(quiet.as_ref(), &relay()).unwrap();
    assert!(loaded.seen_machines.is_empty());
    assert!(loaded.assignments.is_empty());
}

#[test]
fn github_load_failures_and_tree_rules() {
    let missing = Scripted::new(vec![("GET", "/git/trees/", 404, "")]);
    assert_eq!(
        load_from_github(missing.as_ref(), &github()),
        Err("No such repository, or that token cannot see it.".to_string())
    );
    let broken = Scripted::new(vec![("GET", "/git/trees/", 502, "")]);
    assert!(load_from_github(broken.as_ref(), &github())
        .unwrap_err()
        .starts_with("Could not read the repository: Error transferring"));
    let big = Scripted::new(vec![(
        "GET",
        "/git/trees/",
        200,
        r#"{"truncated":true,"tree":[]}"#,
    )]);
    assert_eq!(
        load_from_github(big.as_ref(), &github()),
        Err("That repository is too large for one tree listing.".to_string())
    );

    let http = Scripted::new(vec![
        (
            "GET",
            "/git/trees/",
            200,
            r#"{"tree":[
            {"path":"Assignments.JSON","type":"blob","sha":"s1"},
            {"path":"assignments.json","type":"tree","sha":"t"},
            {"path":"P1","type":"tree"},{"path":"P1","type":"tree"},
            {"path":"P2/inner","type":"tree"},{"path":".hidden","type":"tree"},
            {"path":"file.txt","type":"blob"}]}"#,
        ),
        ("GET", "/git/blobs/s1", 200, r#"{"M":["P1"]}"#),
    ]);
    let loaded = load_from_github(http.as_ref(), &github()).unwrap();
    assert_eq!(loaded.github_blob_sha, "s1");
    // a tree named like the file is a pack, not the file
    assert_eq!(loaded.packs, vec!["assignments.json", "P1"]);
    assert_eq!(loaded.assignments.len(), 1);
    let seen = http.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[1].get_header("Accept"),
        Some("application/vnd.github.raw")
    );
    drop(seen);

    // no file yet: nothing more is asked
    let empty = Scripted::new(vec![(
        "GET",
        "/git/trees/",
        200,
        r#"{"tree":[{"path":"P","type":"tree"}]}"#,
    )]);
    let loaded = load_from_github(empty.as_ref(), &github()).unwrap();
    assert!(loaded.github_blob_sha.is_empty() && loaded.assignments.is_empty());
    assert_eq!(empty.seen.lock().unwrap().len(), 1);

    // a blob that cannot be read, or is not an object, starts empty
    for (status, body) in [
        (500, r#"{"M":["P"]}"#),
        (200, r#"["M"]"#),
        (200, "not json"),
    ] {
        let http = Scripted::new(vec![
            (
                "GET",
                "/git/trees/",
                200,
                r#"{"tree":[{"path":"assignments.json","type":"blob","sha":"s"}]}"#,
            ),
            ("GET", "/git/blobs/s", status, body),
        ]);
        let loaded = load_from_github(http.as_ref(), &github()).unwrap();
        assert!(loaded.assignments.is_empty(), "{status} {body}");
    }
}

fn saved_status(
    target: PushTarget,
    rules: Vec<(&'static str, &'static str, u16, &'static str)>,
) -> (String, bool, String) {
    let mut all = vec![
        (
            "GET",
            "manifest",
            200,
            r#"{"packs":[{"name":"A"}],"assignments":{"*":["A"]}}"#,
        ),
        (
            "GET",
            "/git/trees/",
            200,
            r#"{"tree":[{"path":"assignments.json","type":"blob","sha":"old"},{"path":"A","type":"tree"}]}"#,
        ),
        ("GET", "/git/blobs/old", 200, r#"{"*":["A"]}"#),
    ];
    all.extend(rules);
    let mut dialog = open(target, Scripted::new(all));
    assert!(dialog.can_save(), "{}", dialog.status);
    assert_eq!(dialog.machines, vec![ANY]);
    dialog.save();
    assert!(dialog.save_question.is_none());
    dialog.wait_idle(Duration::from_secs(10));
    assert!(!dialog.busy);
    (dialog.status, dialog.status_bad, dialog.github_blob_sha)
}

#[test]
fn relay_save_replies() {
    let (line, bad, _) = saved_status(relay(), vec![("POST", "assignments", 401, "")]);
    assert_eq!(
        line,
        "That token cannot change assignments; the upload token is needed."
    );
    assert!(bad);
    let (line, bad, _) = saved_status(
        relay(),
        vec![("POST", "assignments", 400, r#"{"error":"bad json"}"#)],
    );
    assert_eq!(line, "The relay refused it: bad json");
    assert!(bad);
    let (line, bad, _) = saved_status(
        relay(),
        vec![("POST", "assignments", 200, r#"{"clients":2}"#)],
    );
    assert_eq!(line, "Saved. 2 machine(s).");
    assert!(!bad);
    let (line, bad, _) = saved_status(
        relay(),
        vec![(
            "POST",
            "assignments",
            200,
            r#"{"clients":1,"unknownPacks":["Q"]}"#,
        )],
    );
    assert_eq!(line, "Saved. 1 machine(s).  Not on the relay yet: Q.");
    assert!(!bad, "unknown packs are not bad news");
    let (line, bad, _) = saved_status(
        relay(),
        vec![(
            "POST",
            "assignments",
            200,
            r#"{"clients":1,"dropped":["a b","c"]}"#,
        )],
    );
    assert_eq!(line, "Saved. 1 machine(s).  Refused: a b, c.");
    assert!(bad);
}

#[test]
fn github_save_replies() {
    let (line, bad, sha) = saved_status(
        github(),
        vec![(
            "PUT",
            "/contents/assignments.json",
            201,
            r#"{"content":{"sha":"new"}}"#,
        )],
    );
    assert_eq!(line, "Saved. Clients pick it up on their next poll.");
    assert!(!bad);
    assert_eq!(sha, "new");
    let (_, bad, sha) = saved_status(
        github(),
        vec![(
            "PUT",
            "/contents/assignments.json",
            200,
            r#"{"content":{"sha":"n2"}}"#,
        )],
    );
    assert!(!bad);
    assert_eq!(sha, "n2");
    for status in [409, 422] {
        let (line, bad, sha) = saved_status(
            github(),
            vec![("PUT", "/contents/", status, r#"{"message":"m"}"#)],
        );
        assert_eq!(line, "GitHub refused it: the file changed in the repository since this was loaded; press Reload");
        assert!(bad);
        assert_eq!(sha, "old", "a failed save keeps the blob it read");
    }
    for status in [403, 404] {
        let (line, _, _) = saved_status(
            github(),
            vec![("PUT", "/contents/", status, r#"{"message":"m"}"#)],
        );
        assert_eq!(
            line,
            "GitHub refused it: that token cannot write to this repository"
        );
    }
    let (line, _, _) = saved_status(
        github(),
        vec![("PUT", "/contents/", 500, r#"{"message":"Server Error"}"#)],
    );
    assert_eq!(line, "GitHub refused it: Server Error");
    let (line, _, _) = saved_status(github(), vec![("PUT", "/contents/", 500, "{}")]);
    assert!(
        line.starts_with("GitHub refused it: Error transferring "),
        "{line}"
    );
}

#[test]
fn removing_needs_a_real_row() {
    let http = Scripted::new(vec![(
        "GET",
        "manifest",
        200,
        r#"{"packs":[],"assignments":{"*":[],"M":[]}}"#,
    )]);
    let mut dialog = open(relay(), http);
    assert_eq!(dialog.machines, vec![ANY, "M"]);
    dialog.current_row = Some(2);
    dialog.remove_machine();
    assert_eq!(dialog.status, "Select a machine first.");
    dialog.current_row = Some(1);
    dialog.remove_machine();
    assert_eq!(dialog.machines, vec![ANY]);
    assert_eq!(
        dialog.status,
        "M removed. It will follow the * row, or its own local setting."
    );
}
