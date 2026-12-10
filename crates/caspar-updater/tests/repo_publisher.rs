//! A master pushes its edits: tools/test-github.cpp's push half, against the
//! port of tools/mock-github.php.

#[path = "common/mock_github.rs"]
mod mock_github;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};

use caspar_updater::deps::{Settings, TemplateSource};
use caspar_updater::repo_publisher::{self, RepoPublisher};
use mock_github::{MockGitHub, TOKEN, WRITE_TOKEN};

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

struct Source {
    root: String,
    packs: Vec<String>,
}

impl TemplateSource for Source {
    fn is_github(&self) -> bool {
        true
    }
    fn github_branch(&self) -> String {
        String::new()
    }
    fn github_api(&self) -> String {
        "https://api.github.com".into()
    }
    fn github_owner_repo(&self) -> String {
        "mock/templates".into()
    }
    fn pack_filter(&self) -> Vec<String> {
        self.packs.clone()
    }
    fn templates_root(&self) -> String {
        self.root.clone()
    }
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
}

/// Pulls: the templates folder takes what the repository has (what the pull
/// route, ported elsewhere, does).
fn pull(github: &MockGitHub, root: &Path) {
    for (path, content) in github.state.lock().unwrap().repo.iter() {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }
}

#[tokio::test]
async fn a_master_pushes_its_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("templates");
    let github = MockGitHub::default();
    github.write("SEVILLE/calendar.html", b"<h1>one</h1>");
    github.write("SEVILLE/css/site.css", b"body{}");
    github.write("MARSEILLE/incidents.html", b"<h1>not ours</h1>");
    github.write(".github/workflows/ci.yml", b"on: push");
    github.write("README.md", b"readme");
    pull(&github, &root);
    std::fs::remove_dir_all(root.join(".github")).unwrap();
    std::fs::remove_file(root.join("README.md")).unwrap();

    let settings = Arc::new(MapSettings::default());
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let heard = lines.clone();
    let mut publisher = RepoPublisher::new(
        settings.clone(),
        Arc::new(Source {
            root: root.to_string_lossy().to_string(),
            packs: vec!["SEVILLE".into()],
        }),
        Arc::new(github.clone()),
        move |line| heard.lock().unwrap().push(line.to_string()),
    );

    // The refusals that come before any network call.
    settings.set("RelayMaster", "false");
    settings.set("RelayPushToken", WRITE_TOKEN);
    let planned = publisher.prepare().await;
    assert!(
        planned.problem.contains("not a master"),
        "a client that is not a master cannot push: {}",
        planned.problem
    );

    settings.set("RelayMaster", "true");
    settings.set("RelayPushToken", "");
    let planned = publisher.prepare().await;
    assert!(
        planned.problem.contains("write token"),
        "no write token, no push: {}",
        planned.problem
    );
    assert!(
        github.state.lock().unwrap().requests.is_empty(),
        "and nothing was asked of GitHub"
    );

    settings.set("RelayPushToken", WRITE_TOKEN);

    // Edits: one changed, one new in a subfolder, a protected file, and a
    // pack this client does not follow.
    write(
        &root,
        "SEVILLE/calendar.html",
        "<h1>edited at the venue</h1>",
    );
    write(&root, "SEVILLE/venue/new.html", "<p>made here</p>");
    write(
        &root,
        "SEVILLE/project.js",
        "var apiKey = 'this venue only';",
    );
    write(
        &root,
        "MARSEILLE/incidents.html",
        "<h1>changed, but not followed</h1>",
    );

    let planned = publisher.prepare().await;
    assert!(
        planned.problem.is_empty(),
        "the repository was read: {}",
        planned.problem
    );
    let mut files = planned.files.clone();
    files.sort();
    assert_eq!(
        files,
        vec!["SEVILLE/calendar.html", "SEVILLE/venue/new.html"],
        "exactly the changed and the new file are listed"
    );

    let pushed = publisher.push("Edited at the venue").await;
    assert!(pushed.ok, "the push was accepted: {}", pushed.summary);
    assert!(
        pushed.summary.contains("2 file(s) pushed"),
        "and says how many went: {}",
        pushed.summary
    );
    assert!(!publisher.is_busy(), "and the publisher is free again");

    assert_eq!(
        github.read("SEVILLE/calendar.html").unwrap(),
        b"<h1>edited at the venue</h1>"
    );
    assert_eq!(
        github.read("SEVILLE/venue/new.html").unwrap(),
        b"<p>made here</p>",
        "the new file, folder and all"
    );
    assert!(
        github.read("SEVILLE/project.js").is_none(),
        "project.js did not reach the repository"
    );
    assert_eq!(
        github.read("MARSEILLE/incidents.html").unwrap(),
        b"<h1>not ours</h1>",
        "the unfollowed pack is untouched"
    );

    let commit = github.state.lock().unwrap().last_commit.clone().unwrap();
    assert_eq!(
        commit["message"], "Edited at the venue",
        "the commit carries the operator's message"
    );
    let host = gethostname::gethostname().to_string_lossy().to_string();
    assert_eq!(
        commit["author"]["name"],
        format!("{host} (CasparCG Client)"),
        "and is authored as this machine"
    );
    assert_eq!(
        commit["author"]["email"],
        format!("{}@casparcg-client.invalid", host.to_lowercase())
    );

    // Each write request, as the original sends it.
    {
        let state = github.state.lock().unwrap();
        let blob = state
            .requests
            .iter()
            .find(|r| r.url.ends_with("/git/blobs"))
            .unwrap();
        assert_eq!(
            blob.url,
            "https://api.github.com/repos/mock/templates/git/blobs"
        );
        assert_eq!(
            blob.headers
                .iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Authorization",
                "Accept",
                "X-GitHub-Api-Version",
                "User-Agent",
                "Content-Type"
            ]
        );
        let text = String::from_utf8(blob.body.clone()).unwrap();
        assert!(
            text.starts_with("{\"content\":\"") && text.ends_with("\",\"encoding\":\"base64\"}"),
            "compact, keys in order: {text}"
        );
        let patch = state.requests.iter().find(|r| r.method == "PATCH").unwrap();
        assert_eq!(
            patch.url, "https://api.github.com/repos/mock/templates/git/refs/heads/main",
            "the default branch, asked for"
        );
    }

    let lines = lines.lock().unwrap().clone();
    assert_eq!(lines[0], "GitHub: reading the repository");
    assert!(lines.contains(&"  new SEVILLE/venue/new.html".to_string()));
    assert!(lines.contains(&"  changed SEVILLE/calendar.html".to_string()));
    assert!(lines
        .last()
        .unwrap()
        .starts_with("GitHub: 2 file(s) pushed as "));

    // Behind: something this venue has not pulled.
    github.write("SEVILLE/fresh.html", b"<h1>from the dev machine</h1>");
    let planned = publisher.prepare().await;
    assert!(
        planned.problem.contains("Pull first"),
        "a repository holding unpulled files is refused: {}",
        planned.problem
    );
    assert_eq!(
        planned.problem,
        "the repository holds 1 file(s) this machine has not pulled (SEVILLE/fresh.html). Pull first, then push."
    );
    assert!(planned.files.is_empty(), "and nothing is listed to push");

    pull(&github, &root);
    let planned = publisher.prepare().await;
    assert!(
        planned.problem.is_empty() && planned.files.is_empty(),
        "after pulling, nothing differs and nothing is refused: {}",
        planned.problem
    );

    let pushed = publisher.push("Nothing to say").await;
    assert_eq!(
        pushed.summary,
        "nothing is prepared - press the button again"
    );

    // The pull token cannot write, and the repository must not change.
    settings.set("RelayPushToken", TOKEN);
    write(&root, "SEVILLE/calendar.html", "<h1>third</h1>");
    let planned = publisher.prepare().await;
    assert!(
        planned.problem.is_empty() && planned.files.len() == 1,
        "reading works with a read token: {}",
        planned.problem
    );
    let pushed = publisher.push("Should be refused").await;
    assert!(
        !pushed.ok,
        "writing with the pull token is refused: {}",
        pushed.summary
    );
    assert_eq!(
        pushed.summary,
        "could not upload SEVILLE/calendar.html (403)"
    );
    assert_eq!(
        github.read("SEVILLE/calendar.html").unwrap(),
        b"<h1>edited at the venue</h1>",
        "the repository is unchanged"
    );

    // Cleanly back in step.
    settings.set("RelayPushToken", WRITE_TOKEN);
    publisher.prepare().await;
    let message = publisher.push("   ").await;
    assert_eq!(message.summary, "a commit message is needed");
    let pushed = publisher.push("Third").await;
    assert!(
        pushed.ok,
        "the same push with the write token goes: {}",
        pushed.summary
    );
}

#[tokio::test]
async fn a_file_saved_after_the_list_is_not_sent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("templates");
    let github = MockGitHub::default();
    github.write("SEVILLE/a.html", b"one");
    pull(&github, &root);

    let settings = Arc::new(MapSettings::default());
    settings.set("RelayMaster", "true");
    settings.set("RelayPushToken", WRITE_TOKEN);
    let mut publisher = RepoPublisher::new(
        settings,
        Arc::new(Source {
            root: root.to_string_lossy().to_string(),
            packs: Vec::new(),
        }),
        Arc::new(github.clone()),
        |_| {},
    );

    write(&root, "SEVILLE/a.html", "two");
    let planned = publisher.prepare().await;
    assert_eq!(
        planned.files,
        vec!["SEVILLE/a.html"],
        "following everything means every pack both sides have"
    );
    write(&root, "SEVILLE/a.html", "three");
    let pushed = publisher.push("x").await;
    assert_eq!(
        pushed.summary,
        "SEVILLE/a.html changed since it was listed; press the button again"
    );
    assert_eq!(github.read("SEVILLE/a.html").unwrap(), b"one");

    // Moved on in between: refused, not overwritten.
    publisher.prepare().await;
    github.write("SEVILLE/other.html", b"pushed by somebody else meanwhile");
    let pushed = publisher.push("x").await;
    assert!(!pushed.ok);
    assert_eq!(
        pushed.summary,
        "could not move main (422) - the repository may have moved on; pull, then push again"
    );
    assert_eq!(github.read("SEVILLE/a.html").unwrap(), b"one");
}

#[test]
fn the_rule_on_its_own() {
    let local: BTreeMap<String, String> = [
        ("a.html", "1"),
        ("project.js", "x"),
        ("same.html", "s"),
        ("sub/b.html", "2"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let remote: BTreeMap<String, String> =
        [("a.html", "0"), ("same.html", "s"), ("gone.html", "g")]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
    let mut missing = Vec::new();
    let planned = repo_publisher::plan("P", &local, &remote, Some(&mut missing));
    let mut paths: Vec<String> = planned
        .iter()
        .map(|c| format!("{}{}", c.repo_path(), if c.is_new { " (new)" } else { "" }))
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        vec!["P/a.html", "P/sub/b.html (new)"],
        "changed and new are planned, unchanged and protected are not"
    );
    assert_eq!(
        missing,
        vec!["P/gone.html"],
        "a file only the repository has is reported, not deleted"
    );
}
