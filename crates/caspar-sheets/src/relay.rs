//! `Widgets/RelayClient.{h,cpp}`: pulling template packs from a relay
//! (`tools/php/relay/relay.php`, shipped in `php/relay`) or from a private GitHub
//! repository.
//!
//! On each poll: ask for a manifest (every pack, every file, every digest), keep
//! the packs this machine follows, compare each file's digest with the copy on
//! disk, fetch only what differs, check the bytes against the promised digest and
//! install through the template installer. It never deletes. Afterwards it tells
//! the relay what this machine now holds (the check-in), when that changed or the
//! heartbeat falls due.
//!
//! The original's chain of reply callbacks is one `async fn` per operation here;
//! its signals become return values, and `progress` lines go to a broadcast
//! channel ([`RelayClient::subscribe`]).

use crate::resolver::percent_encode;
use crate::settings::Settings;
use crate::template_packs::{self, TemplatePacks};
use caspar_common::check_in_target;
use caspar_common::git_blob_sha::git_blob_sha_of as git_blob_sha;
use caspar_common::qt_json::{self, Json, JsonObject, JsonValue};
use caspar_ops::template_installer::{host_name as machine_host_name, pretty_product_name};
use md5::Md5;
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;

/// One poll's batch, not a limit on the estate.
pub const DEFAULT_FILES_PER_POLL: usize = 500;
/// Past this a listing is a misconfiguration rather than a big estate.
pub const MAXIMUM_FILES_OFFERED: usize = 5000;
/// An inactivity timeout, not a deadline.
pub const TIMEOUT_MS: u64 = 30_000;
/// Two more goes after the first.
pub const MAXIMUM_ATTEMPTS: u32 = 2;

/// `QUrl::toPercentEncoding(path, "/")`.
const KEEP_SLASH: &percent_encoding::AsciiSet = &crate::resolver::COMPONENT.remove(b'/');

/// The sentinel for "named with nothing": a name no pack will ever have.
pub const NO_PACKS: &str = "\u{1}none";

/// One pack as the source lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackListing {
    /// The pack's name.
    pub name: String,
    /// Its version.
    pub version: String,
    /// How many files it has.
    pub files: usize,
}

/// The answer to [`RelayClient::list_packs`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PacksListed {
    /// The packs listed.
    pub packs: Vec<PackListing>,
    /// What the source assigns this machine.
    pub assigned_here: Vec<String>,
    /// Whether the source named this machine at all.
    pub source_assigns: bool,
}

/// A refusal will be the same refusal next time; a dropped connection will not.
pub fn worth_retrying(http_status: u16) -> bool {
    http_status == 0 || http_status >= 500
}

// ---- settings ----

/// Whether templates come from a relay (`RelayEnabled`).
pub fn is_enabled(settings: &dyn Settings) -> bool {
    settings.get("RelayEnabled") == "true"
}

/// The relay's address (`RelayUrl`).
pub fn url(settings: &dyn Settings) -> String {
    settings.get("RelayUrl").trim().to_string()
}

/// The relay's token (`RelayToken`).
pub fn token(settings: &dyn Settings) -> String {
    settings.get("RelayToken").trim().to_string()
}

/// Where this client checks in (`RelayCheckInUrl`).
pub fn check_in_url(settings: &dyn Settings) -> String {
    settings.get("RelayCheckInUrl").trim().to_string()
}

/// The check-in token (`RelayCheckInToken`).
pub fn check_in_token(settings: &dyn Settings) -> String {
    settings.get("RelayCheckInToken").trim().to_string()
}

/// Twelve hours unless set; zero or negative turns it off.
pub fn heartbeat_minutes(settings: &dyn Settings) -> i32 {
    match qtcompat::to_int(settings.get("RelayCheckInHeartbeat").trim()) {
        None => 720,
        Some(m) if m > 0 => m,
        Some(_) => 0,
    }
}

/// How many files a poll fetches at most (`RelayFilesPerPoll`).
pub fn files_per_poll(settings: &dyn Settings) -> usize {
    match qtcompat::to_int(settings.get("RelayFilesPerPoll").trim()) {
        Some(n) if n > 0 => n as usize,
        _ => DEFAULT_FILES_PER_POLL,
    }
}

/// Minutes between polls (`RelayPollMinutes`).
pub fn poll_minutes(settings: &dyn Settings) -> i32 {
    match qtcompat::to_int(&settings.get("RelayPollMinutes")) {
        Some(n) if n > 0 => n,
        _ => 15,
    }
}

/// Which packs this client follows by its own setting; empty means all.
pub fn pack_filter(settings: &dyn Settings) -> Vec<String> {
    let raw = settings.get("RelayPacks").trim().to_string();
    if raw.is_empty() {
        return Vec::new();
    }
    raw.split(',')
        .filter(|s| !s.is_empty())
        .map(|s| s.trim().to_string())
        .collect()
}

/// Whether the packs followed are chosen here rather than by the source (`RelayPacksLocal`).
pub fn packs_decided_locally(settings: &dyn Settings) -> bool {
    settings.get("RelayPacksLocal") == "true"
}

/// Whether the relay address is a `github:` one.
pub fn is_github(settings: &dyn Settings) -> bool {
    url(settings).to_lowercase().starts_with("github:")
}

fn github_rest(settings: &dyn Settings) -> String {
    let u = url(settings);
    u["github:".len()..].trim().to_string()
}

/// "github:owner/repo@branch" -> "owner/repo".
pub fn github_owner_repo(settings: &dyn Settings) -> String {
    if !is_github(settings) {
        return String::new();
    }
    let mut rest = github_rest(settings);
    if let Some(at) = rest.find('@') {
        rest.truncate(at);
    }
    while rest.ends_with('/') {
        rest.pop();
    }
    rest
}

/// Empty means the repository's default branch.
pub fn github_branch(settings: &dyn Settings) -> String {
    if !is_github(settings) {
        return String::new();
    }
    let rest = github_rest(settings);
    match rest.find('@') {
        Some(at) => rest[at + 1..].trim().to_string(),
        None => String::new(),
    }
}

/// api.github.com unless a GitHub Enterprise Server is configured.
pub fn github_api(settings: &dyn Settings) -> String {
    let mut configured = settings.get("RelayGitHubApi").trim().to_string();
    while configured.ends_with('/') {
        configured.pop();
    }
    if configured.is_empty() {
        "https://api.github.com".into()
    } else {
        configured
    }
}

/// What to call the source in a status line, without the token.
pub fn source_label(settings: &dyn Settings) -> String {
    if !is_github(settings) {
        return url(settings);
    }
    let branch = github_branch(settings);
    if branch.is_empty() {
        format!("github.com/{}", github_owner_repo(settings))
    } else {
        format!("github.com/{} ({branch})", github_owner_repo(settings))
    }
}

/// `<url>?action=X`, whichever way the operator wrote the URL.
pub fn endpoint(settings: &dyn Settings, action: &str) -> String {
    let base = url(settings);
    if base.is_empty() {
        return String::new();
    }
    format!(
        "{base}{}{action}",
        if base.contains('?') {
            "&action="
        } else {
            "?action="
        }
    )
}

// ---- who takes which packs ----

fn same_host(a: &str, b: &str) -> bool {
    qtcompat::compare_case_insensitive(a, b) == std::cmp::Ordering::Equal
}

/// Whether the source names this machine, or has a "*" for every machine.
pub fn source_names_machine(assignments: &JsonObject, me: &str) -> bool {
    assignments.contains("*") || assignments.keys().any(|k| same_host(k, me))
}

/// What the source says this machine should have.
pub fn assigned_packs_for(assignments: &JsonObject, me: &str) -> Vec<String> {
    if assignments.is_empty() {
        return Vec::new();
    }
    let mut mine = assignments
        .iter()
        .find(|(k, _)| same_host(k, me))
        .map(|(_, v)| v.clone());
    if matches!(mine, None | Some(Json::Null)) {
        mine = assignments.get("*").cloned();
    }
    match mine {
        Some(Json::Array(items)) => items
            .iter()
            .map(|v| v.str().to_string().trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// The list a poll uses: the source's answer when it has one, the local setting
/// when it has none or this machine decides for itself. Never silently empty
/// when named with nothing, because empty means every pack.
pub fn packs_for_machine(
    settings: &dyn Settings,
    assignments: &JsonObject,
    me: &str,
) -> Vec<String> {
    if packs_decided_locally(settings) {
        return pack_filter(settings);
    }
    if source_names_machine(assignments, me) {
        let assigned = assigned_packs_for(assignments, me);
        return if assigned.is_empty() {
            vec![NO_PACKS.to_string()]
        } else {
            assigned
        };
    }
    pack_filter(settings)
}

/// The packs `assignments` give this machine.
pub fn assigned_packs(assignments: &JsonObject) -> Vec<String> {
    assigned_packs_for(assignments, &machine_host_name())
}

/// The packs this machine follows: chosen locally or assigned.
pub fn packs_for_this_machine(settings: &dyn Settings, assignments: &JsonObject) -> Vec<String> {
    packs_for_machine(settings, assignments, &machine_host_name())
}

/// Whether `assignments` names this machine.
pub fn source_names_this_machine(assignments: &JsonObject) -> bool {
    source_names_machine(assignments, &machine_host_name())
}

fn contains_case_insensitive(list: &[String], name: &str) -> bool {
    list.iter().any(|l| same_host(l, name))
}

// ---- listings ----

/// The pack a tree path belongs to: its first folder, or empty for a root file
/// and for a folder the repository keeps for itself (.github and the like).
pub fn pack_of_tree_path(path: &str) -> String {
    let Some(slash) = path.find('/') else {
        return String::new();
    };
    if slash == 0 {
        return String::new();
    }
    let pack = &path[..slash];
    if pack.starts_with('.') || !template_packs::is_safe_segment(pack) {
        return String::new();
    }
    pack.to_string()
}

/// The packs in a relay manifest.
pub fn packs_in_manifest(manifest_json: &[u8]) -> Vec<PackListing> {
    let document = qt_json::parse_object(manifest_json);
    document
        .get("packs")
        .items()
        .iter()
        .map(|value| {
            let pack = value.object_or_empty();
            PackListing {
                name: pack.get("name").str().to_string(),
                version: pack.get("version").str().to_string(),
                files: pack.get("files").items().len(),
            }
        })
        .filter(|p| !p.name.is_empty())
        .collect()
}

/// The packs in a GitHub tree listing.
pub fn packs_in_tree(tree_json: &[u8]) -> Vec<PackListing> {
    let mut packs: Vec<PackListing> = Vec::new();
    let document = qt_json::parse_object(tree_json);
    for value in document.get("tree").items() {
        let entry = value.object_or_empty();
        if entry.get("type").str() != "blob" {
            continue;
        }
        let pack = pack_of_tree_path(entry.get("path").str());
        if pack.is_empty() {
            continue;
        }
        match packs.iter_mut().find(|p| p.name == pack) {
            Some(listing) => listing.files += 1,
            None => packs.push(PackListing {
                name: pack,
                version: String::new(),
                files: 1,
            }),
        }
    }
    packs
}

/// One file to fetch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    /// The pack the file is in.
    pub pack: String,
    /// Its path inside the pack.
    pub relative_path: String,
    /// What the listing promised: a plain sha1 from a relay, a Git blob hash
    /// from GitHub. The bytes must match it.
    pub sha1: String,
    /// Its size in bytes.
    pub bytes: i64,
    /// How many times it has been fetched.
    pub attempts: u32,
}

/// What a poll is working through.
#[derive(Clone, Debug, Default)]
struct Poll {
    queue: VecDeque<Wanted>,
    installed: i32,
    failed: i32,
    version_by_pack: BTreeMap<String, String>,
    packs_with_failures: BTreeSet<String>,
    packs_incomplete: BTreeSet<String>,
    deferred: usize,
}

#[derive(Debug, Default)]
struct Status {
    busy: bool,
    ran_at: Option<chrono::DateTime<chrono::Local>>,
    summary: String,
    ok: bool,
    last_report_digest: String,
    last_report_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// A reply reduced to what the client looks at.
struct Reply {
    status: u16,
    body: Vec<u8>,
    error: String,
}

/// The relay client.
#[derive(Clone)]
pub struct RelayClient {
    settings: Arc<dyn Settings>,
    packs: Arc<dyn TemplatePacks>,
    http: reqwest::Client,
    status: Arc<Mutex<Status>>,
    progress: broadcast::Sender<String>,
    version: Arc<Mutex<(String, String)>>,
    timer: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
    host: Arc<String>,
}

impl RelayClient {
    /// A client reading `settings` and installing through `packs`.
    pub fn new(settings: Arc<dyn Settings>, packs: Arc<dyn TemplatePacks>) -> Self {
        Self {
            settings,
            packs,
            http: crate::build_client("Sheets relay", || {
                crate::qnam_sockets(reqwest::Client::builder())
                    .proxy(crate::qt_system_proxy())
                    .read_timeout(Duration::from_millis(TIMEOUT_MS))
            }),
            status: Arc::new(Mutex::new(Status {
                ok: true,
                ..Default::default()
            })),
            progress: broadcast::channel(1024).0,
            version: Arc::new(Mutex::new((String::new(), String::new()))),
            timer: Arc::new(Mutex::new(None)),
            host: Arc::new(machine_host_name()),
        }
    }

    /// Every line this would put in a log.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.progress.subscribe()
    }

    /// What this build calls itself, for the check-in. Empty reports nothing.
    pub fn set_client_version(&self, version: &str, build: &str) {
        *self.version.lock().unwrap() = (version.trim().to_string(), build.trim().to_string());
    }

    /// Whether a poll is running.
    pub fn is_busy(&self) -> bool {
        self.status.lock().unwrap().busy
    }

    /// When the last poll ran.
    pub fn last_run(&self) -> Option<chrono::DateTime<chrono::Local>> {
        self.status.lock().unwrap().ran_at
    }

    /// What the last poll did.
    pub fn last_summary(&self) -> String {
        self.status.lock().unwrap().summary.clone()
    }

    /// Whether the last poll got what it went for.
    pub fn last_check_ok(&self) -> bool {
        self.status.lock().unwrap().ok
    }

    fn say(&self, line: &str) {
        let _ = self.progress.send(line.to_string());
    }

    fn kind(&self) -> &'static str {
        if is_github(&*self.settings) {
            "GitHub"
        } else {
            "Relay"
        }
    }

    /// Starts the poll timer if the relay is configured; safe to call again.
    /// A client just switched on asks once after five seconds.
    pub fn start(&self) {
        self.stop();
        let s = &*self.settings;
        if !is_enabled(s) || url(s).is_empty() || token(s).is_empty() {
            return;
        }
        let client = self.clone();
        let every = Duration::from_secs(poll_minutes(s) as u64 * 60);
        *self.timer.lock().unwrap() = Some(tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(5)).await;
            client.check_now().await;
            loop {
                tokio::time::sleep(every).await;
                client.check_now().await;
            }
        }));
    }

    /// Stops polling.
    pub fn stop(&self) {
        if let Some(task) = self.timer.lock().unwrap().take() {
            task.abort();
        }
    }

    fn request(&self, url: &str) -> reqwest::RequestBuilder {
        self.request_accepting(url, "application/vnd.github+json")
    }

    /// The token and headers each kind of source wants. Accept is set once, as
    /// `setRawHeader` replaces where reqwest's `header` would add a second.
    fn request_accepting(&self, url: &str, accept: &str) -> reqwest::RequestBuilder {
        let s = &*self.settings;
        let builder = self.http.get(url);
        if is_github(s) {
            builder
                .header("Authorization", format!("Bearer {}", token(s)))
                .header("Accept", accept.to_string())
                .header("X-GitHub-Api-Version", "2022-11-28")
                .header("User-Agent", "CasparCG-Client")
        } else {
            builder.header("X-Relay-Token", token(s))
        }
    }

    async fn send(builder: reqwest::RequestBuilder) -> Reply {
        match builder.send().await {
            Ok(reply) => {
                let status = reply.status().as_u16();
                // `errorString()` of an HTTP error: Qt names the URL and the
                // reason; a reply Qt does not count as an error has none.
                let error = if status >= 400 {
                    format!(
                        "Error transferring {} - server replied: {}",
                        reply.url(),
                        crate::net_error::reply_reason(&reply)
                    )
                } else {
                    "Unknown error".to_string()
                };
                match reply.bytes().await {
                    Ok(body) => Reply {
                        status,
                        body: body.to_vec(),
                        error,
                    },
                    Err(e) => Reply {
                        status: 0,
                        body: Vec::new(),
                        error: crate::net_error::reply_error_string(&e),
                    },
                }
            }
            // `reply->errorString()`, as Qt words it.
            Err(e) => Reply {
                status: 0,
                body: Vec::new(),
                error: crate::net_error::reply_error_string(&e),
            },
        }
    }

    /// A poll now. `None` when one is already running or nothing is configured;
    /// otherwise the summary the poll ended with.
    pub async fn check_now(&self) -> Option<String> {
        let s = &*self.settings;
        {
            let mut status = self.status.lock().unwrap();
            if status.busy {
                return None;
            }
            if url(s).is_empty() || token(s).is_empty() {
                drop(status);
                self.say("No address or no token, nothing to poll.");
                return None;
            }
            if self.packs.templates_root().is_empty() {
                drop(status);
                self.say("No template folder is configured on this machine.");
                return None;
            }
            status.busy = true;
        }

        let mut poll = Poll::default();
        let note = match self.fetch_listing().await {
            Err(why) => Some(why),
            Ok(Listing::Relay(manifest)) => self.plan_from(&mut poll, &manifest),
            Ok(Listing::GitHub(tree, assignments)) => {
                self.plan_from_github_tree(&mut poll, &tree, &assignments)
            }
        };
        let note = match note {
            Some(note) => note,
            None => {
                self.fetch_all(&mut poll).await;
                String::new()
            }
        };
        Some(self.done(&poll, &note).await)
    }

    /// The manifest (relay) or the tree plus assignments.json (GitHub), with the
    /// retries a dropped request deserves.
    async fn fetch_listing(&self) -> Result<Listing, String> {
        let s = &*self.settings;
        let github = is_github(s);
        self.say(if github {
            "GitHub: reading the tree"
        } else {
            "Relay: asking what is there"
        });

        let target = if github {
            let branch = github_branch(s);
            let branch = if branch.is_empty() {
                "HEAD".to_string()
            } else {
                branch
            };
            format!(
                "{}/repos/{}/git/trees/{}?recursive=1",
                github_api(s),
                github_owner_repo(s),
                percent_encode(&branch)
            )
        } else {
            endpoint(s, "manifest")
        };

        let mut attempts = 0;
        let reply = loop {
            let reply = Self::send(self.request(&target)).await;
            if reply.status == 200 {
                break reply;
            }
            if worth_retrying(reply.status) && attempts < MAXIMUM_ATTEMPTS {
                attempts += 1;
                let delay = attempts as u64 * 2000;
                self.say(&format!(
                    "Relay: no answer, trying again in {}s",
                    delay / 1000
                ));
                tokio::time::sleep(Duration::from_millis(delay)).await;
                continue;
            }
            return Err(match reply.status {
                401 => "wrong or missing token".into(),
                404 if github => "no such repository or branch, or this token cannot see it".into(),
                403 if github => "refused by GitHub, usually the rate limit".into(),
                _ => format!("could not read the manifest ({})", reply.error),
            });
        };

        if !github {
            return Ok(Listing::Relay(reply.body));
        }

        // A repository keeps its assignments in a file at its root.
        let tree = reply.body;
        let document = qt_json::parse_object(&tree);
        let blob = document.get("tree").items().iter().find_map(|v| {
            let entry = v.object_or_empty();
            (entry.get("type").str() == "blob"
                && entry
                    .get("path")
                    .str()
                    .to_string()
                    .eq_ignore_ascii_case("assignments.json"))
            .then(|| entry.get("sha").str().to_string())
        });

        let mut assignments = JsonObject::new();
        if let Some(sha) = blob {
            let url = format!(
                "{}/repos/{}/git/blobs/{sha}",
                github_api(s),
                github_owner_repo(s)
            );
            let reply =
                Self::send(self.request_accepting(&url, "application/vnd.github.raw")).await;
            if reply.status == 200 {
                match qt_json::document(&reply.body) {
                    Some(Json::Object(o)) => assignments = o,
                    _ => self
                        .say("  assignments.json is not a JSON object; using the local pack list"),
                }
            } else {
                self.say("  could not read assignments.json; using the local pack list");
            }
        }
        Ok(Listing::GitHub(tree, assignments))
    }

    /// Ask the source which packs it has and which it assigns this machine,
    /// installing nothing and leaving the last poll's summary alone.
    pub async fn list_packs(&self) -> Result<PacksListed, String> {
        let s = &*self.settings;
        {
            let mut status = self.status.lock().unwrap();
            if status.busy {
                return Err("a poll is running; try again when it has finished".into());
            }
            if url(s).is_empty() || token(s).is_empty() {
                return Err("no address or no token".into());
            }
            status.busy = true;
        }

        let result = match self.fetch_listing().await {
            Err(why) => Err(why),
            Ok(Listing::Relay(manifest)) => match qt_json::document(&manifest) {
                Some(Json::Object(document)) => Ok((
                    packs_in_manifest(&manifest),
                    document.get("assignments").object_or_empty(),
                )),
                _ => Err("the relay did not answer with a manifest".to_string()),
            },
            Ok(Listing::GitHub(tree, assignments)) => match qt_json::document(&tree) {
                Some(Json::Object(document)) => {
                    if document.get("truncated").bool_or(false) {
                        Err("the repository is too large for one tree listing".to_string())
                    } else {
                        Ok((packs_in_tree(&tree), assignments))
                    }
                }
                _ => Err("GitHub did not answer with a tree".to_string()),
            },
        };

        self.status.lock().unwrap().busy = false;
        match result {
            Err(error) => {
                self.say(&format!(
                    "{}: could not list the packs - {error}",
                    self.kind()
                ));
                Err(error)
            }
            Ok((packs, assignments)) => {
                let named = source_names_machine(&assignments, &self.host);
                let names: Vec<&str> = packs.iter().map(|p| p.name.as_str()).collect();
                self.say(&format!(
                    "{}: {} pack(s) - {}",
                    self.kind(),
                    packs.len(),
                    names.join(", ")
                ));
                Ok(PacksListed {
                    assigned_here: if named {
                        assigned_packs_for(&assignments, &self.host)
                    } else {
                        Vec::new()
                    },
                    source_assigns: named,
                    packs,
                })
            }
        }
    }

    /// What the relay has, minus what this machine already has. `Some(note)` ends
    /// the poll there.
    fn plan_from(&self, poll: &mut Poll, manifest_json: &[u8]) -> Option<String> {
        let document = match qt_json::document(manifest_json) {
            Some(Json::Object(o)) => o,
            _ => return Some("the relay did not answer with a manifest".into()),
        };
        let wanted_packs = packs_for_machine(
            &*self.settings,
            &document.get("assignments").object_or_empty(),
            &self.host,
        );
        let mut skipped = 0;

        for value in document.get("packs").items() {
            let pack = value.object_or_empty();
            let name = pack.get("name").str().to_string();
            if name.is_empty() {
                continue;
            }
            if !wanted_packs.is_empty() && !contains_case_insensitive(&wanted_packs, &name) {
                skipped += 1;
                continue;
            }
            poll.version_by_pack
                .insert(name.clone(), pack.get("version").str().to_string());

            let (described, _) = self.packs.describe_pack(&name);
            let mine: BTreeMap<String, String> = described
                .get("files")
                .items()
                .iter()
                .map(|f| {
                    let f = f.object_or_empty();
                    (
                        f.get("path").str().to_string().replace('\\', "/"),
                        f.get("sha1").str().to_string(),
                    )
                })
                .collect();

            for entry in pack.get("files").items() {
                let file = entry.object_or_empty();
                let path = file.get("path").str().to_string().replace('\\', "/");
                let sha1 = file.get("sha1").str().to_string();
                if path.is_empty() || sha1.is_empty() || template_packs::is_protected(&path) {
                    continue;
                }
                if !template_packs::is_safe_relative_path(&path) {
                    self.say(&format!("  {name} / {path} refused: not a usable path"));
                    continue;
                }
                if mine.get(&path) == Some(&sha1) {
                    continue;
                }
                poll.queue.push_back(Wanted {
                    pack: name.clone(),
                    relative_path: path,
                    sha1,
                    bytes: file.get("bytes").double() as i64,
                    attempts: 0,
                });
            }
        }

        if let Some(note) = self.cap_queue(poll) {
            return Some(note);
        }
        if poll.queue.is_empty() {
            return Some(if skipped > 0 {
                format!("already up to date ({skipped} pack(s) not followed)")
            } else {
                "already up to date".into()
            });
        }
        self.say(&format!("Relay: {} file(s) to fetch", poll.queue.len()));
        None
    }

    /// The same against a GitHub tree, whose digests are Git blob hashes.
    fn plan_from_github_tree(
        &self,
        poll: &mut Poll,
        tree_json: &[u8],
        assignments: &JsonObject,
    ) -> Option<String> {
        let root = match qt_json::document(tree_json) {
            Some(Json::Object(o)) => o,
            _ => return Some("GitHub did not answer with a tree".into()),
        };
        if root.get("truncated").bool_or(false) {
            return Some(
                "the repository is too large for one tree listing, so this cannot tell what is missing".into(),
            );
        }

        let wanted_packs = packs_for_machine(&*self.settings, assignments, &self.host);
        let mut by_pack: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for value in root.get("tree").items() {
            let entry = value.object_or_empty();
            if entry.get("type").str() != "blob" {
                continue;
            }
            let full = entry.get("path").str().to_string();
            let pack = pack_of_tree_path(&full);
            if pack.is_empty() {
                continue;
            }
            let relative = full[pack.len() + 1..].to_string();
            if !wanted_packs.is_empty() && !contains_case_insensitive(&wanted_packs, &pack) {
                continue;
            }
            by_pack
                .entry(pack)
                .or_default()
                .push((relative, entry.get("sha").str().to_string()));
        }
        let skipped = if wanted_packs.is_empty() {
            0
        } else {
            wanted_packs.len() as i64 - by_pack.len() as i64
        };

        for (pack, entries) in &by_pack {
            let mine = self.packs.pack_digests(pack, true);

            // A repository has no pack version, so one is made from what the tree
            // gives: every path and blob hash, sorted, hashed.
            let mut fingerprint: Vec<String> =
                entries.iter().map(|(p, s)| format!("{p}:{s}")).collect();
            fingerprint.sort_by(|a, b| qtcompat::compare_utf16(a, b));
            let digest = hex::encode(Sha1::digest(fingerprint.join("\n").as_bytes()));
            poll.version_by_pack
                .insert(pack.clone(), digest[..12].to_string());

            for (relative, sha) in entries {
                if relative.is_empty() || sha.is_empty() || template_packs::is_protected(relative) {
                    continue;
                }
                if !template_packs::is_safe_relative_path(relative) {
                    self.say(&format!("  {pack} / {relative} refused: not a usable path"));
                    continue;
                }
                if mine.get(relative) == Some(sha) {
                    continue;
                }
                poll.queue.push_back(Wanted {
                    pack: pack.clone(),
                    relative_path: relative.clone(),
                    sha1: sha.clone(),
                    ..Default::default()
                });
            }
        }

        if let Some(note) = self.cap_queue(poll) {
            return Some(note);
        }
        if by_pack.is_empty() {
            return Some(
                "no packs found in the repository. Each folder at its root is one pack.".into(),
            );
        }
        if poll.queue.is_empty() {
            return Some(if skipped > 0 {
                format!("already up to date ({skipped} named pack(s) not in the repository)")
            } else {
                "already up to date".into()
            });
        }
        self.say(&format!("GitHub: {} file(s) to fetch", poll.queue.len()));
        None
    }

    /// Take this poll's batch and leave the rest for the next one.
    fn cap_queue(&self, poll: &mut Poll) -> Option<String> {
        if poll.queue.len() > MAXIMUM_FILES_OFFERED {
            return Some(format!(
                "the source offered {} files, which is more than a set of template packs \
                 should ever be. Check the address and the pack list.",
                poll.queue.len()
            ));
        }
        let per_poll = files_per_poll(&*self.settings);
        if poll.queue.len() <= per_poll {
            return None;
        }
        for wanted in poll.queue.iter().skip(per_poll) {
            poll.packs_incomplete.insert(wanted.pack.clone());
        }
        poll.deferred = poll.queue.len() - per_poll;
        self.say(&format!(
            "  {} files to fetch: taking {per_poll} now, the rest on the next poll",
            poll.queue.len()
        ));
        poll.queue.truncate(per_poll);
        None
    }

    /// One at a time, on purpose: this runs on a machine that may be on air.
    async fn fetch_all(&self, poll: &mut Poll) {
        let s = &*self.settings;
        while let Some(mut wanted) = poll.queue.pop_front() {
            let github = is_github(s);
            loop {
                // By the blob's own hash: the answer cannot be a different file.
                let target = if github {
                    format!(
                        "{}/repos/{}/git/blobs/{}",
                        github_api(s),
                        github_owner_repo(s),
                        wanted.sha1
                    )
                } else {
                    format!(
                        "{}&pack={}&path={}",
                        endpoint(s, "fetch"),
                        percent_encode(&wanted.pack),
                        percent_encoding::utf8_percent_encode(&wanted.relative_path, KEEP_SLASH)
                    )
                };
                let builder = if github {
                    self.request_accepting(&target, "application/vnd.github.raw")
                } else {
                    self.request(&target)
                };
                let reply = Self::send(builder).await;

                if reply.status != 200 {
                    if worth_retrying(reply.status) && wanted.attempts < MAXIMUM_ATTEMPTS {
                        wanted.attempts += 1;
                        let delay = wanted.attempts as u64 * 2000;
                        self.say(&format!(
                            "  {} / {} no answer, trying again in {}s",
                            wanted.pack,
                            wanted.relative_path,
                            delay / 1000
                        ));
                        tokio::time::sleep(Duration::from_millis(delay)).await;
                        continue;
                    }
                    poll.failed += 1;
                    poll.packs_with_failures.insert(wanted.pack.clone());
                    let why = if reply.status == 401 {
                        "wrong or missing token".to_string()
                    } else {
                        reply.error
                    };
                    self.say(&format!(
                        "  {} / {} failed: {why}",
                        wanted.pack, wanted.relative_path
                    ));
                    break;
                }

                let actual = if github {
                    git_blob_sha(&reply.body)
                } else {
                    hex::encode(Sha1::digest(&reply.body))
                };
                if actual != wanted.sha1 {
                    poll.failed += 1;
                    poll.packs_with_failures.insert(wanted.pack.clone());
                    self.say(&format!(
                        "  {} / {} refused: the bytes do not match the digest it was listed with",
                        wanted.pack, wanted.relative_path
                    ));
                    break;
                }

                let (result, error) =
                    self.packs
                        .install_file(&wanted.pack, &wanted.relative_path, &reply.body, "");
                if result == 200 {
                    poll.installed += 1;
                    self.say(&format!(
                        "  {} / {} installed",
                        wanted.pack, wanted.relative_path
                    ));
                } else {
                    poll.failed += 1;
                    poll.packs_with_failures.insert(wanted.pack.clone());
                    self.say(&format!(
                        "  {} / {} failed: {error}",
                        wanted.pack, wanted.relative_path
                    ));
                }
                break;
            }
        }
    }

    async fn done(&self, poll: &Poll, note: &str) -> String {
        let summary = if !note.is_empty() {
            note.to_string()
        } else if poll.failed > 0 {
            format!("{} installed, {} failed", poll.installed, poll.failed)
        } else if poll.deferred > 0 {
            format!(
                "{} file(s) installed, {} still to come - press Check now for the rest",
                poll.installed, poll.deferred
            )
        } else {
            format!("{} file(s) installed", poll.installed)
        };
        {
            let mut status = self.status.lock().unwrap();
            status.busy = false;
            status.ran_at = Some(chrono::Local::now());
            // "Up to date" is a note and still a success.
            status.ok =
                poll.failed == 0 && (note.is_empty() || note.starts_with("already up to date"));
            status.summary = summary.clone();
        }
        self.say(&format!("{}: {summary}", self.kind()));
        self.send_check_in(poll, &summary).await;
        summary
    }

    /// The check-in body before `state` and `heartbeat` are added: nothing in it
    /// is a clock, so identical polls give identical bytes.
    pub fn check_in_body(
        &self,
        version_by_pack: &BTreeMap<String, String>,
        excluded: &BTreeSet<String>,
        summary: &str,
        failed: i32,
        installed: i32,
    ) -> JsonObject {
        let packs: JsonObject = version_by_pack
            .iter()
            .filter(|(pack, _)| !excluded.contains(*pack))
            .map(|(p, v)| (p.clone(), Json::String(v.clone())))
            .collect();
        let mut body = JsonObject::new();
        body.insert("host", Json::from(&*self.host));
        body.insert("os", Json::from(pretty_product_name()));
        body.insert("packs", Json::Object(packs));
        let (version, build) = self.version.lock().unwrap().clone();
        if !version.is_empty() {
            body.insert("version", Json::from(version));
        }
        if !build.is_empty() {
            body.insert("build", Json::from(build));
        }
        body.insert(
            "source",
            Json::from(if is_github(&*self.settings) {
                "github"
            } else {
                "relay"
            }),
        );
        body.insert("result", Json::from(summary));
        body.insert("failed", Json::from(failed));
        body.insert("installed", Json::from(installed));
        body
    }

    async fn send_check_in(&self, poll: &Poll, summary: &str) {
        let s = &*self.settings;
        let target = check_in_target::decide(
            is_github(s),
            &url(s),
            &token(s),
            &check_in_url(s),
            &check_in_token(s),
        );
        if !target.send || poll.version_by_pack.is_empty() {
            return;
        }

        // A pack with a failure, or with files still queued, is left out rather
        // than claimed as current.
        let excluded: BTreeSet<String> = poll
            .packs_with_failures
            .union(&poll.packs_incomplete)
            .cloned()
            .collect();
        let mut body = self.check_in_body(
            &poll.version_by_pack,
            &excluded,
            summary,
            poll.failed,
            poll.installed,
        );
        let payload = qt_json::to_compact(&Json::Object(body.clone()));
        let digest = hex::encode(Md5::digest(payload.as_bytes()));

        let (last_digest, since_last) = {
            let status = self.status.lock().unwrap();
            let since = status
                .last_report_at
                .map(|at| (chrono::Utc::now() - at).num_seconds())
                .unwrap_or(-1);
            (status.last_report_digest.clone(), since)
        };
        let report =
            check_in_target::report_for(&digest, &last_digest, since_last, heartbeat_minutes(s));
        if report == check_in_target::Report::Nothing {
            return;
        }
        body.insert("state", Json::from(&digest));
        body.insert(
            "heartbeat",
            Json::from(report == check_in_target::Report::Heartbeat),
        );

        let sent = self
            .http
            .post(check_in_target::endpoint_for(&target.url))
            .header("X-Relay-Token", target.token)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(qt_json::to_compact(&Json::Object(body)))
            .send()
            .await;
        // Recorded on success only: a report that did not arrive has not been made.
        if let Ok(reply) = sent {
            if reply.status().is_success() {
                let mut status = self.status.lock().unwrap();
                status.last_report_digest = digest;
                status.last_report_at = Some(chrono::Utc::now());
            }
        }
    }

    /// Reach the source and say what it is, writing nothing.
    pub async fn ping(&self) -> String {
        let s = &*self.settings;
        if url(s).is_empty() || token(s).is_empty() {
            self.say("No address or no token.");
            return "No address or no token.".into();
        }
        let github = is_github(s);
        let target = if github {
            format!("{}/repos/{}", github_api(s), github_owner_repo(s))
        } else {
            endpoint(s, "ping")
        };
        let reply = Self::send(self.request(&target)).await;
        let line = if reply.status != 200 {
            let why = match reply.status {
                401 => "the token was refused".to_string(),
                404 if github => "no such repository, or this token cannot see it".into(),
                403 => "refused, which on GitHub usually means the rate limit".into(),
                _ => reply.error,
            };
            format!("Source: {why}")
        } else {
            let info = qt_json::parse_object(&reply.body);
            if github {
                format!(
                    "GitHub: reached {}, default branch {}, {}.",
                    info.get("full_name").str(),
                    info.get("default_branch").str(),
                    if info.get("private").bool_or(false) {
                        "private"
                    } else {
                        "PUBLIC \u{2014} templates here are visible to anyone"
                    }
                )
            } else {
                format!(
                    "Relay: reached \"{}\", {} pack(s) available.",
                    info.get("relay").str(),
                    info.get("packs").int_or(0)
                )
            }
        };
        self.say(&line);
        line
    }

    /// Reach the check-in address with the check-in token and say what answered,
    /// and whether that was good news.
    pub async fn ping_check_in(&self) -> (String, bool) {
        let s = &*self.settings;
        let target = check_in_target::decide(
            is_github(s),
            &url(s),
            &token(s),
            &check_in_url(s),
            &check_in_token(s),
        );
        if !target.send {
            return (target.reason, false);
        }
        let base = target.url.trim();
        let address = format!(
            "{base}{}",
            if base.contains('?') {
                "&action=ping"
            } else {
                "?action=ping"
            }
        );
        let reply = Self::send(self.http.get(address).header("X-Relay-Token", target.token)).await;

        if reply.status == 401 {
            return (
                "The relay refused the token. This needs the relay's \
                 DOWNLOAD_TOKEN - line 60 of relay.php - not the GitHub one."
                    .into(),
                false,
            );
        }
        if reply.status != 200 {
            return (
                if reply.status == 0 {
                    format!("Could not reach it: {}", reply.error)
                } else {
                    format!(
                        "Answered {}, which a relay does not do. Is that the address of relay.php?",
                        reply.status
                    )
                },
                false,
            );
        }
        let info = qt_json::parse_object(&reply.body);
        if !info.contains("relay") {
            return (
                "Something answered, but it is not a relay. Check the address ends in relay.php."
                    .into(),
                false,
            );
        }
        let relay = info.get("relay").str().to_string();
        if info.get("canUpload").bool_or(false) {
            return (
                format!(
                    "Reached \"{relay}\", but that is the UPLOAD token. A venue \
                     should hold the DOWNLOAD_TOKEN - line 60 of relay.php. \
                     Swap it before leaving this machine."
                ),
                false,
            );
        }
        (
            format!(
                "Reached \"{relay}\". Download token accepted. This machine will report as {}.",
                self.host
            ),
            true,
        )
    }
}

enum Listing {
    Relay(Vec<u8>),
    GitHub(Vec<u8>, JsonObject),
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 365): the relay settings readers.
    use super::*;
    use crate::settings::Device;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Map(Mutex<HashMap<String, String>>);

    impl Settings for Map {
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
        fn devices(&self) -> Vec<Device> {
            Vec::new()
        }
    }

    #[test]
    fn relay_settings_are_read_trimmed() {
        let s = Map::default();
        s.set("RelayCheckInToken", "  tok ");
        s.set("RelayToken", " relay ");
        s.set("RelayCheckInUrl", " https://r/x ");
        assert_eq!(check_in_token(&s), "tok");
        assert_eq!(token(&s), "relay");
        assert_eq!(check_in_url(&s), "https://r/x");
    }

    #[test]
    fn heartbeat_is_twelve_hours_unless_set() {
        let s = Map::default();
        assert_eq!(heartbeat_minutes(&s), 720);
        for (value, minutes) in [("30", 30), (" 1 ", 1), ("0", 0), ("-5", 0), ("x", 720)] {
            s.set("RelayCheckInHeartbeat", value);
            assert_eq!(heartbeat_minutes(&s), minutes, "{value:?}");
        }
    }

    #[test]
    fn poll_settings_fall_back_to_their_defaults() {
        let s = Map::default();
        assert_eq!(files_per_poll(&s), DEFAULT_FILES_PER_POLL);
        assert_eq!(poll_minutes(&s), 15);
        assert!(pack_filter(&s).is_empty());
        s.set("RelayFilesPerPoll", " 3 ");
        s.set("RelayPollMinutes", "2");
        s.set("RelayPacks", " A, B ,,C ");
        assert_eq!(files_per_poll(&s), 3);
        assert_eq!(poll_minutes(&s), 2);
        assert_eq!(pack_filter(&s), vec!["A", "B", "C"]);
        for bad in ["0", "-1", "x"] {
            s.set("RelayFilesPerPoll", bad);
            s.set("RelayPollMinutes", bad);
            assert_eq!(files_per_poll(&s), DEFAULT_FILES_PER_POLL);
            assert_eq!(poll_minutes(&s), 15);
        }
        s.set("RelayPacks", "  ");
        assert!(pack_filter(&s).is_empty());
    }

    #[test]
    fn this_machine_is_named_by_its_host_name_or_a_star() {
        let me = machine_host_name();
        let named =
            qt_json::parse_object(format!(r#"{{"{}":["A"]}}"#, me.to_uppercase()).as_bytes());
        assert!(source_names_this_machine(&named));
        let other = qt_json::parse_object(format!(r#"{{"{me}-not":["A"]}}"#).as_bytes());
        assert!(!source_names_this_machine(&other));
    }
}
