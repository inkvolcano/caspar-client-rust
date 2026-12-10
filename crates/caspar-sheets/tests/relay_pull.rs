//! tools/test-pull.cpp and tools/test-github.cpp: the pull route run end to end,
//! against the real PHP relay (php/relay/relay.php) and the mock GitHub API
//! (tests/fixtures/mock-github.php, from the original's tools/). Needs `php`;
//! without it the tests say so and pass vacuously, as the originals exit early.
//!
//! test-github's "A master pushes its edits" section runs here too, in its place
//! between the listing and the batch: caspar-updater's RepoPublisher over the real
//! network against the same mock, with this crate's RelayClient doing the pulls
//! around it. caspar-updater's own tests/repo_publisher.rs checks the request
//! shapes against an in-process mock; only this run shows that a pushed file
//! hashes the same on the way back down ("already up to date").

mod support;

use caspar_sheets::deps::{MemorySettings, Settings, TemplatePacks};
use caspar_sheets::relay::RelayClient;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use support::installer::FsInstaller;

/// caspar-updater's view of the settings, read from the same store.
struct PublisherSettings(Arc<MemorySettings>);

impl caspar_updater::deps::Settings for PublisherSettings {
    fn get(&self, name: &str) -> String {
        self.0.get(name)
    }
    fn set(&self, name: &str, value: &str) {
        self.0.set(name, value)
    }
}

/// What RepoPublisher asks of `RelayClient` and `TemplateInstaller`, answered by
/// this crate's functions over the same settings, as the client wires them.
struct PublisherSource {
    settings: Arc<MemorySettings>,
    packs: Arc<dyn TemplatePacks>,
}

impl caspar_updater::deps::TemplateSource for PublisherSource {
    fn is_github(&self) -> bool {
        caspar_sheets::relay::is_github(&*self.settings)
    }
    fn github_branch(&self) -> String {
        caspar_sheets::relay::github_branch(&*self.settings)
    }
    fn github_api(&self) -> String {
        caspar_sheets::relay::github_api(&*self.settings)
    }
    fn github_owner_repo(&self) -> String {
        caspar_sheets::relay::github_owner_repo(&*self.settings)
    }
    fn pack_filter(&self) -> Vec<String> {
        caspar_sheets::relay::pack_filter(&*self.settings)
    }
    fn templates_root(&self) -> String {
        self.packs.templates_root()
    }
    fn pack_of_tree_path(&self, path: &str) -> String {
        caspar_sheets::relay::pack_of_tree_path(path)
    }
}

const UPLOAD: &str = "an-upload-token-long-enough";
const DOWNLOAD: &str = "a-download-token-long-enough";

/// Whether `php` runs. Without it these suites are skipped, loudly; on a
/// Linux CI runner (which has PHP) a missing `php` fails instead, so a runner
/// change shows up as a red build rather than as lost coverage.
fn php_available() -> bool {
    let available = Command::new("php")
        .arg("-v")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !available {
        assert!(
            !(cfg!(target_os = "linux") && std::env::var_os("CI").is_some()),
            "php is missing on a Linux CI runner: the relay suites would not run"
        );
        eprintln!("warning: php not found; relay suites skipped");
    }
    available
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn write(path: &Path, body: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

struct Php(Child);
impl Drop for Php {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(dir: &Path, port: u16, script: &str) -> Php {
    let child = Command::new("php")
        .args(["-S", &format!("127.0.0.1:{port}"), script])
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Php(child)
}

fn client(settings: &Arc<MemorySettings>) -> RelayClient {
    let s: Arc<dyn Settings> = settings.clone();
    let packs: Arc<dyn TemplatePacks> = Arc::new(FsInstaller::new(s.clone()));
    RelayClient::new(s, packs)
}

async fn poll(client: &RelayClient) -> String {
    client
        .check_now()
        .await
        .unwrap_or_else(|| "refused to start".into())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_relay_pull_end_to_end() {
    if !php_available() {
        eprintln!("PHP was not found, so the relay cannot be started. Nothing was tested.");
        return;
    }
    let sandbox = tempfile::tempdir().unwrap();
    let relay_dir = sandbox.path().join("relay");
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("php/relay/relay.php"))
            .unwrap();
    let source = source
        .replace("'change-me-upload'", &format!("'{UPLOAD}'"))
        .replace("'change-me-download'", &format!("'{DOWNLOAD}'"));
    write(&relay_dir.join("relay.php"), source.as_bytes());

    let store = relay_dir.join("relay_data");
    write(&store.join("SEVILLE/calendar.html"), b"<h1>one</h1>");
    write(&store.join("SEVILLE/css/site.css"), b"body{}");
    write(
        &store.join("MARSEILLE/incidents.html"),
        b"<h1>not ours</h1>",
    );

    let port = free_port();
    let relay = serve(&relay_dir, port, "relay.php");

    let templates: PathBuf = sandbox.path().join("templates");
    std::fs::create_dir_all(&templates).unwrap();
    let settings = Arc::new(MemorySettings::new());
    settings.set("TemplatePushPath", templates.to_str().unwrap());
    settings.set("RelayEnabled", "true");
    settings.set("RelayUrl", &format!("http://127.0.0.1:{port}/relay.php"));
    settings.set("RelayToken", DOWNLOAD);
    settings.set("RelayPacks", "SEVILLE");
    let client = client(&settings);

    // A first pull
    let first = poll(&client).await;
    assert!(
        first.contains("installed"),
        "the first poll installs something: {first}"
    );
    assert_eq!(
        read(&templates.join("SEVILLE/calendar.html")),
        b"<h1>one</h1>",
        "a template arrived with the right bytes"
    );
    assert_eq!(
        read(&templates.join("SEVILLE/css/site.css")),
        b"body{}",
        "so did a nested one"
    );
    assert!(
        !templates.join("MARSEILLE/incidents.html").exists(),
        "a pack this client does not follow was left alone"
    );

    // A second pull with nothing to do
    let second = poll(&client).await;
    assert!(
        second.contains("up to date"),
        "the second poll fetches nothing: {second}"
    );

    // After a change at the relay (it stamps versions by the second)
    write(&store.join("SEVILLE/calendar.html"), b"<h1>two</h1>");
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let third = poll(&client).await;
    assert!(
        third.contains("installed"),
        "a changed file is fetched again: {third}"
    );
    assert_eq!(
        read(&templates.join("SEVILLE/calendar.html")),
        b"<h1>two</h1>",
        "and the new bytes replaced the old"
    );

    // What the relay was told
    let estate = reqwest::Client::new()
        .get(format!("http://127.0.0.1:{port}/relay.php?action=clients"))
        .header("X-Relay-Token", UPLOAD)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let estate: serde_json::Value = serde_json::from_slice(&estate).unwrap();
    let clients = estate["clients"].as_array().cloned().unwrap_or_default();
    assert_eq!(clients.len(), 1, "exactly one client has checked in");
    let mine = &clients[0];
    let held = mine["packs"].as_object().cloned().unwrap_or_default();
    assert!(
        !mine["host"].as_str().unwrap_or("").is_empty(),
        "it gave its name"
    );
    assert!(held.contains_key("SEVILLE"), "and named the pack it holds");
    assert!(
        !held.contains_key("MARSEILLE"),
        "and did not claim a pack it does not follow"
    );
    assert_eq!(
        mine["current"],
        serde_json::json!(true),
        "and the relay reads it as current"
    );
    assert_eq!(
        mine["failed"].as_i64().unwrap_or(-1),
        0,
        "with nothing reported as failed"
    );

    // Listing the packs
    let listed = client
        .list_packs()
        .await
        .expect("the relay listed its packs");
    let mut names: Vec<String> = listed.packs.iter().map(|p| p.name.clone()).collect();
    names.sort();
    assert_eq!(
        names,
        ["MARSEILLE", "SEVILLE"],
        "both packs are listed, including the one this venue does not follow"
    );
    let seville = listed.packs.iter().find(|p| p.name == "SEVILLE").unwrap();
    assert_eq!(seville.files, 2, "SEVILLE's files are counted");
    assert!(!seville.version.is_empty(), "and its version is carried");
    assert!(
        !client.is_busy(),
        "a listing leaves the client free for a poll"
    );

    // With the wrong token
    settings.set("RelayToken", "not-the-token");
    let refused = poll(&client).await;
    assert!(
        refused.contains("token"),
        "a wrong token is reported as one: {refused}"
    );
    settings.set("RelayToken", DOWNLOAD);

    // When the relay is not there
    drop(relay);
    let gone = poll(&client).await;
    assert!(
        !gone.is_empty() && gone != "refused to start",
        "an unreachable relay ends the poll rather than hanging: {gone}"
    );
    assert!(
        !gone.contains("up to date"),
        "and does not claim to be up to date"
    );
    assert_eq!(
        read(&templates.join("SEVILLE/calendar.html")),
        b"<h1>two</h1>",
        "a failed poll leaves what was already installed alone"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_github_pull_end_to_end() {
    if !php_available() {
        eprintln!("PHP was not found, so the mock API cannot be started. Nothing was tested.");
        return;
    }
    const TOKEN: &str = "a-github-token-for-testing";
    let sandbox = tempfile::tempdir().unwrap();
    let api_dir = sandbox.path().join("api");
    let mock =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mock-github.php"))
            .unwrap();
    write(&api_dir.join("mock-github.php"), &mock);

    let repo = api_dir.join("mock_repo");
    write(&repo.join("SEVILLE/calendar.html"), b"<h1>one</h1>");
    write(&repo.join("SEVILLE/css/site.css"), b"body{}");
    write(&repo.join("MARSEILLE/incidents.html"), b"<h1>not ours</h1>");
    write(
        &repo.join("README.md"),
        b"a file at the root belongs to no pack",
    );
    write(&repo.join(".github/workflows/ci.yml"), b"on: push");

    let port = free_port();
    let report_port = free_port();
    let api = serve(&api_dir, port, "mock-github.php");
    // A second one purely to receive the check-in: php -S serves one connection at a time.
    let reporter = serve(&api_dir, report_port, "mock-github.php");

    let templates = sandbox.path().join("templates");
    std::fs::create_dir_all(&templates).unwrap();
    let settings = Arc::new(MemorySettings::new());
    settings.set("TemplatePushPath", templates.to_str().unwrap());
    settings.set("RelayEnabled", "true");
    settings.set("RelayUrl", "github:mock/templates");
    settings.set("RelayToken", TOKEN);
    settings.set("RelayPacks", "SEVILLE");
    settings.set("RelayGitHubApi", &format!("http://127.0.0.1:{port}"));
    settings.set(
        "RelayCheckInUrl",
        &format!("http://127.0.0.1:{report_port}/report.php"),
    );
    settings.set("RelayCheckInToken", "a-relay-download-token");
    let client = client(&settings);
    client.set_client_version("2.3.1", "999");
    let s: &dyn Settings = &*settings;

    // Reading the address
    assert!(
        caspar_sheets::relay::is_github(s),
        "a github: address is recognised as one"
    );
    assert_eq!(
        caspar_sheets::relay::github_owner_repo(s),
        "mock/templates",
        "the owner and repository are read out"
    );
    assert_eq!(
        caspar_sheets::relay::github_api(s),
        format!("http://127.0.0.1:{port}"),
        "an Enterprise API address is honoured"
    );

    // A first pull
    let mut lines = client.subscribe();
    let first = poll(&client).await;
    let mut log = String::new();
    while let Ok(line) = lines.try_recv() {
        log += &line;
        log.push('\n');
    }
    assert!(
        first.contains("installed"),
        "the first pull installs something: {first}"
    );
    assert!(
        !first.contains("failed"),
        "and nothing failed: {first}\n{log}"
    );
    assert_eq!(
        read(&templates.join("SEVILLE/calendar.html")),
        b"<h1>one</h1>",
        "a template arrived with the right bytes"
    );

    // And reporting it
    let reported: serde_json::Value =
        serde_json::from_slice(&read(&api_dir.join("mock_checkin.json"))).unwrap_or_default();
    assert!(
        !reported.is_null(),
        "a client on the GitHub route reports at all"
    );
    assert_eq!(
        reported["source"], "github",
        "and says the templates came from GitHub"
    );
    assert!(
        reported["packs"].as_object().is_some_and(|p| !p.is_empty()),
        "and names the packs it holds, which is the field that was empty"
    );
    assert!(
        !reported["packs"]["SEVILLE"]
            .as_str()
            .unwrap_or("")
            .is_empty(),
        "with a version for the pack it followed"
    );
    assert!(
        !reported["build"].as_str().unwrap_or("").is_empty(),
        "and which build it is running"
    );
    assert_eq!(
        read(&templates.join("SEVILLE/css/site.css")),
        b"body{}",
        "so did a nested one"
    );
    assert!(
        !templates.join("MARSEILLE/incidents.html").exists(),
        "a pack this client does not follow was left alone"
    );
    assert!(
        !templates.join("README.md").exists(),
        "a file at the repository root is not a pack"
    );
    assert!(
        !templates.join(".github").exists(),
        "the repository's own .github folder is not installed as one"
    );

    // Following every pack
    settings.set("RelayPacks", "");
    let everything = poll(&client).await;
    assert!(
        everything.contains("installed"),
        "the other pack arrives now: {everything}"
    );
    assert!(
        templates.join("MARSEILLE/incidents.html").exists(),
        "a pack that was filtered out before is installed once it is followed"
    );
    assert!(
        !templates.join(".github").exists(),
        "the repository's own .github is still not a pack"
    );
    assert!(
        !templates.join("workflows/ci.yml").exists(),
        "and nothing from inside it landed under another name"
    );
    assert!(
        !templates.join("README.md").exists(),
        "a file at the repository root is still not installed"
    );
    settings.set("RelayPacks", "SEVILLE");

    // A second pull with nothing to do
    let second = poll(&client).await;
    assert!(
        second.contains("up to date"),
        "the second pull fetches nothing: {second}"
    );

    // After a change in the repository
    write(&repo.join("SEVILLE/calendar.html"), b"<h1>two</h1>");
    let third = poll(&client).await;
    assert!(
        third.contains("installed"),
        "a changed file is fetched again: {third}"
    );
    assert_eq!(
        read(&templates.join("SEVILLE/calendar.html")),
        b"<h1>two</h1>",
        "and the new bytes replaced the old"
    );

    // Listing the packs
    let summary_before = client.last_summary();
    let listed = client
        .list_packs()
        .await
        .expect("the source listed its packs");
    let mut names: Vec<String> = listed.packs.iter().map(|p| p.name.clone()).collect();
    names.sort();
    assert_eq!(
        names,
        ["MARSEILLE", "SEVILLE"],
        "both packs are listed and nothing else"
    );
    assert!(
        !names.iter().any(|n| n == ".github" || n == "README.md"),
        "the repository's own machinery and root files are not packs"
    );
    assert!(
        listed.packs.iter().map(|p| p.files).sum::<usize>() >= 3,
        "files are counted per pack"
    );
    assert!(
        !listed.source_assigns,
        "a repository with no assignments.json names nobody"
    );
    assert!(
        !client.is_busy(),
        "a listing leaves the client free for a poll"
    );
    assert_eq!(
        client.last_summary(),
        summary_before,
        "and does not overwrite the last poll's summary"
    );
    use caspar_sheets::relay::pack_of_tree_path;
    assert_eq!(
        pack_of_tree_path("SEVILLE/css/site.css"),
        "SEVILLE",
        "a nested file belongs to its first folder"
    );
    assert!(
        pack_of_tree_path("README.md").is_empty(),
        "a root file belongs to no pack"
    );
    assert!(
        pack_of_tree_path(".github/workflows/ci.yml").is_empty(),
        ".github is not a pack"
    );
    assert!(
        pack_of_tree_path("../x/y.html").is_empty(),
        "nor is a folder that fails the path rule"
    );
    assert!(
        pack_of_tree_path("/x.html").is_empty(),
        "nor a leading slash"
    );

    // A master pushes its edits
    //
    // The way back: a client allowed to may send its own edits to the source,
    // from a button and never on its own, with a token the pull token is not.
    {
        use caspar_updater::repo_publisher::{self, RepoPublisher};
        const WRITE_TOKEN: &str = "a-github-write-token-for-testing";

        let s: Arc<dyn Settings> = settings.clone();
        let mut publisher = RepoPublisher::new(
            Arc::new(PublisherSettings(settings.clone())),
            Arc::new(PublisherSource {
                settings: settings.clone(),
                packs: Arc::new(FsInstaller::new(s)),
            }),
            Arc::new(caspar_updater::http::ReqwestHttp::new()),
            |_| {},
        );

        // The three refusals that come before any network call.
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

        settings.set("RelayPushToken", WRITE_TOKEN);

        // Edits at the venue: one changed, one new in a subfolder, one protected
        // file that must not travel, and one in a pack this client does not follow.
        write(
            &templates.join("SEVILLE/calendar.html"),
            b"<h1>edited at the venue</h1>",
        );
        write(
            &templates.join("SEVILLE/venue/new.html"),
            b"<p>made here</p>",
        );
        write(
            &templates.join("SEVILLE/project.js"),
            b"var apiKey = 'this venue only';",
        );
        write(
            &templates.join("MARSEILLE/incidents.html"),
            b"<h1>changed, but not followed</h1>",
        );

        let planned = publisher.prepare().await;
        assert!(
            planned.problem.is_empty(),
            "the repository was read: {}",
            planned.problem
        );
        let mut sorted_files = planned.files.clone();
        sorted_files.sort();
        assert_eq!(
            sorted_files,
            ["SEVILLE/calendar.html", "SEVILLE/venue/new.html"],
            "exactly the changed and the new file are listed"
        );
        assert!(
            !planned.files.iter().any(|f| f == "SEVILLE/project.js"),
            "project.js never travels"
        );
        assert!(
            !planned
                .files
                .iter()
                .any(|f| f == "MARSEILLE/incidents.html"),
            "a pack this client does not follow is not pushed"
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
            read(&repo.join("SEVILLE/calendar.html")),
            b"<h1>edited at the venue</h1>",
            "the edit is in the repository"
        );
        assert_eq!(
            read(&repo.join("SEVILLE/venue/new.html")),
            b"<p>made here</p>",
            "and so is the new file, folder and all"
        );
        assert!(
            !repo.join("SEVILLE/project.js").exists(),
            "project.js did not reach the repository"
        );
        assert_eq!(
            read(&repo.join("MARSEILLE/incidents.html")),
            b"<h1>not ours</h1>",
            "the pack this client does not follow is untouched"
        );

        let commit: serde_json::Value =
            serde_json::from_slice(&read(&api_dir.join("mock_state/last_commit.json")))
                .unwrap_or_default();
        assert_eq!(
            commit["message"], "Edited at the venue",
            "the commit carries the operator's message"
        );
        let host = gethostname::gethostname().to_string_lossy().to_string();
        assert!(
            commit["author"]["name"]
                .as_str()
                .unwrap_or("")
                .contains(&host),
            "and is authored as this machine: {}",
            commit["author"]
        );

        let after_push = poll(&client).await;
        assert!(
            after_push.contains("already up to date"),
            "a poll after the push finds nothing to do: {after_push}"
        );

        // Behind: the dev machine pushed something this venue has not pulled.
        write(
            &repo.join("SEVILLE/fresh.html"),
            b"<h1>from the dev machine</h1>",
        );
        let planned = publisher.prepare().await;
        assert!(
            planned.problem.contains("Pull first"),
            "a repository holding unpulled files is refused: {}",
            planned.problem
        );
        assert!(planned.files.is_empty(), "and nothing is listed to push");

        poll(&client).await;
        let planned = publisher.prepare().await;
        assert!(
            planned.problem.is_empty() && planned.files.is_empty(),
            "after pulling, nothing differs and nothing is refused: {}",
            planned.problem
        );

        // The pull token cannot write, and the repository must not change.
        settings.set("RelayPushToken", TOKEN);
        write(&templates.join("SEVILLE/calendar.html"), b"<h1>third</h1>");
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
            read(&repo.join("SEVILLE/calendar.html")),
            b"<h1>edited at the venue</h1>",
            "and the repository is unchanged"
        );

        // Cleanly back in step, so what follows starts from a matching pair.
        settings.set("RelayPushToken", WRITE_TOKEN);
        publisher.prepare().await;
        let pushed = publisher.push("Third").await;
        assert!(
            pushed.ok,
            "the same push with the write token goes: {}",
            pushed.summary
        );
        settings.set("RelayMaster", "false");

        // The rule on its own.
        let local: std::collections::BTreeMap<String, String> = [
            ("a.html", "1"),
            ("project.js", "x"),
            ("same.html", "s"),
            ("sub/b.html", "2"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let remote: std::collections::BTreeMap<String, String> =
            [("a.html", "0"), ("same.html", "s"), ("gone.html", "g")]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
        let mut missing = Vec::new();
        let planned = repo_publisher::plan("P", &local, &remote, Some(&mut missing));
        let mut planned_paths: Vec<String> = planned
            .iter()
            .map(|c| c.repo_path() + if c.is_new { " (new)" } else { "" })
            .collect();
        planned_paths.sort();
        assert_eq!(
            planned_paths,
            ["P/a.html", "P/sub/b.html (new)"],
            "changed and new are planned, unchanged and protected are not"
        );
        assert_eq!(
            missing,
            ["P/gone.html"],
            "a file only the repository has is reported, not deleted"
        );
    }

    // A pull larger than one batch
    settings.set("RelayFilesPerPoll", "2");
    write(&repo.join("SEVILLE/batch/one.html"), b"1");
    write(&repo.join("SEVILLE/batch/two.html"), b"2");
    write(&repo.join("SEVILLE/batch/three.html"), b"3");
    let batched = poll(&client).await;
    assert!(
        !batched.contains("more than"),
        "a pull over the batch is not refused: {batched}"
    );
    assert!(
        batched.contains("still to come"),
        "it says what is left for the next poll: {batched}"
    );
    let count = || {
        ["one", "two", "three"]
            .iter()
            .filter(|n| templates.join(format!("SEVILLE/batch/{n}.html")).exists())
            .count()
    };
    assert_eq!(count(), 2, "one batch is installed, not all of it");
    let partial: serde_json::Value =
        serde_json::from_slice(&read(&api_dir.join("mock_checkin.json"))).unwrap_or_default();
    assert!(
        partial["packs"].get("SEVILLE").is_none(),
        "a pack with files still queued is left out of the check-in"
    );
    let rest = poll(&client).await;
    assert!(
        rest.contains("installed"),
        "the next poll takes the rest: {rest}"
    );
    assert_eq!(count(), 3, "two polls finish what one could not");
    let whole: serde_json::Value =
        serde_json::from_slice(&read(&api_dir.join("mock_checkin.json"))).unwrap_or_default();
    assert!(
        !whole["packs"]["SEVILLE"].as_str().unwrap_or("").is_empty(),
        "and the completed pack is reported again"
    );
    settings.set("RelayFilesPerPoll", "");

    // A tree too large to list
    write(&repo.join("TRUNCATE"), b"");
    let truncated = poll(&client).await;
    assert!(
        truncated.contains("too large"),
        "a truncated tree is refused, not guessed at: {truncated}"
    );
    assert!(
        !truncated.contains("up to date"),
        "and is never reported as up to date"
    );
    std::fs::remove_file(repo.join("TRUNCATE")).unwrap();

    // With the wrong token
    settings.set("RelayToken", "not-the-token");
    let refused = poll(&client).await;
    assert!(
        refused.contains("token") || refused.contains("repository"),
        "a refused token is reported as one: {refused}"
    );
    settings.set("RelayToken", TOKEN);

    // When GitHub is unreachable
    let held_before = read(&templates.join("SEVILLE/calendar.html"));
    drop(api);
    drop(reporter);
    let gone = poll(&client).await;
    assert!(
        !gone.is_empty() && gone != "refused to start",
        "an unreachable API ends the poll rather than hanging: {gone}"
    );
    assert!(
        !gone.contains("up to date"),
        "and does not claim to be up to date"
    );
    assert_eq!(
        read(&templates.join("SEVILLE/calendar.html")),
        held_before,
        "a failed poll leaves what was already installed alone"
    );
}
