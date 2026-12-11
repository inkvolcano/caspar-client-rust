//! Is there a newer build of this client, fetch it, or go back to an older one.
//! Ported from src/Widgets/UpdateDialog.{h,cpp}, without the widgets.
//!
//! Nothing here happens on its own: no poll timer, no startup check, no
//! automatic install. The operator presses Check, chooses a build, presses
//! Download; a download is verified against the release's own SHA256SUMS.txt
//! as it arrives and thrown away whole if it does not match. Installing hands
//! over to a script that waits for the client to exit (Windows only, as in the
//! original).
//!
//! Each network step is split in three so a UI can run the middle on a
//! runtime and keep drawing: `begin_*` (on the state, no I/O), a job's
//! `run()` (owned, async, no access to the state) and `finish_*` (on the
//! state again). [`ClientUpdater::check`] and [`ClientUpdater::download`] chain
//! the three for callers that can simply wait.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::host::Settings;
use crate::http::{self, Http, Request};
use crate::json::{json_array, json_bool, json_str};
use crate::platform;
use crate::scripts::{self, ScriptPaths};
use caspar_common::client_release::{self as cr, Direction, Version};

/// Enough to show every build a venue could plausibly want back.
pub const RELEASES_LISTED: u32 = 50;

/// One line of the dialog's result label.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// The text.
    pub text: String,
    /// Whether it reports a problem (shown in red).
    pub problem: bool,
}

/// What the running binary is, and where it is. `UpdaterEnv::current` reads
/// it from the process; tests build one by hand.
#[derive(Clone, Debug)]
pub struct UpdaterEnv {
    /// `QCoreApplication::applicationDirPath()`, `/`-separated.
    pub app_dir: String,
    /// `QCoreApplication::applicationFilePath()`.
    pub app_exe: String,
    /// `QDir::homePath()`.
    pub home: String,
    /// `MAJOR_VERSION`, `MINOR_VERSION`, `REVISION_VERSION`, `DEV_BUILD_ID`.
    pub version: (i32, i32, i32, i32),
    /// `ClientRelease::platformKey()`.
    pub platform: String,
    /// Install and Put Back are offered on Windows only.
    pub can_install: bool,
}

impl UpdaterEnv {
    /// This process's places, for a build of `version`.
    pub fn current(version: (i32, i32, i32, i32)) -> Self {
        UpdaterEnv {
            app_dir: platform::application_dir_path(),
            app_exe: platform::application_file_path(),
            home: platform::home_path(),
            version,
            platform: cr::platform_key().to_string(),
            can_install: cfg!(windows),
        }
    }

    /// `UpdateDialog::runningVersionText()`.
    pub fn running_version_text(&self) -> String {
        let (major, minor, revision, build) = self.version;
        format!("{major}.{minor}.{revision} build {build}")
    }

    /// Beside the application, created if missing.
    pub fn staging_folder(&self) -> String {
        let folder = platform::file_path(&self.app_dir, "updates");
        let _ = std::fs::create_dir_all(&folder);
        folder
    }

    /// Where the client opens its settings database.
    pub fn database_file(&self) -> String {
        format!("{}/.CasparCG/Client/Database.s3db", self.home)
    }
}

/// One published build that can be installed here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The repository it was published in.
    pub source: String,
    /// The release tag.
    pub tag: String,
    /// The version the tag names.
    pub version: Version,
    /// The package's file name.
    pub asset_name: String,
    /// Where the package downloads from.
    pub asset_url: String,
    /// Where its checksums file downloads from.
    pub sums_url: String,
    /// The release notes, Markdown.
    pub notes: String,
}

/// A question to put to the operator before closing the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    /// The dialog title.
    pub title: String,
    /// The question.
    pub text: String,
    /// The detail text.
    pub informative: String,
    /// The OK button's label.
    pub ok_label: String,
}

/// Which buttons may be pressed: `UpdateDialog::setBusy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buttons {
    /// Check for Updates.
    pub check: bool,
    /// Download.
    pub download: bool,
    /// The build list.
    pub version_list: bool,
    /// Install.
    pub install: bool,
    /// Put Back Previous.
    pub previous: bool,
    /// Show in Folder.
    pub reveal: bool,
    /// Install and Put Back are hidden where they cannot work.
    pub install_visible: bool,
}

/// Check for Updates (`ClientUpdater`): finding, downloading, verifying and installing client builds, without the dialog.
pub struct ClientUpdater {
    /// Where the running client is.
    pub env: UpdaterEnv,
    settings: Arc<dyn Settings>,
    http: Arc<dyn Http>,

    /// The builds offered, newest first.
    pub offers: Vec<Offer>,
    /// The labels of the build list, one per offer.
    pub labels: Vec<String>,
    /// The build chosen in the list.
    pub chosen: Option<usize>,

    found_tag: String,
    asset_name: String,
    asset_url: String,
    sums_url: String,
    expected_sha: String,
    download_allowed: bool,

    downloaded_path: String,
    downloaded_tag: String,
    downloaded_sha: String,

    /// The result line.
    pub said: Said,
    /// The notes shown under the list, Markdown; None hides the box.
    pub notes: Option<String>,
    /// The Download button's text.
    pub download_label: String,
    reveal_enabled: bool,
    /// A check or download is running.
    pub busy: bool,
    /// Download progress, 0..=100, while a download runs.
    pub progress: Option<u8>,
}

fn json_headers(request: Request, token: &str) -> Request {
    let request = request
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "CasparCG-Client");
    if token.is_empty() {
        request
    } else {
        request.header("Authorization", format!("Bearer {token}"))
    }
}

fn octet_headers(request: Request, token: &str) -> Request {
    let request = request
        .header("Accept", "application/octet-stream")
        .header("User-Agent", "CasparCG-Client");
    if token.is_empty() {
        request
    } else {
        request.header("Authorization", format!("Bearer {token}"))
    }
}

/// `UpdateDialog::source()`: a stored value only if it is on the allowlist.
/// The preferred source: asked first, and the one a build published in more
/// than one place is taken from.
pub fn source(settings: &dyn Settings) -> String {
    let stored = settings.get("UpdateSource").trim().to_string();
    if !stored.is_empty() && cr::is_allowed_source(&stored) {
        return cr::normalise_source(&stored);
    }
    cr::default_source().to_string()
}

/// Every source a check asks: the preferred one, then the rest this build
/// was compiled with.
pub fn sources(settings: &dyn Settings) -> Vec<String> {
    let first = source(settings);
    let mut all = vec![first.clone()];
    all.extend(
        cr::allowed_sources()
            .into_iter()
            .filter(|s| qtcompat::compare_case_insensitive(s, &first) != std::cmp::Ordering::Equal)
            .map(str::to_string),
    );
    all
}

/// Whether a stored source is being ignored for not being on the allowlist.
///
/// The C++ client's own repository is never counted: a venue upgraded from
/// the C++ client may have it stored, and a build compiled to ask somewhere
/// else reads it as no preference rather than warning at every check. The row
/// is left as it is, so the C++ client still reads it after a rollback.
pub fn source_was_overridden(settings: &dyn Settings) -> bool {
    let stored = settings.get("UpdateSource").trim().to_string();
    !stored.is_empty()
        && !cr::is_allowed_source(&stored)
        && !cr::is_allowed_source_in(&stored, &[cr::ORIGINAL_SOURCE])
}

/// The `UpdateToken` setting, trimmed: a token for a private release source.
pub fn token(settings: &dyn Settings) -> String {
    settings.get("UpdateToken").trim().to_string()
}

/// github.com unless a GitHub Enterprise Server is configured: the setting the
/// template route uses.
pub fn api_base(settings: &dyn Settings) -> String {
    let configured = settings.get("RelayGitHubApi").trim().to_string();
    if configured.is_empty() {
        "https://api.github.com".to_string()
    } else {
        configured
    }
}

/// Hashes a file in 4 MB pieces, so a package is never in memory whole.
pub fn sha256_of_file(path: &str) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 4 * 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(hex::encode(hash.finalize()))
}

/// The release list requests, one per source, owned so they can run off the
/// UI.
pub struct CheckJob {
    http: Arc<dyn Http>,
    requests: Vec<(String, Request)>,
}

/// What each source answered, in the order asked.
pub struct CheckReply {
    /// (source, reply) pairs.
    pub replies: Vec<(String, http::Reply)>,
}

impl CheckJob {
    /// Sends every request and reads the whole replies.
    pub async fn run(self) -> CheckReply {
        let mut replies = Vec::with_capacity(self.requests.len());
        for (source, request) in self.requests {
            replies.push((source, http::fetch(self.http.as_ref(), request).await));
        }
        CheckReply { replies }
    }
}

/// The checksums and package downloads, owned.
pub struct DownloadJob {
    http: Arc<dyn Http>,
    token: String,
    sums_url: String,
    asset_url: String,
    asset_name: String,
    staging: String,
    tag: String,
    cancel: Arc<AtomicBool>,
}

/// Said on the way, for a dialog to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobEvent {
    /// A line for the result label.
    Say(String),
    /// Download progress, 0 to 100.
    Percent(u8),
}

/// How a download ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadOutcome {
    /// Verified, renamed into place and recorded.
    Verified {
        /// The package on disk.
        path: String,
        /// The release tag.
        tag: String,
        /// The package's SHA-256, hex.
        sha: String,
    },
    /// Why the download was not kept.
    Problem(String),
}

/// How soon a canceled download notices while it waits on the network.
const CANCEL_POLL: std::time::Duration = std::time::Duration::from_millis(50);

/// A part file name no other download in this process has, so a canceled
/// job that is still cleaning up never removes the next job's part file.
fn unique_part_path(final_path: &str) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    format!("{final_path}.{}-{n}.part", std::process::id())
}

impl DownloadJob {
    /// Stops the download, as closing the original's dialog aborts its reply
    /// (the dialog owns the `QNetworkAccessManager`). What arrived is thrown
    /// away and nothing is recorded.
    pub fn canceller(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    fn canceled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Resolves once the job is canceled, so a stalled request or body can be
    /// raced against it: QNetworkReply::abort() does not wait for the server.
    async fn until_canceled(&self) {
        while !self.canceled() {
            tokio::time::sleep(CANCEL_POLL).await;
        }
    }

    fn canceled_outcome() -> DownloadOutcome {
        DownloadOutcome::Problem(format!("The download failed: {}", http::OPERATION_CANCELED))
    }

    /// Fetches SHA256SUMS.txt, then the package into a `.part` file hashed as
    /// it arrives. `event` hears what the dialog would say on the way, and the
    /// percentage when the size is known.
    pub async fn run(self, event: impl Fn(JobEvent) + Send) -> DownloadOutcome {
        // The checksums first: without an entry there is nothing to verify
        // against, and nothing is downloaded.
        let sums = tokio::select! {
            sums = http::fetch(
                self.http.as_ref(),
                octet_headers(Request::get(&self.sums_url), &self.token),
            ) => sums,
            () = self.until_canceled() => return Self::canceled_outcome(),
        };
        if let Some(error) = sums.error {
            return DownloadOutcome::Problem(format!("Could not fetch the checksums: {error}"));
        }

        let Some(expected) = cr::sha256_for(&self.asset_name, &String::from_utf8_lossy(&sums.body))
        else {
            return DownloadOutcome::Problem(format!(
                "The checksums file has no usable entry for {}, so there is nothing to verify against.",
                self.asset_name
            ));
        };

        // A file name from the API is used as a file name here, so it is held
        // to the same rule as a record read back from disk.
        if !cr::is_plain_file_name(&self.asset_name) {
            return DownloadOutcome::Problem(
                "The release names its package in a way that is not a plain file name, so it is not downloaded."
                    .to_string(),
            );
        }

        if self.canceled() {
            return Self::canceled_outcome();
        }

        event(JobEvent::Say(format!("Downloading {}...", self.asset_name)));

        let final_path = platform::file_path(&self.staging, &self.asset_name);
        let part_path = unique_part_path(&final_path);
        let mut part = match std::fs::File::create(&part_path) {
            Ok(file) => file,
            Err(_) => {
                return DownloadOutcome::Problem(format!("Could not write to {}", self.staging))
            }
        };

        let request = octet_headers(Request::get(&self.asset_url), &self.token);
        let mut hash = Sha256::new();
        let mut written = true;
        let mut error: Option<String> = None;

        let sent = tokio::select! {
            sent = self.http.send(request) => sent,
            () = self.until_canceled() => Err(http::OPERATION_CANCELED.to_string()),
        };
        match sent {
            Err(e) => error = Some(e),
            Ok(mut response) => {
                let total = response.content_length.unwrap_or(0);
                let mut received: u64 = 0;
                loop {
                    if self.canceled() {
                        error = Some(http::OPERATION_CANCELED.to_string());
                        break;
                    }
                    let next = tokio::select! {
                        next = http::next_chunk(&mut response.body, None) => next,
                        () = self.until_canceled() => Err(http::OPERATION_CANCELED.to_string()),
                    };
                    match next {
                        Ok(Some(chunk)) => {
                            received += chunk.len() as u64;
                            hash.update(&chunk);
                            if part.write_all(&chunk).is_err() {
                                // reply->abort(): the request ends as canceled.
                                written = false;
                                error = Some(http::OPERATION_CANCELED.to_string());
                                break;
                            }
                            if let Some(percent) = (received * 100).checked_div(total) {
                                event(JobEvent::Percent(percent as u8));
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            error = Some(e);
                            break;
                        }
                    }
                }
                if error.is_none() && response.status >= 400 {
                    error = Some(http::qt_http_error(&self.asset_url, &response.reason));
                }
            }
        }

        if part.flush().is_err() {
            written = false;
        }
        drop(part);

        if error.is_some() || !written {
            let _ = std::fs::remove_file(&part_path);
            return DownloadOutcome::Problem(if written {
                format!("The download failed: {}", error.unwrap_or_default())
            } else {
                format!("The download could not be written to {}", self.staging)
            });
        }

        let actual = hex::encode(hash.finalize());
        if actual != expected {
            let _ = std::fs::remove_file(&part_path);
            return DownloadOutcome::Problem(
                "The download does not match the checksum the release published, so it has been thrown away. Nothing was kept."
                    .to_string(),
            );
        }

        let _ = std::fs::remove_file(&final_path);
        if std::fs::rename(&part_path, &final_path).is_err() {
            let _ = std::fs::remove_file(&part_path);
            return DownloadOutcome::Problem(format!(
                "Verified, but could not be put in place in {}",
                self.staging
            ));
        }

        // Remembered, so closing the window does not lose it.
        let record = cr::DownloadRecord {
            valid: true,
            tag: self.tag.clone(),
            asset: self.asset_name.clone(),
            sha256: actual.clone(),
            size: std::fs::metadata(&final_path)
                .map(|m| m.len() as i64)
                .unwrap_or(-1),
            when: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        };
        let _ = std::fs::write(
            platform::file_path(&self.staging, cr::record_file_name()),
            cr::record_text(&record),
        );

        DownloadOutcome::Verified {
            path: final_path,
            tag: self.tag,
            sha: actual,
        }
    }
}

impl ClientUpdater {
    /// Opening the dialog: the greeting, then a download waiting to be
    /// installed, if there is one.
    pub fn new(env: UpdaterEnv, settings: Arc<dyn Settings>, http: Arc<dyn Http>) -> Self {
        let mut updater = ClientUpdater {
            env,
            settings,
            http,
            offers: Vec::new(),
            labels: Vec::new(),
            chosen: None,
            found_tag: String::new(),
            asset_name: String::new(),
            asset_url: String::new(),
            sums_url: String::new(),
            expected_sha: String::new(),
            download_allowed: false,
            downloaded_path: String::new(),
            downloaded_tag: String::new(),
            downloaded_sha: String::new(),
            said: Said::default(),
            notes: None,
            download_label: "Download".to_string(),
            reveal_enabled: false,
            busy: false,
            progress: None,
        };

        if source_was_overridden(updater.settings.as_ref()) {
            // Cleared rather than warned about at every opening: the C++
            // client ignores such a row too, so nothing reads it.
            updater.settings.set("UpdateSource", "");
            updater.say(
                "A different update source was configured, and has been cleared: builds are only accepted from the repositories this build names.",
                true,
            );
        } else {
            updater.say("Nothing has been checked yet.", false);
        }

        updater.restore_downloaded();
        updater
    }

    /// The release source in use (`UpdateSource`, or the default when not allowed).
    pub fn source(&self) -> String {
        source(self.settings.as_ref())
    }

    /// What the dialog's Source line says: where the chosen build was
    /// published, or before a check every repository that will be asked.
    pub fn shown_source(&self) -> String {
        match self.chosen.and_then(|i| self.offers.get(i)) {
            Some(offer) => offer.source.clone(),
            None => sources(self.settings.as_ref()).join(", "),
        }
    }

    /// The running build's version.
    pub fn running(&self) -> Version {
        cr::parse(&self.env.running_version_text())
    }

    /// The tooltip of the release source field.
    pub fn source_tooltip() -> &'static str {
        "Fixed in this build. A build is a program that runs on this machine, so where one may come from is not a setting."
    }

    fn say(&mut self, text: impl Into<String>, problem: bool) {
        self.said = Said {
            text: text.into(),
            problem,
        };
    }

    /// Which buttons may be pressed now.
    pub fn buttons(&self) -> Buttons {
        let busy = self.busy;
        Buttons {
            check: !busy && !self.source().is_empty(),
            download: !busy && self.download_allowed,
            version_list: !busy && !self.offers.is_empty(),
            install: !busy && !self.downloaded_path.is_empty(),
            previous: !busy && self.has_previous_build(),
            reveal: self.reveal_enabled,
            install_visible: self.env.can_install,
        }
    }

    // ---- what was already here ---------------------------------------------

    /// A package downloaded and verified before this window was opened.
    pub fn restore_downloaded(&mut self) {
        let folder = self.env.staging_folder();

        // A download this window never finished leaves only a part file.
        if let Ok(entries) = std::fs::read_dir(&folder) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".part") && !name.starts_with('.') && entry.path().is_file() {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }

        let Ok(bytes) = std::fs::read(platform::file_path(&folder, cr::record_file_name())) else {
            return;
        };
        let record = cr::parse_record(&String::from_utf8_lossy(&bytes));
        if !record.valid {
            return;
        }

        let path = platform::file_path(&folder, &record.asset);
        match std::fs::metadata(&path) {
            Ok(meta) if meta.len() as i64 == record.size => {}
            _ => return,
        }

        let version = cr::parse(&record.tag);
        let running = self.running();
        let direction = cr::direction_of(&version, &running);

        self.reveal_enabled = true;

        if direction == Direction::Same {
            self.say(
                format!(
                    "The build downloaded earlier, {}, is the one running now.",
                    cr::describe(&version)
                ),
                false,
            );
            return;
        }

        self.downloaded_path = path;
        self.downloaded_tag = record.tag.clone();
        self.downloaded_sha = record.sha256.clone();

        let on = if record.when.is_empty() {
            String::new()
        } else {
            format!(" on {}", record.when)
        };

        if !self.env.can_install {
            self.say(
                format!(
                    "{} was downloaded and verified{}, and has not been installed. Installing from this window works on Windows only, for now: press Show Download and install it by hand.",
                    cr::describe(&version),
                    on
                ),
                false,
            );
            return;
        }

        self.say(
            format!(
                "{} was downloaded and verified{}, and has not been installed. Install and Restart puts it in place{}; it is checked again first.",
                cr::describe(&version),
                on,
                if direction == Direction::Rollback {
                    " - an older build than this one"
                } else {
                    ""
                }
            ),
            false,
        );
    }

    /// Hashes the downloaded package again. Err is the reason it will not be
    /// installed.
    pub fn verify_downloaded(&self) -> Result<(), String> {
        match sha256_of_file(&self.downloaded_path) {
            Err(_) => Err("The downloaded package is gone. Download it again.".to_string()),
            Ok(actual) if actual != self.downloaded_sha => Err(
                "The downloaded package has changed since it was verified, so it will not be installed. Download it again."
                    .to_string(),
            ),
            Ok(_) => Ok(()),
        }
    }

    /// The verified package, once downloaded; empty before.
    pub fn downloaded_path(&self) -> &str {
        &self.downloaded_path
    }

    // ---- which builds are there ---------------------------------------------

    /// Starts a check: clears the list and returns the request to run off the UI.
    pub fn begin_check(&mut self) -> CheckJob {
        self.offers.clear();
        self.labels.clear();
        self.chosen = None;
        self.found_tag.clear();
        self.asset_name.clear();
        self.asset_url.clear();
        self.sums_url.clear();
        self.expected_sha.clear();
        self.download_allowed = false;
        self.notes = None;
        self.busy = true;
        self.progress = None;
        let sources = sources(self.settings.as_ref());
        self.say(format!("Asking {}...", sources.join(" and ")), false);

        let base = api_base(self.settings.as_ref());
        let token = token(self.settings.as_ref());
        let requests = sources
            .into_iter()
            .map(|source| {
                let url = format!("{base}/repos/{source}/releases?per_page={RELEASES_LISTED}");
                (source, json_headers(Request::get(url), &token))
            })
            .collect();
        CheckJob {
            http: self.http.clone(),
            requests,
        }
    }

    /// Every source's answer, merged. A source that cannot be reached, or has
    /// published nothing, is only reported when no other source has a build:
    /// while releases move from one repository to the other, one of them is
    /// expected to be empty or missing.
    pub fn finish_check(&mut self, reply: CheckReply) {
        self.busy = false;

        let mut first_error: Option<http::Reply> = None;
        let mut releases: Vec<(String, Value)> = Vec::new();
        for (source, reply) in reply.replies {
            if reply.error.is_some() {
                first_error.get_or_insert(reply);
                continue;
            }
            let document: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
            if let Value::Array(list) = document {
                releases.extend(list.into_iter().map(|r| (source.clone(), r)));
            }
        }

        if releases.is_empty() {
            match first_error {
                Some(reply) => {
                    let error = reply.error.unwrap_or_default();
                    match reply.status {
                        404 => self.say(
                            "No such repository, or it is private and needs a token.",
                            true,
                        ),
                        401 | 403 => self.say(
                            "The token was refused. It needs read access to that repository.",
                            true,
                        ),
                        _ => self.say(format!("Could not reach it: {error}"), true),
                    }
                }
                None => self.say("That repository has published no releases yet.", true),
            }
            return;
        }

        let running = self.running();
        let mut without_package = 0;

        for (source, release) in &releases {
            // A draft is not published and a pre-release is not something to
            // offer a venue, in either direction.
            if json_bool(release, "draft") || json_bool(release, "prerelease") {
                continue;
            }

            let tag = json_str(release, "tag_name").to_string();
            let version = cr::parse(&tag);
            if !version.valid {
                continue;
            }

            let assets = json_array(release, "assets");
            let names: Vec<String> = assets
                .iter()
                .map(|a| json_str(a, "name").to_string())
                .collect();
            let Some(wanted) = cr::asset_for(&self.env.platform, &names) else {
                without_package += 1;
                continue;
            };

            // Published in two places: the preferred source's copy, which
            // came first, is the one offered.
            if self.offers.iter().any(|o| o.tag.eq_ignore_ascii_case(&tag)) {
                continue;
            }

            let mut offer = Offer {
                source: source.clone(),
                tag,
                version,
                asset_name: String::new(),
                asset_url: String::new(),
                sums_url: String::new(),
                notes: String::new(),
            };
            for asset in assets {
                let name = json_str(asset, "name");
                if name == wanted {
                    offer.asset_name = name.to_string();
                    offer.asset_url = json_str(asset, "url").to_string();
                }
                // What makes the download verifiable.
                if name.eq_ignore_ascii_case("SHA256SUMS.txt") {
                    offer.sums_url = json_str(asset, "url").to_string();
                }
            }
            offer.notes = json_str(release, "body").to_string();
            self.offers.push(offer);
        }

        // Newest first, whatever order the API used: std::stable_sort with
        // isNewer as "less than".
        self.offers.sort_by(|a, b| {
            if cr::is_newer(&a.version, &b.version) {
                std::cmp::Ordering::Less
            } else if cr::is_newer(&b.version, &a.version) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });

        if self.offers.is_empty() {
            if without_package > 0 {
                self.say(
                    format!(
                        "Nothing published there has a package for {}.",
                        self.env.platform
                    ),
                    true,
                );
            } else {
                self.say("No release there has a version this understands.", true);
            }
            return;
        }

        self.labels = self
            .offers
            .iter()
            .enumerate()
            .map(|(i, offer)| cr::choice_label(&offer.version, &running, i == 0))
            .collect();
        self.choose(0);
    }

    /// Check Now, waited for.
    pub async fn check(&mut self) {
        let job = self.begin_check();
        let reply = job.run().await;
        self.finish_check(reply);
    }

    /// A build chosen in the list.
    pub fn choose(&mut self, index: usize) {
        self.found_tag.clear();
        self.asset_name.clear();
        self.asset_url.clear();
        self.sums_url.clear();
        self.expected_sha.clear();
        self.download_allowed = false;
        self.notes = None;
        self.download_label = "Download".to_string();

        let Some(offer) = self.offers.get(index).cloned() else {
            self.chosen = None;
            self.busy = false;
            return;
        };
        self.chosen = Some(index);

        let running = self.running();
        let direction = cr::direction_of(&offer.version, &running);

        self.found_tag = offer.tag.clone();
        self.asset_name = offer.asset_name.clone();
        self.asset_url = offer.asset_url.clone();
        self.sums_url = offer.sums_url.clone();

        let published: Vec<cr::PublishedNotes> = self
            .offers
            .iter()
            .map(|o| cr::PublishedNotes {
                version: o.version.clone(),
                notes: o.notes.clone(),
            })
            .collect();
        let mut shown = cr::whats_new_since(&published, &offer.version, &running);
        if !shown.is_empty() {
            shown = format!("# What's new\n\n{shown}");
        } else {
            shown = offer.notes.clone();
        }
        if !shown.trim().is_empty() {
            self.notes = Some(shown);
        }

        let newest = index == 0;
        match direction {
            Direction::Same => {
                let text = if newest {
                    format!(
                        "Up to date. {} is the newest published build. Choose an older one in the list to roll back.",
                        cr::describe(&running)
                    )
                } else {
                    format!("{} is the build running now.", cr::describe(&running))
                };
                self.say(text, false);
            }
            Direction::Upgrade => {
                self.download_allowed = true;
                self.say(
                    format!(
                        "{} is available. You are on {}.",
                        cr::describe(&offer.version),
                        cr::describe(&running)
                    ),
                    false,
                );
            }
            Direction::Rollback => {
                self.download_allowed = true;
                self.download_label = "Download to Roll Back".to_string();
                self.say(
                    format!(
                        "{} is older than the build running now, {}. Installing it rolls this machine back; settings added since stay in the database and the older build ignores them.",
                        cr::describe(&offer.version),
                        cr::describe(&running)
                    ),
                    false,
                );
            }
            Direction::Unknown => {
                self.say(
                    "That build's version is not understood, so it is not offered.",
                    true,
                );
            }
        }

        self.busy = false;
    }

    // ---- fetch it -------------------------------------------------------------

    /// None when there is nothing to download, or it was refused (said why).
    pub fn begin_download(&mut self) -> Option<DownloadJob> {
        if self.asset_url.is_empty() {
            return None;
        }
        if self.sums_url.is_empty() {
            self.say(
                "That release publishes no SHA256SUMS.txt, so the download cannot be verified. Refusing rather than installing on trust.",
                true,
            );
            return None;
        }

        self.busy = true;
        self.progress = Some(0);
        self.say("Fetching the checksums...", false);

        Some(DownloadJob {
            http: self.http.clone(),
            token: token(self.settings.as_ref()),
            sums_url: self.sums_url.clone(),
            asset_url: self.asset_url.clone(),
            asset_name: self.asset_name.clone(),
            staging: self.env.staging_folder(),
            tag: self.found_tag.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
        })
    }

    /// What a running download said, applied.
    pub fn apply(&mut self, event: JobEvent) {
        match event {
            JobEvent::Say(text) => self.say(text, false),
            JobEvent::Percent(p) => self.progress = Some(p),
        }
    }

    /// Takes the result of a download.
    pub fn finish_download(&mut self, outcome: DownloadOutcome) {
        self.busy = false;
        self.progress = None;

        let (path, tag, sha) = match outcome {
            DownloadOutcome::Problem(problem) => {
                self.say(problem, true);
                return;
            }
            DownloadOutcome::Verified { path, tag, sha } => (path, tag, sha),
        };

        self.expected_sha = sha.clone();
        self.downloaded_path = path;
        self.downloaded_tag = tag;
        self.downloaded_sha = sha;
        self.reveal_enabled = true;

        let staging = self.env.staging_folder();
        if !self.env.can_install {
            self.say(
                format!(
                    "Downloaded and verified.\n\nInstalling from this window works on Windows only, for now. Install it by hand from {staging}."
                ),
                false,
            );
            return;
        }

        self.say(
            format!(
                "Downloaded and verified.\n\nInstall and Restart will close the client, put it in place and start it again. It stays ready if this window is closed. Or unpack it yourself from {staging} - the contents of the folder inside the zip, not the folder."
            ),
            false,
        );
    }

    /// Download, waited for.
    pub async fn download(&mut self) {
        if let Some(job) = self.begin_download() {
            let outcome = job.run(|_| {}).await;
            self.finish_download(outcome);
        }
    }

    // ---- put it in place --------------------------------------------------------

    fn script_paths(&self, script_name: &str) -> ScriptPaths {
        let staging = self.env.staging_folder();
        ScriptPaths {
            install_dir: platform::to_native_separators(&self.env.app_dir),
            zip: platform::to_native_separators(&self.downloaded_path),
            folder: platform::to_native_separators(&staging),
            exe: platform::to_native_separators(&self.env.app_exe),
            script_path: platform::to_native_separators(&platform::file_path(
                &staging,
                script_name,
            )),
            running_version: self.env.running_version_text(),
            database_file: platform::to_native_separators(&self.env.database_file()),
        }
    }

    fn is_rollback_download(&self) -> bool {
        cr::direction_of(&cr::parse(&self.downloaded_tag), &self.running()) == Direction::Rollback
    }

    /// Install and Restart, up to the question. None when there is nothing to
    /// install, or the package failed its second check (said why).
    pub fn prepare_install(&mut self) -> Option<Confirm> {
        if self.downloaded_path.is_empty() {
            return None;
        }

        // Checked again: the file has been sitting in a folder since.
        if let Err(problem) = self.verify_downloaded() {
            self.say(problem, true);
            self.downloaded_path.clear();
            self.busy = false;
            return None;
        }

        let target = platform::to_native_separators(&self.env.app_dir);
        let version = cr::parse(&self.downloaded_tag);
        let rollback = self.is_rollback_download();
        let described = cr::describe(&version);

        Some(Confirm {
            title: if rollback {
                "Roll back and restart"
            } else {
                "Install and restart"
            }
            .to_string(),
            text: if rollback {
                format!("Close the client and roll back to {described}?")
            } else {
                format!("Close the client and install {described}?")
            },
            informative: format!(
                "The client will close, {described} will be copied over\n{target}\nand the client will start again.\n\nThe build you are running now is kept, so Put Back Previous Build\ncan return to it, and so can a copy that fails.{}\n\nDo not do this during a show.",
                if rollback {
                    "\n\nThe older build opens the same settings. Settings added by newer\nbuilds stay in the database and are ignored by it; a copy of the\ndatabase as it is now is kept beside the replaced build."
                } else {
                    ""
                }
            ),
            ok_label: if rollback {
                "Close and roll back"
            } else {
                "Close and install"
            }
            .to_string(),
        })
    }

    /// Writes the updater and starts it detached. True means the client should
    /// quit now so the script can do its work.
    pub fn start_install(&mut self) -> bool {
        let paths = self.script_paths("apply-update.cmd");
        let script = platform::file_path(&self.env.staging_folder(), "apply-update.cmd");
        if std::fs::write(
            &script,
            scripts::to_cmd_file(&scripts::updater_script(&paths)),
        )
        .is_err()
        {
            self.say(
                format!("Could not write the updater to {}", paths.folder),
                true,
            );
            return false;
        }

        if !platform::start_detached(
            "cmd.exe",
            &["/c".to_string(), platform::to_native_separators(&script)],
            None,
        ) {
            self.say(
                format!(
                    "Could not start the updater. The package is still in {} and can be unpacked over the installation by hand.",
                    self.env.staging_folder()
                ),
                true,
            );
            return false;
        }

        // Installed, or about to be: the record no longer describes something
        // waiting.
        let _ = std::fs::remove_file(platform::file_path(
            &self.env.staging_folder(),
            cr::record_file_name(),
        ));
        true
    }

    /// The text the updater would be written with: what Install and Restart
    /// runs, for anybody who wants to read it first.
    pub fn updater_script_text(&self) -> String {
        scripts::updater_script(&self.script_paths("apply-update.cmd"))
    }

    /// The text of the script that puts the previous build back.
    pub fn restore_script_text(&self) -> String {
        scripts::restore_script(&self.script_paths("restore-previous.cmd"))
    }

    // ---- the build the last install replaced ------------------------------------

    /// Whether an earlier install left a previous build to put back.
    pub fn has_previous_build(&self) -> bool {
        platform::exists(&platform::file_path(
            &self.env.staging_folder(),
            "previous/casparcg-client.exe",
        ))
    }

    /// Names the previous build, or empty when there is none.
    pub fn previous_build_text(&self) -> String {
        if !self.has_previous_build() {
            return String::new();
        }
        let marker = platform::file_path(
            &self.env.staging_folder(),
            &format!("previous/{}", cr::backup_marker_name()),
        );
        if let Ok(bytes) = std::fs::read(marker) {
            let version = cr::parse(String::from_utf8_lossy(&bytes).trim());
            if version.valid {
                return cr::describe(&version);
            }
        }
        "an earlier build (its version was not recorded)".to_string()
    }

    /// Put Back Previous's tooltip.
    pub fn previous_tooltip(&self) -> String {
        let previous = self.previous_build_text();
        if previous.is_empty() {
            "Nothing to put back yet. Every install keeps the build it replaces, and this\nputs that one back without a download.".to_string()
        } else {
            format!(
                "Put back {previous}, kept by the last install, without a download.\nThe build running now is kept in its place, so this can be undone the same way."
            )
        }
    }

    /// The question to ask before putting the previous build back; None when there is none.
    pub fn prepare_restore(&self) -> Option<Confirm> {
        let previous = self.previous_build_text();
        if previous.is_empty() {
            return None;
        }
        Some(Confirm {
            title: "Put back the previous build".to_string(),
            text: format!("Close the client and put back {previous}?"),
            informative: format!(
                "The client will close, the build the last install replaced will be copied\nback over\n{}\nand the client will start again. Nothing is downloaded.\n\nThe build running now, {}, is kept in its place, so this can be\nundone the same way. Settings stay as they are.\n\nDo not do this during a show.",
                platform::to_native_separators(&self.env.app_dir),
                self.env.running_version_text()
            ),
            ok_label: "Close and put back".to_string(),
        })
    }

    /// Writes the restore script and starts it. True means quit now.
    pub fn start_restore(&mut self) -> bool {
        let paths = self.script_paths("restore-previous.cmd");
        let script = platform::file_path(&self.env.staging_folder(), "restore-previous.cmd");
        if std::fs::write(
            &script,
            scripts::to_cmd_file(&scripts::restore_script(&paths)),
        )
        .is_err()
        {
            self.say(
                format!("Could not write the restore script to {}", paths.folder),
                true,
            );
            return false;
        }
        if !platform::start_detached(
            "cmd.exe",
            &["/c".to_string(), platform::to_native_separators(&script)],
            None,
        ) {
            self.say(
                "Could not start the restore script. Nothing has been changed.",
                true,
            );
            return false;
        }
        true
    }
}
