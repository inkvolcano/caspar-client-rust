//! AssignmentsDialog against a relay and a repository.

mod common;

use base64::Engine;
use caspar_push::assignments::{AssignmentsDialog, ANY};
use caspar_push::http::Network;
use caspar_push::target::PushTarget;
use common::{query, Seen, Server};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn open(target: PushTarget, local: &[&str]) -> AssignmentsDialog {
    let mut dialog = AssignmentsDialog::new(
        target,
        local.iter().map(|s| s.to_string()).collect(),
        Arc::new(Network::new()),
    );
    dialog.wait_idle(Duration::from_secs(10));
    dialog
}

#[test]
fn a_relay_grid_gathers_machines_and_packs_from_everywhere() {
    let saved = Arc::new(Mutex::new(Vec::new()));
    let keep = saved.clone();
    let server = Server::start(Arc::new(move |request: &Seen| {
        match query(&request.target).get("action").map(String::as_str) {
            Some("manifest") => (
                200,
                r#"{"packs":[{"name":"SEVILLE"}],"assignments":{"*":["SEVILLE"],"OLD-BOX":["ARCHIVE"]}}"#.to_string(),
            ),
            Some("clients") => (200, r#"{"clients":[{"host":"VENUE-1"}]}"#.to_string()),
            Some("assignments") => {
                keep.lock().unwrap().push(request.body.clone());
                (200, r#"{"clients":3,"dropped":["bad name"],"unknownPacks":["LOCAL"]}"#.to_string())
            }
            _ => (400, String::new()),
        }
    }));

    let target = PushTarget::from_address(&format!("http://127.0.0.1:{}/relay.php", server.port));
    let mut dialog = open(target, &["LOCAL"]);

    assert_eq!(dialog.machines, vec![ANY, "OLD-BOX", "VENUE-1"]);
    assert_eq!(dialog.packs, vec!["ARCHIVE", "LOCAL", "SEVILLE"]);
    assert_eq!(
        dialog.status,
        "2 machine(s), 3 pack(s) on the relay. Nothing is written until you press Save."
    );
    assert_eq!(dialog.rows[0].text, "*  (any other machine)");
    assert_eq!(dialog.rows[0].ticks, vec![false, false, true]);
    assert!(
        !dialog.rows[1].tooltip.is_empty(),
        "a machine that never checked in is marked"
    );
    assert!(dialog.rows[2].tooltip.is_empty(), "one that did is not");

    dialog.add_machine("venue-1");
    assert_eq!(dialog.status, "venue-1 is already listed.");
    dialog.add_machine("NEW-BOX");
    assert_eq!(dialog.machines.len(), 4);

    dialog.current_row = Some(0);
    dialog.remove_machine();
    assert!(dialog.status_bad && dialog.status.starts_with("The * row cannot be removed."));

    // Rows with nothing ticked ask first.
    dialog.save();
    let question = dialog
        .save_question
        .clone()
        .expect("asks about machines taking nothing");
    assert_eq!(
        question.text,
        "2 row(s) have nothing ticked, which tells those machines to take no packs at all:\n\n    NEW-BOX\n    VENUE-1\n\nSave anyway?"
    );
    dialog.answer_save(true);
    dialog.wait_idle(Duration::from_secs(10));

    assert_eq!(
        dialog.status,
        "Saved. 3 machine(s).  Refused: bad name.  Not on the relay yet: LOCAL."
    );
    assert!(dialog.status_bad, "a refusal is bad news");
    assert_eq!(
        String::from_utf8(saved.lock().unwrap()[0].clone()).unwrap(),
        "{\n    \"*\": [\n        \"SEVILLE\"\n    ],\n    \"NEW-BOX\": [\n    ],\n    \"OLD-BOX\": [\n        \"ARCHIVE\"\n    ],\n    \"VENUE-1\": [\n    ]\n}\n"
    );
}

#[test]
fn a_repository_replaces_the_blob_it_read() {
    let commits = Arc::new(Mutex::new(Vec::new()));
    let keep = commits.clone();
    let server = Server::start(Arc::new(move |request: &Seen| {
        let path = request.target.split('?').next().unwrap().to_string();
        if path.ends_with("/git/trees/rehearsal") {
            return (
                200,
                r#"{"truncated":false,"tree":[{"path":"assignments.json","type":"blob","sha":"b1"},
                    {"path":"SEVILLE","type":"tree"},{"path":"SEVILLE/a.html","type":"blob","sha":"x"},
                    {"path":".github","type":"tree"}]}"#
                    .to_string(),
            );
        }
        if path.ends_with("/git/blobs/b1") {
            assert_eq!(request.header("Accept"), "application/vnd.github.raw");
            return (200, r#"{"VENUE-1":["SEVILLE"]}"#.to_string());
        }
        if path.ends_with("/contents/assignments.json") && request.method == "PUT" {
            keep.lock()
                .unwrap()
                .push(String::from_utf8(request.body.clone()).unwrap());
            let n = keep.lock().unwrap().len();
            return (200, format!(r#"{{"content":{{"sha":"b{}"}}}}"#, n + 1));
        }
        (404, r#"{"message":"Not Found"}"#.to_string())
    }));

    let target = PushTarget::from_address(&format!(
        "github:http://127.0.0.1:{}/api/v3/acme/templates@rehearsal",
        server.port
    ));
    let mut dialog = open(target, &[]);

    assert_eq!(dialog.github_blob_sha, "b1");
    assert_eq!(dialog.packs, vec!["SEVILLE"]);
    assert_eq!(dialog.machines, vec![ANY, "VENUE-1"]);
    assert_eq!(
        dialog.status,
        "1 machine(s), 1 pack(s) on the repository. Nothing is written until you press Save."
    );

    dialog.rows[0].ticks[0] = true;
    dialog.save();
    dialog.wait_idle(Duration::from_secs(10));
    assert_eq!(
        dialog.status,
        "Saved. Clients pick it up on their next poll."
    );
    assert_eq!(
        dialog.github_blob_sha, "b2",
        "a second save replaces the blob the first one made"
    );

    let body = "{\n    \"*\": [\n        \"SEVILLE\"\n    ],\n    \"VENUE-1\": [\n        \"SEVILLE\"\n    ]\n}\n";
    let content = base64::engine::general_purpose::STANDARD.encode(body);
    assert_eq!(
        commits.lock().unwrap()[0],
        format!(
            r#"{{"branch":"rehearsal","content":"{content}","message":"Update template assignments","sha":"b1"}}"#
        )
    );
}
