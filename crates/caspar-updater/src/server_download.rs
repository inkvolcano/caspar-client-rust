//! Download a CasparCG Server build - a stable release, a pre-release or a
//! nightly of any branch - and install it beside the one a server runs now.
//! Ported from src/Widgets/ServerDownloadDialog.{h,cpp}, without the widgets.
//!
//! Nothing is replaced: every build goes into a new folder of its own, so the
//! running server is untouched until somebody chooses to switch. In order:
//! download to a `.part` file, check it (the SHA-256 GitHub publishes for a
//! release; the size and the zip signature for a nightly, which has none),
//! unpack it, then - each only when ticked - carry this server's
//! casparcg.config over (a dated backup first) and point the server at the new
//! folder. Switching the running server over is asked separately.
//!
//! Deliberate difference: the original unpacks with Windows' own tar.exe and
//! refuses when it is missing; this unpacks with the `zip` crate, so there is
//! no external program to be missing. Entries that would land outside the
//! target folder are refused, as tar.exe refuses them.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::host::{Devices, Settings};
use crate::http::{self, Http, Request};
use crate::platform;
use crate::process_control::{self, Processes};
use crate::release_watcher;
use caspar_common::server_releases::{self as sr, Build, Kind};

pub use crate::client_update::Said;

/// `ServerDownloadDialog::sizeText`.
pub fn size_text(bytes: i64) -> String {
    if bytes <= 0 {
        return String::new();
    }
    if bytes >= 1024 * 1024 * 1024 {
        return format!(
            "{} GB",
            qtcompat::fmt_f(bytes as f64 / (1024.0 * 1024.0 * 1024.0), 1)
        );
    }
    // qRound64: half away from zero, by adding a half and truncating.
    let megabytes = bytes as f64 / (1024.0 * 1024.0);
    format!("{} MB", (megabytes + 0.5) as i64)
}

/// One line of the build list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// A branch or kind heading.
    Heading(String),
    /// A build.
    Build {
        /// Its index in the builds.
        index: usize,
        /// Its title.
        title: String,
        /// When it was published.
        published: String,
        /// Its size.
        size: String,
    },
}

fn listing_request(url: &str, json: bool) -> Request {
    let mut request = Request::get(url).header("User-Agent", "CasparCG-Client");
    if json {
        request = request
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
    }
    request.transfer_timeout = Some(Duration::from_millis(30_000));
    request
}

/// What the listings found, and what went wrong on the way.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    /// Every build found.
    pub builds: Vec<Build>,
    /// One line per listing that failed.
    pub problems: Vec<String>,
}

/// Lists releases and nightlies: the release list, the nightly root, and each
/// branch's folder. Anonymous: a token kept for another purpose is not sent to
/// a repository it was not given for.
pub async fn list_builds(http: &dyn Http, releases_url: &str, nightlies_url: &str) -> Listing {
    let mut listing = Listing::default();

    let (releases, root) = tokio::join!(
        http::fetch(http, listing_request(releases_url, true)),
        http::fetch(http, listing_request(nightlies_url, false)),
    );

    match releases.error {
        Some(error) => listing.problems.push(if releases.status == 403 {
            "GitHub refused to list releases (its hourly limit for this address may be used up)."
                .to_string()
        } else {
            format!("Releases could not be listed: {error}")
        }),
        None => listing
            .builds
            .extend(sr::parse_github_releases(&releases.body)),
    }

    match root.error {
        Some(error) => listing
            .problems
            .push(format!("Nightly builds could not be listed: {error}")),
        None => {
            let branches = sr::parse_nightly_branches(&String::from_utf8_lossy(&root.body));
            let fetches = branches.iter().map(|branch| {
                let branch_url = format!("{nightlies_url}{}/", percent_encode(branch));
                async move {
                    // Newest first, so the newest builds are at the top.
                    let reply = http::fetch(
                        http,
                        listing_request(&format!("{branch_url}?C=M;O=D"), false),
                    )
                    .await;
                    (branch.clone(), branch_url, reply)
                }
            });
            for (branch, branch_url, reply) in futures_util::future::join_all(fetches).await {
                match reply.error {
                    Some(error) => listing.problems.push(format!(
                        "Nightly builds of {branch} could not be listed: {error}"
                    )),
                    None => listing.builds.extend(sr::parse_nightly_index(
                        &String::from_utf8_lossy(&reply.body),
                        &branch,
                        &branch_url,
                        sr::NIGHTLIES_PER_BRANCH,
                    )),
                }
            }
        }
    }

    listing
}

/// `QUrl::toPercentEncoding` with its defaults: everything but unreserved
/// characters (A-Z a-z 0-9 - . _ ~) is encoded.
pub fn percent_encode(text: &str) -> String {
    qtcompat::percent::to_percent_encoding_str(text)
}

/// What Download and Install is about to do, for the question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallPlan {
    /// The question to ask.
    pub question: String,
}

/// The download and unpack, owned so it can run off the UI.
pub struct InstallJob {
    http: Arc<dyn Http>,
    build: Build,
    zip_path: String,
    target_folder: String,
    cancel: Arc<AtomicBool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Progress from an install, for the dialog to show.
pub enum JobEvent {
    /// A line for the result label.
    Say(String),
    /// Download progress, 0 to 100.
    Percent(u8),
    /// Unpacking: an indeterminate progress bar.
    Unpacking(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// How an install ended.
pub enum InstallOutcome {
    /// The new server's folder (the target, or the one folder inside it).
    Installed(String),
    /// Nothing installed; `problem` false for a download the operator stopped.
    Failed {
        /// What to say.
        text: String,
        /// Whether it is a problem rather than a cancel.
        problem: bool,
    },
}

fn remove_quietly(path: &str) {
    let _ = std::fs::remove_file(path);
}

impl InstallJob {
    /// Stops the download. What arrived is thrown away.
    pub fn canceller(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    fn clean_up(&self, remove_folder: bool) {
        remove_quietly(&format!("{}.part", self.zip_path));
        remove_quietly(&self.zip_path);
        // Only a folder this install made: unique_folder chose a name nobody had.
        if remove_folder && !self.target_folder.is_empty() && platform::is_dir(&self.target_folder)
        {
            let _ = std::fs::remove_dir_all(&self.target_folder);
        }
    }

    /// Downloads and unpacks the build, reporting through `event`.
    pub async fn run(self, event: impl Fn(JobEvent) + Send) -> InstallOutcome {
        let part_path = format!("{}.part", self.zip_path);
        let mut part = match std::fs::File::create(&part_path) {
            Ok(file) => file,
            Err(_) => {
                return InstallOutcome::Failed {
                    text: format!(
                        "Could not write to {}",
                        platform::to_native_separators(&platform::absolute_dir(&self.zip_path))
                    ),
                    problem: true,
                }
            }
        };

        let mut request = Request::get(&self.build.url)
            .header("User-Agent", "CasparCG-Client")
            .header("Accept", "application/octet-stream");
        // An inactivity limit: a download still arriving runs as long as it takes.
        request.transfer_timeout = Some(Duration::from_millis(60_000));
        let timeout = request.transfer_timeout;

        let mut hash = Sha256::new();
        let mut written = true;
        let mut error: Option<String> = None;
        let mut stopped = false;
        let mut status = 0u16;
        let mut announced: i64 = 0;
        let mut size: i64 = 0;

        let sent = tokio::time::timeout(timeout.unwrap(), self.http.send(request)).await;
        match sent {
            Err(_) => error = Some(http::OPERATION_CANCELED.to_string()),
            Ok(Err(e)) => error = Some(e),
            Ok(Ok(mut response)) => {
                status = response.status;
                announced = response.content_length.map(|l| l as i64).unwrap_or(0);
                let total = if announced > 0 {
                    announced
                } else {
                    self.build.size
                };
                loop {
                    if self.cancel.load(Ordering::SeqCst) {
                        stopped = true;
                        error = Some(http::OPERATION_CANCELED.to_string());
                        break;
                    }
                    match http::next_chunk(&mut response.body, timeout).await {
                        Ok(Some(chunk)) => {
                            hash.update(&chunk);
                            size += chunk.len() as i64;
                            if part.write_all(&chunk).is_err() {
                                written = false;
                                error = Some(http::OPERATION_CANCELED.to_string());
                                break;
                            }
                            if total > 0 {
                                event(JobEvent::Percent(((size * 100) / total) as u8));
                                event(JobEvent::Say(format!(
                                    "Downloading {}... {} of {}",
                                    self.build.title,
                                    size_text(size),
                                    size_text(total)
                                )));
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            error = Some(e);
                            break;
                        }
                    }
                }
                if error.is_none() && status >= 400 {
                    error = Some(http::qt_http_error(&self.build.url, &response.reason));
                }
            }
        }
        if part.flush().is_err() {
            written = false;
        }
        drop(part);

        if error.is_some() || !written || status >= 400 {
            self.clean_up(false);
            return InstallOutcome::Failed {
                text: if stopped {
                    "The download was stopped. Nothing was kept.".to_string()
                } else if !written {
                    "The download could not be written to disk. Nothing was kept.".to_string()
                } else {
                    format!("The download failed: {}", error.unwrap_or_default())
                },
                problem: !stopped,
            };
        }

        let mut problem = String::new();
        if !self.build.sha256.is_empty() {
            if hex::encode(hash.finalize()) != self.build.sha256 {
                problem =
                    "The download does not match the checksum GitHub published for it.".to_string();
            }
        } else if announced > 0 && size != announced {
            problem = format!("The download stopped short: {size} of {announced} bytes arrived.");
        }

        if problem.is_empty() {
            let signature = std::fs::File::open(&part_path).ok().and_then(|mut f| {
                let mut two = [0u8; 2];
                std::io::Read::read_exact(&mut f, &mut two)
                    .ok()
                    .map(|_| two)
            });
            if signature != Some(*b"PK") {
                problem = "What arrived is not a zip file.".to_string();
            }
        }

        if !problem.is_empty() {
            self.clean_up(false);
            return InstallOutcome::Failed {
                text: format!("{problem} It has been thrown away; nothing was installed."),
                problem: true,
            };
        }

        remove_quietly(&self.zip_path);
        if std::fs::rename(&part_path, &self.zip_path).is_err() {
            self.clean_up(false);
            return InstallOutcome::Failed {
                text: "Downloaded and checked, but the file could not be put in place.".to_string(),
                problem: true,
            };
        }

        // Unpack.
        if std::fs::create_dir_all(&self.target_folder).is_err() {
            self.clean_up(false);
            return InstallOutcome::Failed {
                text: format!(
                    "Could not create {}",
                    platform::to_native_separators(&self.target_folder)
                ),
                problem: true,
            };
        }
        event(JobEvent::Unpacking(format!(
            "Unpacking into {}...",
            platform::to_native_separators(&self.target_folder)
        )));

        let zip_path = self.zip_path.clone();
        let target = self.target_folder.clone();
        let unpacked = tokio::task::spawn_blocking(move || unzip(&zip_path, &target))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));

        // The zips unpack flat, but a later one with a folder inside is
        // followed down one level rather than refused.
        let mut server_folder = String::new();
        if unpacked.is_ok() {
            if platform::is_file(&platform::file_path(&self.target_folder, "casparcg.exe")) {
                server_folder = self.target_folder.clone();
            } else {
                let inside: Vec<String> = std::fs::read_dir(&self.target_folder)
                    .map(|entries| {
                        entries
                            .flatten()
                            .filter(|e| e.path().is_dir())
                            .map(|e| e.file_name().to_string_lossy().to_string())
                            .filter(|n| !n.starts_with('.'))
                            .collect()
                    })
                    .unwrap_or_default();
                if inside.len() == 1
                    && platform::is_file(&platform::file_path(
                        &self.target_folder,
                        &format!("{}/casparcg.exe", inside[0]),
                    ))
                {
                    server_folder = platform::file_path(&self.target_folder, &inside[0]);
                }
            }
        }

        if server_folder.is_empty() {
            self.clean_up(true);
            return InstallOutcome::Failed {
                text: match unpacked {
                    Ok(()) => {
                        "The zip holds no casparcg.exe, so nothing was installed.".to_string()
                    }
                    Err(output) => format!(
                        "The zip could not be unpacked{}. Nothing was installed.",
                        if output.is_empty() {
                            String::new()
                        } else {
                            format!(": {}", output.chars().take(300).collect::<String>())
                        }
                    ),
                },
                problem: true,
            };
        }

        remove_quietly(&self.zip_path);
        InstallOutcome::Installed(server_folder)
    }
}

/// Unpacks a zip into a folder, refusing entries that would land outside it.
pub fn unzip(zip_path: &str, target: &str) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(format!(
                "{}: Path contains '..'",
                entry.name().unwrap_or_default()
            ));
        };
        let out = std::path::Path::new(target).join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut writer = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut writer).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Free bytes on the volume holding a folder; None when it cannot be told.
#[allow(unsafe_code)] // GetDiskFreeSpaceExW: see docs/unsafe.md
pub fn bytes_available(folder: &str) -> Option<u64> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide = crate::platform::windows::wide(&platform::to_native_separators(folder));
        let mut free: u64 = 0;
        // SAFETY: `wide` is NUL-terminated and outlives the call; `free` is a
        // u64 the call may write; the two totals it may skip are null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free)
    }
    #[cfg(not(windows))]
    {
        let _ = folder;
        None
    }
}

/// The volume's root, for the not-enough-space message.
fn root_path(folder: &str) -> String {
    let b = folder.as_bytes();
    if b.len() >= 2 && b[1] == b':' {
        format!("{}/", &folder[..2])
    } else {
        "/".to_string()
    }
}

/// Download CasparCG Server (`ServerDownloadDialog`): listing, installing and switching to server builds for one server, without the dialog.
pub struct ServerDownload {
    /// The server this is for.
    pub device_name: String,
    settings: Arc<dyn Settings>,
    devices: Arc<dyn Devices>,
    http: Arc<dyn Http>,

    /// The server executable configured now; empty when unknown.
    pub current_executable: String,
    /// Its folder.
    pub current_folder: String,
    /// Whether the setting names a folder rather than an executable.
    pub configured_as_folder: bool,
    /// The version the server reports.
    pub running_version: String,

    /// The builds listed.
    pub builds: Vec<Build>,
    /// One line per listing that failed.
    pub listing_problems: Vec<String>,
    /// The build chosen.
    pub chosen: Option<usize>,

    /// Whether pre-releases and nightlies are listed.
    pub show_prereleases: bool,
    /// The "Install into" field, native separators.
    pub parent_folder: String,
    /// Whether the old config is copied into the new folder.
    pub keep_config: bool,
    /// Whether the server's path is switched to the new build.
    pub point_server: bool,

    /// The folder the install goes into.
    pub target_folder: String,
    /// Where the download is saved.
    pub zip_path: String,
    /// The new server's folder, once installed.
    pub installed_folder: String,
    building: Option<Build>,

    /// The result line.
    pub said: Said,
    /// An install is running.
    pub busy: bool,
    /// A listing is running.
    pub listing: bool,
    /// Installing is done on Windows only, as in the original. A field rather
    /// than a cfg so the install path is tested everywhere.
    pub install_supported: bool,
}

impl ServerDownload {
    /// The state for server `device_name`.
    pub fn new(
        device_name: &str,
        settings: Arc<dyn Settings>,
        devices: Arc<dyn Devices>,
        http: Arc<dyn Http>,
    ) -> Self {
        let model = devices.by_name(device_name).unwrap_or_default();
        let configured = model.server_path.trim().to_string();
        let configured_as_folder = !configured.is_empty() && platform::is_dir(&configured);
        let current_executable = process_control::server_executable_for(&configured);
        let current_folder = if current_executable.is_empty() {
            String::new()
        } else {
            platform::absolute_dir(&current_executable)
        };

        let parent = if !current_folder.is_empty() {
            platform::absolute_dir(&current_folder)
        } else if platform::is_dir("C:/CasparCG") {
            "C:/CasparCG".to_string()
        } else {
            platform::home_path()
        };

        let has_config = !current_folder.is_empty()
            && platform::is_file(&platform::file_path(&current_folder, "casparcg.config"));

        ServerDownload {
            device_name: device_name.to_string(),
            settings,
            devices,
            http,
            current_executable,
            current_folder,
            configured_as_folder,
            running_version: model.version.trim().to_string(),
            builds: Vec::new(),
            listing_problems: Vec::new(),
            chosen: None,
            show_prereleases: false,
            parent_folder: platform::to_native_separators(&parent),
            keep_config: has_config,
            point_server: true,
            target_folder: String::new(),
            zip_path: String::new(),
            installed_folder: String::new(),
            building: None,
            said: Said::default(),
            busy: false,
            listing: false,
            install_supported: cfg!(windows),
        }
    }

    /// The dialog title.
    pub fn title(&self) -> String {
        format!("Download CasparCG Server - {}", self.device_name)
    }

    /// The line at the top: where the server runs from and what it reports.
    pub fn current_text(&self) -> String {
        let mut current = if self.current_executable.is_empty() {
            format!(
                "No server folder is set for '{}' (Settings \u{2192} Servers). A build can still be downloaded and installed, and this server pointed at it.",
                self.device_name
            )
        } else {
            format!(
                "'{}' runs from {}",
                self.device_name,
                platform::to_native_separators(&self.current_folder)
            )
        };
        if !self.running_version.is_empty() {
            current += &format!(" and reports version {}", self.running_version);
        }
        current + "."
    }

    /// Whether the current folder has a `casparcg.config`.
    pub fn has_config(&self) -> bool {
        !self.current_folder.is_empty()
            && platform::is_file(&platform::file_path(
                &self.current_folder,
                "casparcg.config",
            ))
    }

    /// The Keep config check box's tooltip.
    pub fn keep_config_tooltip(&self) -> &'static str {
        if self.has_config() {
            "The new build's own config is kept beside it as casparcg.config.shipped, to look up new options."
        } else {
            "There is no casparcg.config in the current server folder to keep."
        }
    }

    fn say(&mut self, text: impl Into<String>, problem: bool) {
        self.said = Said {
            text: text.into(),
            problem,
        };
    }

    // ---- listing ---------------------------------------------------------------

    /// Clears the list and returns the listing work to run off the UI.
    pub fn begin_listing(&mut self) -> impl std::future::Future<Output = Listing> + Send + 'static {
        self.builds.clear();
        self.listing_problems.clear();
        self.chosen = None;
        self.listing = true;
        self.say("Listing builds...", false);

        let http = self.http.clone();
        let releases = release_watcher::releases_url(self.settings.as_ref());
        let nightlies = release_watcher::nightlies_url(self.settings.as_ref());
        async move { list_builds(http.as_ref(), &releases, &nightlies).await }
    }

    /// Fills the list from `listing`, keeping the chosen build where it is still there.
    pub fn finish_listing(&mut self, listing: Listing) {
        let selected_url = self
            .chosen
            .and_then(|i| self.builds.get(i))
            .map(|b| b.url.clone());
        self.builds = listing.builds;
        self.listing_problems = listing.problems;
        self.listing = false;
        self.chosen = selected_url.and_then(|url| self.builds.iter().position(|b| b.url == url));

        if self.listing_problems.is_empty() {
            if self.builds.is_empty() {
                self.say("No Windows builds were found.", false);
            } else {
                self.say("Choose a build.", false);
            }
        } else {
            let text = self.listing_problems.join("\n");
            self.say(text, true);
        }
    }

    /// Lists the builds again.
    pub async fn refresh(&mut self) {
        let listing = self.begin_listing().await;
        self.finish_listing(listing);
    }

    /// The list as the tree shows it: releases (newest first, pre-releases only
    /// when shown), then each branch's nightlies, master first.
    pub fn rows(&self) -> Vec<Row> {
        let mut releases: Vec<usize> = Vec::new();
        let mut nightlies: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, build) in self.builds.iter().enumerate() {
            if build.kind == Kind::Nightly {
                nightlies.entry(build.branch.clone()).or_default().push(i);
            } else if build.kind == Kind::Stable || self.show_prereleases {
                releases.push(i);
            }
        }
        releases.sort_by(|&a, &b| self.builds[b].date.cmp(&self.builds[a].date));

        let mut rows = Vec::new();
        if !releases.is_empty() {
            rows.push(Row::Heading("Releases".to_string()));
            for index in releases {
                rows.push(self.row(index));
            }
        }
        // QMap's keys: sorted by QString order, then ordered for showing.
        let mut keys: Vec<String> = nightlies.keys().cloned().collect();
        keys.sort_by(|a, b| qtcompat::compare_utf16(a, b));
        for branch in sr::order_branches(keys) {
            rows.push(Row::Heading(format!("Nightly builds: {branch}")));
            for &index in &nightlies[&branch] {
                rows.push(self.row(index));
            }
        }
        rows
    }

    fn row(&self, index: usize) -> Row {
        let build = &self.builds[index];
        let mut title = if build.kind == Kind::Nightly {
            build.title.clone()
        } else {
            format!("{}  ({})", build.title, sr::kind_text(build.kind))
        };
        if build.kind != Kind::Nightly
            && !self.running_version.is_empty()
            && (self.running_version == build.version
                || self
                    .running_version
                    .starts_with(&format!("{} ", build.version)))
        {
            title += "  - running now";
        }
        Row::Build {
            index,
            title,
            published: local_time(build)
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default(),
            size: size_text(build.size),
        }
    }

    /// A build chosen in the list: what the notes box shows, Markdown.
    pub fn choose(&mut self, index: Option<usize>) -> String {
        self.chosen = index.filter(|&i| i < self.builds.len());
        let Some(index) = self.chosen else {
            return String::new();
        };
        let build = &self.builds[index];
        let folder = sr::folder_name(build);

        let mut text = if build.kind == Kind::Nightly {
            let date = build
                .date
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default();
            format!(
                "# {0}\n\nBuilt automatically from the **{1}** branch on {2}, commit [{3}](https://github.com/CasparCG/server/commit/{3}).\n\nA nightly build is not a tested release. Try it on a machine that is not on air first.\n\nCasparCG publishes no checksum for nightlies, so the download is checked for its full size and for being a zip.\n\n",
                build.title, build.branch, date, build.commit
            )
        } else {
            let mut text = format!("# {}\n\n", build.title);
            if build.kind == Kind::PreRelease {
                text +=
                    "A pre-release: a candidate for the next release, not the release itself.\n\n";
            }
            text += if build.sha256.is_empty() {
                "GitHub publishes no checksum for this download, so it is checked for its full size.\n\n"
            } else {
                "Checked against the SHA-256 GitHub publishes for it.\n\n"
            };
            text
        };
        text += &format!("Installs into a new folder, **{folder}**.\n\n");
        if !build.notes.trim().is_empty() {
            text += "---\n\n";
            text += &build.notes;
        }
        text
    }

    // ---- installing ------------------------------------------------------------

    /// Up to the question. None has been said.
    pub fn prepare_install(&mut self) -> Option<InstallPlan> {
        if !self.install_supported {
            self.say(
                "Installing a server build is only done on Windows. Download the zip from the CasparCG website instead.",
                true,
            );
            return None;
        }

        let index = self.chosen?;
        if self.busy {
            return None;
        }
        let build = self.builds[index].clone();

        let parent = platform::from_native_separators(self.parent_folder.trim());
        if parent.is_empty() || !platform::is_dir(&parent) || !platform::is_absolute(&parent) {
            self.say("Choose an existing folder to install into.", true);
            return None;
        }

        self.target_folder = sr::unique_folder(&parent, &sr::folder_name(&build), platform::exists)
            .unwrap_or_default();
        if self.target_folder.is_empty() {
            self.say(
                format!(
                    "Could not find a free folder name in {}",
                    platform::to_native_separators(&parent)
                ),
                true,
            );
            return None;
        }

        // The zip, then everything in it, then a little room.
        let needed = build.size * 4;
        if let Some(free) = bytes_available(&parent) {
            if build.size > 0 && (free as i64) < needed {
                self.say(
                    format!(
                        "Not enough free space: about {} is needed in {}, and {} is free.",
                        size_text(needed),
                        platform::to_native_separators(&root_path(&parent)),
                        size_text(free as i64)
                    ),
                    true,
                );
                return None;
            }
        }

        let mut steps = vec![format!(
            "Download {}{}.",
            build.title,
            if build.size > 0 {
                format!(" ({})", size_text(build.size))
            } else {
                String::new()
            }
        )];
        steps.push(format!(
            "Unpack it into {}",
            platform::to_native_separators(&self.target_folder)
        ));
        if self.keep_config && self.has_config() {
            steps.push(
                "Copy this server's casparcg.config into it, after a dated backup beside the original."
                    .to_string(),
            );
        }
        if self.point_server {
            steps.push(format!("Point '{}' at the new folder.", self.device_name));
        }

        self.building = Some(build);
        Some(InstallPlan {
            question: format!(
                "{}\n\nThe running server is not stopped or changed.",
                steps.join("\n\n")
            ),
        })
    }

    /// After a yes to the question.
    pub fn begin_install(&mut self) -> Option<InstallJob> {
        let build = self.building.clone()?;
        self.zip_path = format!("{}.zip", self.target_folder);
        self.installed_folder.clear();
        self.busy = true;
        self.say(format!("Downloading {}...", build.title), false);
        Some(InstallJob {
            http: self.http.clone(),
            build,
            zip_path: self.zip_path.clone(),
            target_folder: self.target_folder.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Takes a progress event from the install.
    pub fn apply(&mut self, event: JobEvent) {
        match event {
            JobEvent::Say(text) | JobEvent::Unpacking(text) => self.say(text, false),
            JobEvent::Percent(_) => {}
        }
    }

    /// Carries the config over and points the server, as ticked. Returns the
    /// switch to offer, if the old server is still running.
    pub fn finish_install(
        &mut self,
        outcome: InstallOutcome,
        processes: &dyn Processes,
    ) -> Option<(String, String)> {
        self.busy = false;
        let server_folder = match outcome {
            InstallOutcome::Failed { text, problem } => {
                self.say(text, problem);
                return None;
            }
            InstallOutcome::Installed(folder) => folder,
        };
        let title = self
            .building
            .as_ref()
            .map(|b| b.title.clone())
            .unwrap_or_default();

        let mut lines = vec![format!(
            "Installed {} in {}.",
            title,
            platform::to_native_separators(&server_folder)
        )];
        let mut problems: Vec<String> = Vec::new();

        if self.keep_config && self.has_config() {
            let line = self.carry_config(&server_folder, &mut problems);
            if !line.is_empty() {
                lines.push(line);
            }
        }

        let old_executable = self.current_executable.clone();
        let new_executable = platform::file_path(&server_folder, "casparcg.exe");
        let mut pointed = false;
        if self.point_server {
            let line = self.point_server_at(&server_folder, &mut problems);
            pointed = !line.is_empty();
            if pointed {
                lines.push(line);
            }
        }

        self.installed_folder = server_folder;
        let mut text = lines.join("\n");
        if !problems.is_empty() {
            text += "\n";
            text += &problems.join("\n");
        }
        let problem = !problems.is_empty();
        self.say(text, problem);

        if pointed
            && !old_executable.is_empty()
            && processes.supported()
            && !processes.running_from(&old_executable).is_empty()
        {
            return Some((old_executable, new_executable));
        }
        None
    }

    fn carry_config(&self, server_folder: &str, problems: &mut Vec<String>) -> String {
        let old_config = platform::file_path(&self.current_folder, "casparcg.config");
        let Ok(bytes) = std::fs::read(&old_config) else {
            problems.push(
                "The current casparcg.config could not be read, so the new build keeps its own."
                    .to_string(),
            );
            return String::new();
        };
        let xml = String::from_utf8_lossy(&bytes).to_string();

        // The backup first, beside the original.
        let backup_name = sr::config_backup_name_at(chrono::Local::now().naive_local(), |name| {
            platform::exists(&platform::file_path(&self.current_folder, name))
        });
        let backup = platform::file_path(&self.current_folder, &backup_name);
        // QFile::copy never overwrites.
        if platform::exists(&backup) || std::fs::copy(&old_config, &backup).is_err() {
            problems.push("The backup of casparcg.config could not be written, so the config was not carried over; the new build keeps its own.".to_string());
            return String::new();
        }

        let shipped = platform::file_path(server_folder, "casparcg.config");
        if platform::is_file(&shipped) {
            let kept = platform::file_path(server_folder, sr::shipped_config_name());
            if !platform::exists(&kept) {
                let _ = std::fs::rename(&shipped, &kept);
            }
        }

        let carried = sr::carry_config(&xml, &self.current_folder);
        if std::fs::write(&shipped, carried.xml.as_bytes()).is_err() {
            problems.push("casparcg.config could not be written into the new folder.".to_string());
            return String::new();
        }

        let mut line = format!(
            "casparcg.config carried over (backup: {backup_name}; the new build's own is casparcg.config.shipped)."
        );
        if !carried.changed.is_empty() {
            line +=
                "\nThese relative paths now point at the old folder, where their files are:\n  ";
            line += &carried.changed.join("\n  ");
        }
        line
    }

    fn point_server_at(&self, server_folder: &str, problems: &mut Vec<String>) -> String {
        let Some(model) = self.devices.by_name(&self.device_name) else {
            problems.push(format!(
                "'{}' is no longer in Settings, so no server was pointed at the new folder.",
                self.device_name
            ));
            return String::new();
        };

        // Written the way it was set: a folder stays a folder.
        let path = platform::to_native_separators(&if self.configured_as_folder
            || model.server_path.trim().is_empty()
        {
            server_folder.to_string()
        } else {
            platform::file_path(server_folder, "casparcg.exe")
        });
        self.devices.set_server_path(&self.device_name, &path);

        format!(
            "'{}' now points at {}. Pointing it back at {} in Settings \u{2192} Servers goes back.",
            self.device_name,
            path,
            if self.current_folder.is_empty() {
                "its old folder".to_string()
            } else {
                platform::to_native_separators(&self.current_folder)
            }
        )
    }

    /// After a switch: connect now rather than wait for the next retry.
    pub fn connect_device(&self) {
        self.devices.connect_if_disconnected(&self.device_name);
    }

    /// The question asked when the server still runs from the old folder.
    pub fn switch_question(&self) -> String {
        format!(
            "The server is still running from the old folder.\n\nStop it and its scanner, and start the new ones now?\n\nEvery output of '{}' stops until the new server is up.",
            self.device_name
        )
    }

    /// Stops the server and scanner running from the old folder, then starts
    /// the ones in the new folder.
    pub async fn switch_server(
        &mut self,
        processes: &dyn Processes,
        old_executable: &str,
        new_executable: &str,
    ) {
        self.busy = true;
        self.say("Stopping the old server...", false);

        let stop = vec![
            old_executable.to_string(),
            process_control::scanner_path_for(old_executable),
        ];
        let start = vec![
            process_control::scanner_path_for(new_executable),
            new_executable.to_string(),
        ];
        let problem = process_control::stop_then_start(processes, &stop, &start).await;
        self.busy = false;

        // A server that is not connected is retried every few seconds; this
        // only saves the first wait.
        self.devices.connect_if_disconnected(&self.device_name);

        if problem.is_empty() {
            let text = format!(
                "Switched: '{}' now runs from {}.",
                self.device_name,
                platform::to_native_separators(&platform::absolute_dir(new_executable))
            );
            self.say(text, false);
        } else {
            self.say(problem, true);
        }
    }

    /// Close while busy: unpacking cannot be interrupted, a download can.
    pub fn close_question(&self) -> Option<&'static str> {
        self.busy
            .then_some("Stop the download? What has arrived so far is thrown away.")
    }
}

/// `build.date.toLocalTime()`. A GitHub release's date is UTC (it was written
/// with a `Z`); a nightly's listing time carries no zone, which Qt reads as
/// local time already.
fn local_time(build: &Build) -> Option<chrono::NaiveDateTime> {
    use chrono::TimeZone;
    let date = build.date?;
    if build.kind == Kind::Nightly {
        return Some(date);
    }
    Some(
        chrono::Utc
            .from_utc_datetime(&date)
            .with_timezone(&chrono::Local)
            .naive_local(),
    )
}
