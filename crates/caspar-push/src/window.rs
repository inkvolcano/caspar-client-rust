//! `PushWindow`: everything the window does, without the window.
//!
//! The egui front end in `ui.rs` draws this and calls its methods where the
//! original's buttons were connected; the tests call the same methods. Network
//! work runs on a worker thread and reports back through a channel, which
//! [`PushWindow::pump`] drains, so the state only ever changes on the thread
//! that draws it, as it did with Qt's event loop.
//!
//! Two steps, always in that order. Compare reads every ticked pack on every
//! ticked client and lists each file with what it found; Push sends the ones
//! still ticked. Nothing is written until the list has been seen, because the
//! far end of this is a machine that may be on air.

use crate::http::{Http, Request};
use crate::job::sha1_hex;
use crate::job::{self, PushJob, State};
use crate::settings::{Saved, Store, TargetRow};
use crate::target::{relay_query, PushTarget};
use base64::Engine;
use caspar_common::qt_json::{self, Json, JsonObject, JsonValue};
use caspar_common::template_root;
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Two more goes after the first. Enough to ride out a blip, few enough that a
/// genuinely unreachable client is reported rather than waited on.
pub const MAXIMUM_ATTEMPTS: u32 = 2;

/// The log keeps this many lines, as `setMaximumBlockCount(4000)`.
pub const LOG_LINES: usize = 4000;

/// The em dash used in log lines.
pub const EM_DASH: &str = "\u{2014}";
/// The arrow used in log lines.
pub const ARROW: &str = "\u{2192}";

/// The colours the original paints rows with.
pub mod colour {
    /// A colour as (red, green, blue).
    pub type Rgb = (u8, u8, u8);
    /// Rows that will not be sent.
    pub const DIM: Rgb = (140, 140, 140);
    /// A file the far end does not have.
    pub const NEW: Rgb = (110, 170, 110);
    /// A file the far end has a different copy of.
    pub const CHANGED: Rgb = (215, 175, 90);
    /// A file only the far end has.
    pub const EXTRA: Rgb = (130, 160, 210);
    /// A file that failed to send.
    pub const FAILED: Rgb = (215, 110, 110);
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// One pack in the packs list.
pub struct PackItem {
    /// The pack's folder name.
    pub name: String,
    /// Whether it is ticked to compare and push.
    pub ticked: bool,
}

/// One row of the file list. The rows and `results` are the same thing seen
/// twice, so a row's index is its job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRow {
    /// Whether the file is ticked to send.
    pub send: bool,
    /// Columns 1 to 5 greyed: a row that will not be sent.
    pub dimmed: bool,
    /// The state cell's own colour, when it has one.
    pub state_colour: Option<colour::Rgb>,
}

/// What a worker reports back.
#[derive(Debug)]
pub enum Event {
    /// A line for the log.
    Log(String),
    /// Comparing finished with these jobs.
    Compared(Vec<PushJob>),
    /// A job is being sent again.
    Attempt {
        /// The job's index.
        index: usize,
        /// Its attempt count now.
        attempts: u32,
    },
    /// A job finished sending.
    Sent {
        /// The job's index.
        index: usize,
        /// Whether it arrived.
        ok: bool,
    },
    /// A file at the far end was deleted, or could not be.
    Cleared {
        /// The job's index.
        index: usize,
        /// Whether it was deleted.
        ok: bool,
    },
    /// The worker finished.
    Idle,
}

/// The question Clear asks before it destroys anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalQuestion {
    /// The rows (indexes into the results) to delete.
    pub rows: Vec<usize>,
    /// The dialog title.
    pub title: String,
    /// The question.
    pub text: String,
}

/// The Template Push window (`PushWindow`): its state and actions, without the widgets.
pub struct PushWindow {
    /// The templates folder.
    pub source: String,
    /// The packs found, or why there are none.
    pub packs: Vec<PackItem>,
    /// Why [`packs`](Self::packs) is empty, when the folder cannot be used.
    pub pack_problem: Option<String>,
    /// The clients table.
    pub targets: Vec<TargetRow>,
    /// The selected row of the clients table.
    pub current_target: Option<usize>,

    /// What the last Compare found, then what pushing did, one job per file.
    pub results: Vec<PushJob>,
    /// The file list, one row per job.
    pub rows: Vec<FileRow>,
    /// The log, at most [`LOG_LINES`] lines.
    pub log: VecDeque<String>,

    /// A compare, push or clear is running.
    pub busy: bool,
    /// Whether the last Compare found anything that exists only at the far end.
    pub has_extras: bool,

    /// Set while Clear waits for its answer.
    pub removal_question: Option<RemovalQuestion>,

    /// The source `Assignments...` opened, with the packs it was given.
    pub assignments_request: Option<(PushTarget, Vec<String>)>,

    /// The unit of the retry back-off: one, then two of these.
    pub retry_unit: Duration,

    store: Box<dyn Store>,
    http: Arc<dyn Http>,
    events_in: Sender<Event>,
    events: Receiver<Event>,
    sent: usize,
    failed: usize,
}

impl PushWindow {
    /// A window reading and writing its state in `store` and talking over `http`.
    pub fn new(store: Box<dyn Store>, http: Arc<dyn Http>) -> Self {
        let (events_in, events) = channel();
        let mut window = Self {
            source: String::new(),
            packs: Vec::new(),
            pack_problem: None,
            targets: Vec::new(),
            current_target: None,
            results: Vec::new(),
            rows: Vec::new(),
            log: VecDeque::new(),
            busy: false,
            has_extras: false,
            removal_question: None,
            assignments_request: None,
            retry_unit: Duration::from_millis(2000),
            store,
            http,
            events_in,
            events,
            sent: 0,
            failed: 0,
        };
        window.load_settings();
        window.refresh_packs();
        window
    }

    /// The HTTP client the workers use.
    pub fn http(&self) -> Arc<dyn Http> {
        self.http.clone()
    }

    // ---- settings ----

    fn load_settings(&mut self) {
        let saved = self.store.load();
        self.source = saved.source;
        self.targets = saved.targets;
        if self.targets.is_empty() {
            self.add_target();
        }
    }

    /// Saves the templates folder and the clients table.
    pub fn save_settings(&self) {
        self.store.save(&Saved {
            source: self.source.trim().to_string(),
            targets: self.targets.clone(),
        });
    }

    /// Adds an empty row to the clients table.
    pub fn add_target(&mut self) {
        self.targets.push(TargetRow::fresh());
    }

    /// Removes the selected row of the clients table.
    pub fn remove_target(&mut self) {
        if let Some(row) = self.current_target {
            if row < self.targets.len() {
                self.targets.remove(row);
                self.current_target = if self.targets.is_empty() {
                    None
                } else {
                    Some(row.min(self.targets.len() - 1))
                };
            }
        }
    }

    /// Browse picked a folder.
    pub fn set_source_chosen(&mut self, chosen: &str) {
        if chosen.is_empty() {
            return;
        }
        self.source = if cfg!(windows) {
            chosen.replace('/', "\\")
        } else {
            chosen.to_string()
        };
        self.refresh_packs();
    }

    // ---- what is here ----

    /// Lists the packs in the templates folder again, keeping the ticks of the ones still there.
    pub fn refresh_packs(&mut self) {
        let ticked = self.checked_packs();
        self.packs.clear();
        self.pack_problem = None;

        // An empty field used to mean "the folder I happen to be running in".
        let root = template_root::resolve(&self.source);
        if !root.usable {
            self.pack_problem = Some(root.problem);
            return;
        }

        self.packs = job::list_packs(&root.path)
            .into_iter()
            .map(|name| PackItem {
                ticked: ticked.contains(&name),
                name,
            })
            .collect();
    }

    /// The names of the ticked packs.
    pub fn checked_packs(&self) -> Vec<String> {
        self.packs
            .iter()
            .filter(|p| p.ticked)
            .map(|p| p.name.clone())
            .collect()
    }

    /// Every pack in the templates folder, ticked or not.
    pub fn all_packs(&self) -> Vec<String> {
        self.packs.iter().map(|p| p.name.clone()).collect()
    }

    /// The ticked clients that parse as targets.
    pub fn checked_targets(&self) -> Vec<PushTarget> {
        self.targets
            .iter()
            .filter(|row| row.send)
            .filter_map(|row| {
                let mut target = PushTarget {
                    name: row.name.trim().to_string(),
                    token: row.token.trim().to_string(),
                    ..Default::default()
                };
                target.read_address(row.address.trim());
                (!target.host.is_empty()).then_some(target)
            })
            .collect()
    }

    // ---- the log ----

    /// Adds a line to the log, dropping the oldest past [`LOG_LINES`].
    pub fn log_line(&mut self, line: impl Into<String>) {
        let line = line.into();
        // appendPlainText: one block per line of the text.
        for part in line.split('\n') {
            self.log.push_back(part.to_string());
        }
        while self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
    }

    /// Empties the log.
    pub fn clear_log(&mut self) {
        self.log.clear();
    }

    /// The log as one text, a line per entry.
    pub fn log_text(&self) -> String {
        self.log.iter().cloned().collect::<Vec<_>>().join("\n")
    }

    fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }

    /// Whether Clear can be pressed.
    pub fn can_clear(&self) -> bool {
        !self.busy && self.has_extras
    }

    // ---- worker results ----

    /// Apply whatever the workers have reported. Returns whether anything changed.
    pub fn pump(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.events.try_recv() {
            changed = true;
            self.apply(event);
        }
        changed
    }

    /// Pump until nothing is running, or the time is up. For tests and for a
    /// caller that has nothing else to do.
    pub fn wait_idle(&mut self, limit: Duration) {
        let start = std::time::Instant::now();
        loop {
            match self.events.recv_timeout(Duration::from_millis(20)) {
                Ok(event) => self.apply(event),
                Err(_) => {
                    if !self.busy || start.elapsed() > limit {
                        break;
                    }
                }
            }
            if start.elapsed() > limit {
                break;
            }
        }
        self.pump();
    }

    fn apply(&mut self, event: Event) {
        match event {
            Event::Log(line) => self.log_line(line),
            Event::Compared(results) => {
                self.results = results;
                self.show_results();
            }
            Event::Attempt { index, attempts } => {
                if let Some(job) = self.results.get_mut(index) {
                    job.attempts = attempts;
                }
            }
            Event::Sent { index, ok } => {
                if ok {
                    self.sent += 1;
                } else {
                    self.failed += 1;
                }
                // The row says what happened to it, and a sent file unticks
                // itself so a second press cannot send it twice.
                if let Some(job) = self.results.get_mut(index) {
                    job.state = if ok { State::Sent } else { State::Failed };
                    if let Some(row) = self.rows.get_mut(index) {
                        row.state_colour = Some(if ok { colour::NEW } else { colour::FAILED });
                        if ok {
                            row.send = false;
                        }
                    }
                }
            }
            Event::Cleared { index, ok } => {
                if ok {
                    self.sent += 1;
                } else {
                    self.failed += 1;
                }
                if let Some(job) = self.results.get_mut(index) {
                    job.state = if ok { State::Removed } else { State::Failed };
                    if let Some(row) = self.rows.get_mut(index) {
                        row.state_colour = Some(if ok { colour::DIM } else { colour::FAILED });
                        if ok {
                            row.send = false;
                        }
                    }
                }
                // Once nothing is marked Extra there is nothing left to clear.
                self.has_extras = self.results.iter().any(|job| job.state == State::Extra);
            }
            Event::Idle => self.set_busy(false),
        }
    }

    // ---- compare ----

    /// Compares the ticked packs with each ticked target on a worker thread.
    pub fn start_compare(&mut self) {
        if self.busy {
            return;
        }

        self.save_settings();

        let targets = self.checked_targets();
        let packs = self.checked_packs();

        if targets.is_empty() || packs.is_empty() {
            self.log_line(if targets.is_empty() {
                "No clients ticked."
            } else {
                "No packs ticked."
            });
            return;
        }

        self.results.clear();
        self.rows.clear();
        self.has_extras = false;

        let mut pairs = Vec::new();
        for target in &targets {
            for pack in &packs {
                pairs.push((target.clone(), pack.clone()));
            }
        }

        self.clear_log();
        self.log_line(format!(
            "Comparing {} pack(s) on {} client(s)",
            packs.len(),
            targets.len()
        ));

        self.set_busy(true);

        let http = self.http.clone();
        let events = self.events_in.clone();
        let source = self.source.clone();
        std::thread::spawn(move || {
            let mut results = Vec::new();
            for (target, pack) in pairs {
                let mut log = |line: String| {
                    let _ = events.send(Event::Log(line));
                };
                results.extend(compare_pair(
                    http.as_ref(),
                    &target,
                    &pack,
                    &source,
                    &mut log,
                ));
            }
            let _ = events.send(Event::Compared(results));
            let _ = events.send(Event::Idle);
        });
    }

    /// Everything found, unchanged included. Listing what will NOT be sent is the
    /// point: it is the evidence that an unchanged file is left alone.
    fn show_results(&mut self) {
        self.rows.clear();

        let mut to_send = 0;
        let mut extras = 0;
        for job in &self.results {
            let wanted = matches!(job.state, State::New | State::Changed);
            if wanted {
                to_send += 1;
            }
            if job.state == State::Extra {
                extras += 1;
            }

            let mut row = FileRow {
                send: wanted,
                dimmed: !wanted,
                state_colour: None,
            };
            if wanted {
                row.state_colour = Some(if job.state == State::New {
                    colour::NEW
                } else {
                    colour::CHANGED
                });
            }
            // An extra is dimmed like an unchanged row but says something different.
            if job.state == State::Extra {
                row.state_colour = Some(colour::EXTRA);
            }
            self.rows.push(row);
        }

        self.has_extras = extras > 0;

        self.log_line(format!(
            "{} file(s) listed, {} ticked to send, {} already current.",
            self.results.len(),
            to_send,
            self.results.len() as i64 - to_send - extras
        ));

        if extras > 0 {
            self.log_line(format!(
                "{extras} file(s) exist only at the far end {EM_DASH} renamed or dropped from the pack. \
                 Nothing deletes them by itself; tick them and press Clear to take them off a relay."
            ));
        }
    }

    /// Ticks every file.
    pub fn tick_all(&mut self) {
        for row in &mut self.rows {
            row.send = true;
        }
    }

    /// Unticks every file.
    pub fn tick_none(&mut self) {
        for row in &mut self.rows {
            row.send = false;
        }
    }

    // ---- push ----

    /// Sends the ticked files that differ, on a worker thread.
    pub fn start_push(&mut self) {
        if self.busy {
            return;
        }

        if self.results.is_empty() {
            self.log_line("Nothing to push: press Compare first, so what would change can be seen before it does.");
            return;
        }

        let mut queue = Vec::new();
        for (index, job) in self.results.iter().enumerate().take(self.rows.len()) {
            // An extra has no local file behind it; a tick on one is Clear's business.
            if job.state == State::Extra {
                continue;
            }
            if self.rows[index].send {
                queue.push((index, job.clone()));
            }
        }

        if queue.is_empty() {
            self.log_line("Nothing ticked.");
            return;
        }

        self.sent = 0;
        self.failed = 0;
        self.log_line(format!("Pushing {} file(s)", queue.len()));

        self.set_busy(true);

        let http = self.http.clone();
        let events = self.events_in.clone();
        let unit = self.retry_unit;
        std::thread::spawn(move || {
            let (mut sent, mut failed) = (0, 0);
            for (index, job) in queue {
                match send_one(http.as_ref(), index, job, unit, &events) {
                    Some(true) => sent += 1,
                    Some(false) => failed += 1,
                    // Could not be read: counted, but the row is left as it was.
                    None => failed += 1,
                }
            }
            let _ = events.send(Event::Log(format!("Done. {sent} sent, {failed} failed.")));
            let _ = events.send(Event::Idle);
        });
    }

    // ---- identify ----

    /// One request per client, all at once: a handful of small reads whose
    /// answers name themselves.
    pub fn identify_targets(&mut self) {
        if self.busy {
            return;
        }

        self.save_settings();

        let targets = self.checked_targets();
        if targets.is_empty() {
            self.log_line("No clients ticked.");
            return;
        }

        self.clear_log();
        self.log_line(format!("Asking {} client(s) who they are", targets.len()));

        for target in targets {
            let http = self.http.clone();
            let events = self.events_in.clone();
            std::thread::spawn(move || {
                let mut log = |line: String| {
                    let _ = events.send(Event::Log(line));
                };
                identify(http.as_ref(), &target, &mut log);
            });
        }
    }

    // ---- clearing what only the far end still has ----

    /// Deliberately narrow: only rows Compare marked as existing solely at the
    /// far end, only ones the operator ticked, and only where the far end can
    /// take things away. Asks before doing anything; answer with
    /// [`PushWindow::answer_removal`].
    pub fn remove_extras(&mut self) {
        if self.busy {
            return;
        }

        let mut queue = Vec::new();
        let mut on_clients = 0;

        for (index, job) in self.results.iter().enumerate().take(self.rows.len()) {
            if job.state != State::Extra || !self.rows[index].send {
                continue;
            }
            if !job.target.can_remove() {
                on_clients += 1;
                continue;
            }
            queue.push(index);
        }

        if on_clients > 0 {
            self.log_line(format!(
                "{on_clients} ticked file(s) are on clients, not on a relay, and were left alone. \
                 Remove those on the machine itself."
            ));
        }

        if queue.is_empty() {
            self.log_line("Nothing ticked that this can clear.");
            return;
        }

        // Named and counted before it happens. This is the one button here that
        // destroys something rather than adding to it.
        self.removal_question = Some(RemovalQuestion {
            title: "Clear from the relay".to_string(),
            text: format!(
                "Take {} file(s) off the relay?\n\nClients keep whatever they already installed. \
                 Only the copy here goes, so no client will fetch these again.",
                queue.len()
            ),
            rows: queue,
        });
    }

    /// The answer to the removal question: yes deletes the files at the far end.
    pub fn answer_removal(&mut self, yes: bool) {
        let Some(question) = self.removal_question.take() else {
            return;
        };

        if !yes {
            self.log_line("Left alone.");
            return;
        }

        self.sent = 0;
        self.failed = 0;
        self.log_line(format!(
            "Clearing {} file(s) from the relay",
            question.rows.len()
        ));

        self.set_busy(true);

        let jobs: Vec<(usize, PushJob)> = question
            .rows
            .iter()
            .filter_map(|i| self.results.get(*i).map(|job| (*i, job.clone())))
            .collect();
        let http = self.http.clone();
        let events = self.events_in.clone();
        std::thread::spawn(move || {
            let (mut cleared, mut failed) = (0, 0);
            for (index, job) in jobs {
                let ok = clear_one(http.as_ref(), &job, &mut |line| {
                    let _ = events.send(Event::Log(line));
                });
                if ok {
                    cleared += 1;
                } else {
                    failed += 1;
                }
                let _ = events.send(Event::Cleared { index, ok });
            }
            let _ = events.send(Event::Log(format!(
                "Done. {cleared} cleared, {failed} failed."
            )));
            let _ = events.send(Event::Idle);
        });
    }

    // ---- who gets what ----

    /// Assignments live on a source, so exactly one has to be ticked.
    pub fn show_assignments(&mut self) {
        if self.busy {
            return;
        }

        self.save_settings();

        let sources: Vec<PushTarget> = self
            .checked_targets()
            .into_iter()
            .filter(|t| t.relay || t.github)
            .collect();

        if sources.is_empty() {
            self.log_line(
                "Tick a relay or a repository first. A client pushed to directly has no \
                 assignments: it gets what you send it.",
            );
            return;
        }

        if sources.len() > 1 {
            let names: Vec<String> = sources.iter().map(PushTarget::label).collect();
            self.log_line(format!(
                "Tick just one source. These are all ticked: {}",
                names.join(", ")
            ));
            return;
        }

        let packs = if self.checked_packs().is_empty() {
            self.all_packs()
        } else {
            self.checked_packs()
        };
        self.assignments_request = Some((sources[0].clone(), packs));
    }
}

// ---- the work itself, off the drawing thread ----

/// Compare one pack on one target: what the far end has against what is here.
pub fn compare_pair(
    http: &dyn Http,
    target: &PushTarget,
    pack: &str,
    source: &str,
    log: &mut dyn FnMut(String),
) -> Vec<PushJob> {
    let reply = http.send(Request::new("GET", target.manifest_url(pack)).authorised(target));
    let status = reply.status;

    // 404 is not a failure: it is a pack that end has never had.
    if reply.is_error() && status != 404 {
        let why = match status {
            401 => "wrong or missing token".to_string(),
            403 => "template push is switched off on that client".to_string(),
            429 => "temporarily refusing this address after repeated wrong tokens".to_string(),
            422 => "the file arrived changed and was not stored".to_string(),
            _ => reply.error_string(),
        };
        log(format!("  {} / {} {EM_DASH} {}", target.label(), pack, why));
        return Vec::new();
    }

    let answer = qt_json::parse_object(&reply.body);

    // A QMap: sorted, and a repeated path keeps its last digest.
    let mut remote: Vec<(String, String)> = Vec::new();
    let mut insert = |path: String, digest: String| {
        if let Some(existing) = remote.iter_mut().find(|(p, _)| *p == path) {
            existing.1 = digest;
        } else {
            remote.push((path, digest));
        }
    };

    if target.github {
        if answer.get("truncated").bool_or(false) {
            // A truncated tree looks exactly like a repository missing files.
            log(format!(
                "  {} {EM_DASH} the repository is too large for one tree listing",
                target.label()
            ));
            return Vec::new();
        }

        let prefix = format!("{pack}/");
        for value in answer.get("tree").items() {
            let entry = value.object_or_empty();
            if entry.get("type").str() != "blob" {
                continue;
            }
            let full = entry.get("path").str().to_string();
            if let Some(relative) = full.strip_prefix(&prefix) {
                insert(relative.to_string(), entry.get("sha").str().to_string());
            }
        }
    } else {
        for value in answer.get("files").items() {
            let entry = value.object_or_empty();
            insert(
                entry.get("path").str().to_string(),
                entry.get("sha1").str().to_string(),
            );
        }
    }
    remote.sort_by(|a, b| job::qt_cmp(&a.0, &b.0));

    let local = job::local_files(source, pack, target.github);
    if local.is_empty() {
        log(format!(
            "  {} / {} {EM_DASH} no such pack in the templates folder",
            target.label(),
            pack
        ));
        return Vec::new();
    }

    if target.github && remote.is_empty() {
        log(format!(
            "  {} / {} is not in the repository yet; every file counts as new",
            target.label(),
            pack
        ));
    }

    let pack_root = template_root::pack_path(&template_root::resolve(source), pack);
    if pack_root.is_empty() {
        log(format!(
            "  {} / {} skipped: it is not inside the templates folder",
            target.label(),
            pack
        ));
        return Vec::new();
    }

    let remote_digest = |path: &str| {
        remote
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, d)| d.clone())
    };

    let mut results = Vec::new();
    for (relative, digest) in &local {
        let mut job = PushJob::new(target.clone(), pack, relative);
        job.absolute_path = format!("{pack_root}/{relative}");
        job.bytes = std::fs::metadata(&job.absolute_path)
            .map(|m| m.len())
            .unwrap_or(0);

        let there = remote_digest(relative);
        job.remote_id = there.clone().unwrap_or_default();
        job.state = match there {
            None => State::New,
            Some(d) if d != *digest => State::Changed,
            Some(_) => State::Unchanged,
        };
        results.push(job);
    }

    // The other direction. Neither a push nor a pull ever deletes, so a file that
    // was renamed or dropped from the pack stays wherever it landed.
    for (relative, digest) in &remote {
        if local.iter().any(|(p, _)| p == relative) || job::is_protected(relative) {
            continue;
        }
        let mut job = PushJob::new(target.clone(), pack, relative);
        job.remote_id = digest.clone();
        job.state = State::Extra;
        results.push(job);
    }

    results
}

/// The request that sends one file.
pub fn upload_request(job: &PushJob, payload: &[u8]) -> Request {
    let request = Request::new("PUT", job.target.upload_url(&job.pack, &job.relative_path))
        .authorised(&job.target);

    if job.target.github {
        // A commit, not a file write. The sha names the copy being replaced.
        let mut commit = JsonObject::new();
        commit.insert(
            "message",
            Json::from(format!(
                "{} {}/{}",
                if job.state == State::New {
                    "Add"
                } else {
                    "Update"
                },
                job.pack,
                job.relative_path
            )),
        );
        commit.insert(
            "content",
            Json::from(base64::engine::general_purpose::STANDARD.encode(payload)),
        );
        if !job.remote_id.is_empty() {
            commit.insert("sha", Json::from(job.remote_id.as_str()));
        }
        if !job.target.branch.is_empty() {
            commit.insert("branch", Json::from(job.target.branch.as_str()));
        }
        return request.with_body(
            "application/json",
            qt_json::to_compact(&Json::Object(commit)).into_bytes(),
        );
    }

    let mut request = request.with_body("application/octet-stream", payload.to_vec());

    // What was read off this disk, so the far end can refuse anything else.
    request.header("X-Content-Sha1", sha1_hex(payload));

    // A client takes a PUT at a path; the relay takes a POST with the path in
    // the query.
    if job.target.relay {
        request.method = "POST".to_string();
    }
    request
}

/// The request that takes one file off a relay or a repository.
pub fn removal_request(job: &PushJob) -> Request {
    let url = job.target.remove_url(&job.pack, &job.relative_path);

    if job.target.github {
        let mut commit = JsonObject::new();
        commit.insert(
            "message",
            Json::from(format!("Remove {}/{}", job.pack, job.relative_path)),
        );
        commit.insert("sha", Json::from(job.remote_id.as_str()));
        if !job.target.branch.is_empty() {
            commit.insert("branch", Json::from(job.target.branch.as_str()));
        }
        return Request::new("DELETE", url)
            .authorised(&job.target)
            .with_body(
                "application/json",
                qt_json::to_compact(&Json::Object(commit)).into_bytes(),
            );
    }

    let mut request = Request::new("POST", url).authorised(&job.target);
    request.body = Some(Vec::new());
    request
}

/// A refusal is an answer and will be the same answer next time. A dropped
/// connection, a gateway hiccup or a host under load is none of those.
pub fn worth_retrying(http_status: u16) -> bool {
    http_status == 0 || http_status >= 500
}

/// Send one file, retrying what is worth retrying. `None` when the file could
/// not be read, which the original counts as a failure without touching the row.
fn send_one(
    http: &dyn Http,
    index: usize,
    mut job: PushJob,
    unit: Duration,
    events: &Sender<Event>,
) -> Option<bool> {
    let log = |line: String| {
        let _ = events.send(Event::Log(line));
    };

    let Ok(payload) = std::fs::read(&job.absolute_path) else {
        log(format!("  cannot read {}", job.relative_path));
        return None;
    };

    loop {
        let reply = http.send(upload_request(&job, &payload));
        let status = reply.status;

        // GitHub answers 201 for a file it created and 200 for one it replaced.
        let ok = status == 200 || status == 201;

        if !ok && worth_retrying(status) && job.attempts < MAXIMUM_ATTEMPTS {
            // Backing off rather than hammering.
            job.attempts += 1;
            let _ = events.send(Event::Attempt {
                index,
                attempts: job.attempts,
            });
            let delay = unit * job.attempts;
            let what = if status == 0 {
                reply.error_string()
            } else {
                format!("HTTP {status}")
            };
            log(format!(
                "  {} / {} {EM_DASH} {}, trying again in {}s ({} of {})",
                job.target.label(),
                job.relative_path,
                what,
                (delay.as_millis() / 1000),
                job.attempts,
                MAXIMUM_ATTEMPTS
            ));
            std::thread::sleep(delay);
            continue;
        }

        if !ok {
            let failure = qt_json::parse_object(&reply.body);

            // A relay says "error"; GitHub says "message".
            let mut reason = failure.get("error").str().to_string();
            if reason.is_empty() {
                reason = failure.get("message").str().to_string();
            }
            if status == 409 && job.target.github {
                reason = "the repository changed since Compare; run Compare again".to_string();
            }
            if status == 413 && reason.is_empty() {
                reason = "the far end would not take a file this size".to_string();
            }

            log(format!(
                "  refused {} / {} {EM_DASH} {}",
                job.target.label(),
                job.relative_path,
                if reason.is_empty() {
                    reply.error_string()
                } else {
                    reason
                }
            ));
        }

        let _ = events.send(Event::Sent { index, ok });
        return Some(ok);
    }
}

fn clear_one(http: &dyn Http, job: &PushJob, log: &mut dyn FnMut(String)) -> bool {
    let reply = http.send(removal_request(job));

    // 404 means it is already gone, which is the state that was wanted.
    let ok = reply.status == 200 || reply.status == 404;
    if !ok {
        let reason = qt_json::parse_object(&reply.body)
            .get("error")
            .str()
            .to_string();
        log(format!(
            "  could not clear {} {EM_DASH} {}",
            job.relative_path,
            if reason.is_empty() {
                reply.error_string()
            } else {
                reason
            }
        ));
    }
    ok
}

/// Ask one target who it is, writing nothing.
pub fn identify(http: &dyn Http, target: &PushTarget, log: &mut dyn FnMut(String)) {
    let reply = http.send(Request::new("GET", target.info_url()).authorised(target));
    let status = reply.status;

    if status == 200 {
        let info = qt_json::parse_object(&reply.body);

        if target.github {
            // Saying so loudly: templates in a public repository are readable by anyone.
            log(format!(
                "  {} {ARROW} {}, default branch {}, {}",
                target.label(),
                info.get("full_name").str(),
                info.get("default_branch").str(),
                if info.get("private").bool_or(false) {
                    "private".to_string()
                } else {
                    format!("PUBLIC {EM_DASH} anyone can read these templates")
                }
            ));
            return;
        }

        if target.relay {
            // A relay that answers but will not take an upload means the download
            // token was pasted here.
            let can_upload = info.get("canUpload").bool_or(false);
            log(format!(
                "  {} {ARROW} \"{}\", {} pack(s), upload {}",
                target.label(),
                info.get("relay").str(),
                i64::from(info.get("packs").int_or(0)),
                if can_upload {
                    "allowed"
                } else {
                    "REFUSED (this looks like the download token)"
                }
            ));
            if can_upload {
                describe_relay_clients(http, target, chrono::Utc::now(), log);
            }
            return;
        }

        log(format!(
            "  {} {ARROW} {} on {}, {} pack(s) in {}",
            target.label(),
            info.get("host").str(),
            info.get("os").str(),
            i64::from(info.get("packs").int_or(0)),
            info.get("templatesRoot").str()
        ));
        return;
    }

    let why = match status {
        401 => "wrong or missing token".to_string(),
        404 if target.github => "no such repository, or this token cannot see it".to_string(),
        403 if target.github => "refused by GitHub, usually the rate limit".to_string(),
        403 => "template push is switched off on that client".to_string(),
        429 => "temporarily refusing this address after repeated wrong tokens".to_string(),
        _ => reply.error_string(),
    };
    log(format!("  {} {EM_DASH} {}", target.label(), why));
}

/// `QString::arg(text, width)` with a negative width: left-aligned, padded with
/// spaces to that many UTF-16 units, never cut.
pub fn pad_right(text: &str, width: usize) -> String {
    let units = text.encode_utf16().count();
    if units >= width {
        text.to_string()
    } else {
        format!("{text}{}", " ".repeat(width - units))
    }
}

/// `QDateTime::fromString(iso, Qt::ISODate)`, as UTC. A time with no zone is
/// local time, as Qt reads it.
pub fn parse_iso(text: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};

    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(when) = DateTime::parse_from_rfc3339(text) {
        return Some(when.with_timezone(&Utc));
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f%:z",
        "%Y-%m-%dT%H:%M:%S%z",
        "%Y-%m-%dT%H:%M%:z",
    ] {
        if let Ok(when) = DateTime::parse_from_str(text, format) {
            return Some(when.with_timezone(&Utc));
        }
    }
    if let Some(stripped) = text.strip_suffix('Z') {
        for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
            if let Ok(naive) = NaiveDateTime::parse_from_str(stripped, format) {
                return Some(Utc.from_utc_datetime(&naive));
            }
        }
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
            return Local
                .from_local_datetime(&naive)
                .single()
                .map(|t| t.with_timezone(&Utc));
        }
    }
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        let naive = date.and_hms_opt(0, 0, 0)?;
        return Local
            .from_local_datetime(&naive)
            .single()
            .map(|t| t.with_timezone(&Utc));
    }
    None
}

/// "just now", "5m ago", "3h ago", "2d ago", or nothing for a time that does
/// not read.
pub fn ago(iso: &str, now: chrono::DateTime<chrono::Utc>) -> String {
    let Some(when) = parse_iso(iso) else {
        return String::new();
    };
    let seconds = (now - when).num_milliseconds() / 1000;
    if seconds < 60 {
        "just now".to_string()
    } else if seconds < 3600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86400 {
        format!("{}h ago", seconds / 3600)
    } else {
        format!("{}d ago", seconds / 86400)
    }
}

/// One machine of a relay's `clients` answer, as the log shows it.
pub fn describe_client(client: &JsonObject, now: chrono::DateTime<chrono::Utc>) -> String {
    let seen = ago(client.get("seenAt").str(), now);
    let changed = ago(client.get("changedAt").str(), now);

    // Naming the packs rather than just saying "behind".
    let behind: Vec<String> = client
        .get("behind")
        .items()
        .iter()
        .map(|v| v.str().to_string())
        .collect();

    let failed = i64::from(client.get("failed").int_or(0));

    // Failures first. A client that could install nothing reports no packs.
    let mut state = if failed > 0 {
        "FAILING".to_string()
    } else if behind.is_empty() {
        "current".to_string()
    } else {
        format!("behind on {}", behind.join(", "))
    };

    let result = client.get("result").str().to_string();
    if !result.is_empty() && (failed > 0 || !behind.is_empty()) {
        state.push_str(&format!("  ({result})"));
    } else if !changed.is_empty() && changed != seen {
        state.push_str(&format!("  (updated {changed})"));
    }

    let build = client.get("build").str().to_string();
    let runs = if build.is_empty() {
        "-".to_string()
    } else {
        format!("b{build}")
    };

    format!(
        "    {}  {}  {}  {}",
        pad_right(client.get("host").str(), 22),
        pad_right(&runs, 6),
        pad_right(&seen, 10),
        state
    )
}

/// Which venues have actually picked things up from a relay.
pub fn describe_relay_clients(
    http: &dyn Http,
    target: &PushTarget,
    now: chrono::DateTime<chrono::Utc>,
    log: &mut dyn FnMut(String),
) {
    let reply =
        http.send(Request::new("GET", relay_query(&target.host, "clients")).authorised(target));
    if reply.status != 200 {
        // An older relay has no such action. Not worth making noise about.
        if reply.status == 400 {
            log("    (this relay does not track check-ins)".to_string());
        }
        return;
    }

    let clients = qt_json::parse_object(&reply.body);
    let clients = clients.get("clients").items();
    if clients.is_empty() {
        log("    no client has checked in yet".to_string());
        return;
    }

    for value in clients {
        log(describe_client(&value.object_or_empty(), now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> chrono::DateTime<chrono::Utc> {
        parse_iso("2026-12-10T12:00:00Z").unwrap()
    }

    fn client(text: &str) -> JsonObject {
        qt_json::parse_object(text.as_bytes())
    }

    #[test]
    fn a_current_quiet_venue_says_when_it_last_took_anything() {
        let line = describe_client(
            &client(
                r#"{"host": "VENUE-1", "build": "412", "seenAt": "2026-12-10T11:59:30Z",
                           "changedAt": "2026-12-08T12:00:00Z", "behind": []}"#,
            ),
            now(),
        );
        assert_eq!(
            line,
            "    VENUE-1                 b412    just now    current  (updated 2d ago)"
        );
    }

    #[test]
    fn failures_come_first_and_quote_the_reason() {
        let line = describe_client(
            &client(
                r#"{"host": "V", "seenAt": "2026-12-10T10:00:00Z", "failed": 2,
                           "behind": ["SEVILLE"], "result": "disk full"}"#,
            ),
            now(),
        );
        assert_eq!(
            line,
            format!(
                "    {}  -       2h ago      FAILING  (disk full)",
                pad_right("V", 22)
            )
        );
    }

    #[test]
    fn behind_names_the_packs() {
        let line = describe_client(
            &client(r#"{"host": "V", "seenAt": "2026-12-10T11:30:00Z", "behind": ["A", "B"]}"#),
            now(),
        );
        assert!(line.ends_with("30m ago     behind on A, B"), "{line}");
    }

    #[test]
    fn an_older_relay_sends_no_times() {
        let line = describe_client(&client(r#"{"host": "V"}"#), now());
        assert_eq!(
            line,
            format!(
                "    {}  -       {}  current",
                pad_right("V", 22),
                " ".repeat(10)
            )
        );
    }

    #[test]
    fn retrying_is_for_silence_and_server_errors() {
        assert!(worth_retrying(0));
        assert!(worth_retrying(500));
        assert!(worth_retrying(503));
        assert!(!worth_retrying(401));
        assert!(!worth_retrying(404));
        assert!(!worth_retrying(413));
    }

    #[test]
    fn a_github_commit_is_written_as_qt_writes_it() {
        let target = PushTarget::from_address("github:acme/templates@dev");
        let mut job = PushJob::new(target, "SEVILLE", "css/site.css");
        job.state = State::Changed;
        job.remote_id = "abc".into();
        let request = upload_request(&job, b"body{}");
        assert_eq!(request.method, "PUT");
        assert_eq!(
            String::from_utf8(request.body.unwrap()).unwrap(),
            r#"{"branch":"dev","content":"Ym9keXt9","message":"Update SEVILLE/css/site.css","sha":"abc"}"#
        );
    }

    #[test]
    fn a_relay_takes_a_post_and_a_client_a_put() {
        let mut job = PushJob::new(
            PushTarget::from_address("https://r.example/relay.php"),
            "P",
            "a.html",
        );
        let relay = upload_request(&job, b"x");
        assert_eq!(relay.method, "POST");
        assert_eq!(
            relay.get_header("X-Content-Sha1"),
            Some("11f6ad8ec52a2984abaafd7c3b516503785c2072")
        );
        assert_eq!(
            relay.get_header("Content-Type"),
            Some("application/octet-stream")
        );

        job.target = PushTarget::from_address("10.0.0.5:3000");
        assert_eq!(upload_request(&job, b"x").method, "PUT");
    }

    #[test]
    fn removal_is_a_post_to_a_relay_and_a_delete_commit_on_github() {
        let mut job = PushJob::new(
            PushTarget::from_address("https://r.example/relay.php"),
            "P",
            "old.html",
        );
        let relay = removal_request(&job);
        assert_eq!(relay.method, "POST");
        assert_eq!(
            relay.url,
            "https://r.example/relay.php?action=remove&pack=P&path=old.html"
        );
        assert_eq!(relay.body, Some(Vec::new()));

        job.target = PushTarget::from_address("github:acme/t");
        job.remote_id = "f00".into();
        let hub = removal_request(&job);
        assert_eq!(hub.method, "DELETE");
        assert_eq!(
            String::from_utf8(hub.body.unwrap()).unwrap(),
            r#"{"message":"Remove P/old.html","sha":"f00"}"#
        );
    }
}
