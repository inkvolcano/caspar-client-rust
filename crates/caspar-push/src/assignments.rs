//! `AssignmentsDialog`: which machine gets which packs, as a grid.
//!
//! Rows are machines, columns are packs, and a tick is an assignment. The row
//! named `*` is what a machine gets when it is not listed.
//!
//! Machines arrive from three places, because no one of them is complete: the
//! ones that have checked in with the relay, the ones already named in the file,
//! and any typed in by hand. Packs likewise: what the source holds, what the
//! file already mentions, and what is in the dev machine's templates folder.
//!
//! Nothing is written until Save. Reload throws away whatever is on screen.

use crate::http::{Http, Request};
use crate::target::{relay_query, PushTarget};
use base64::Engine;
use caspar_common::qt_json::{self, Json, JsonObject, JsonValue};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// The row that answers for every machine the file does not name.
pub const ANY: &str = "*";

/// Text colour of a machine row that only the relay has seen.
pub const GREY: (u8, u8, u8) = (160, 160, 160);
/// Text colour of the [`ANY`] row.
pub const ANY_COLOUR: (u8, u8, u8) = (150, 170, 210);
/// Status-line colour for bad news.
pub const BAD: (u8, u8, u8) = (215, 110, 110);
/// Status-line colour for ordinary news.
pub const QUIET: (u8, u8, u8) = (170, 170, 170);

#[derive(Debug, Clone, PartialEq, Eq)]
/// One machine's row in the grid.
pub struct MachineRow {
    /// The machine's name, or [`ANY`].
    pub machine: String,
    /// What the first column shows.
    pub text: String,
    /// The first column's text colour, when it is not the default.
    pub colour: Option<(u8, u8, u8)>,
    /// The first column's tooltip.
    pub tooltip: String,
    /// One per pack column.
    pub ticks: Vec<bool>,
}

/// Everything a load gathered, before it is a grid.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loaded {
    /// The assignments file: machine name to the packs it takes.
    pub assignments: JsonObject,
    /// The pack columns: every pack named in the file or found locally.
    pub packs: Vec<String>,
    /// Machines the far end has heard from, whether or not the file names them.
    pub seen_machines: Vec<String>,
    /// For GitHub, the blob SHA of the file read, needed to replace it.
    pub github_blob_sha: String,
}

enum Event {
    Loaded(Box<Loaded>),
    LoadFailed(String),
    /// A message for the status line, and whether it is bad news.
    Saved {
        line: String,
        bad: bool,
        blob_sha: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// A yes/no question shown before saving.
pub struct SaveQuestion {
    /// The dialog's title.
    pub title: String,
    /// The question.
    pub text: String,
}

/// The Assignments dialog (`AssignmentsDialog`): which machine pulls which packs from a relay or GitHub target, without the widgets.
pub struct AssignmentsDialog {
    /// The relay or GitHub target whose assignments are edited.
    pub target: PushTarget,
    /// The window title.
    pub title: String,
    /// The packs in the local templates folder.
    pub local_packs: Vec<String>,

    /// The assignments as last loaded or saved.
    pub assignments: JsonObject,
    /// The machines with a row, in row order.
    pub machines: Vec<String>,
    /// The pack columns, in column order.
    pub packs: Vec<String>,
    /// Machines the far end has heard from.
    pub seen_machines: Vec<String>,
    /// For GitHub, the blob SHA of the file last read or written.
    pub github_blob_sha: String,

    /// The grid, one row per machine in [`machines`](Self::machines).
    pub rows: Vec<MachineRow>,
    /// The selected row.
    pub current_row: Option<usize>,

    /// The status line.
    pub status: String,
    /// Whether the status line reports bad news.
    pub status_bad: bool,
    /// A load or save is running.
    pub busy: bool,
    /// A load has finished, so Save has something to write over.
    pub loaded: bool,

    /// Set while Save waits for an answer about rows with nothing ticked.
    pub save_question: Option<SaveQuestion>,

    http: Arc<dyn Http>,
    events_in: Sender<Event>,
    events: Receiver<Event>,
}

impl AssignmentsDialog {
    /// `local_packs` is what the dev machine has in its templates folder, so a
    /// pack can be assigned before it has ever been uploaded.
    pub fn new(target: PushTarget, local_packs: Vec<String>, http: Arc<dyn Http>) -> Self {
        let (events_in, events) = channel();
        let mut dialog = Self {
            title: format!("Assignments {} {}", crate::window::EM_DASH, target.label()),
            target,
            local_packs,
            assignments: JsonObject::new(),
            machines: Vec::new(),
            packs: Vec::new(),
            seen_machines: Vec::new(),
            github_blob_sha: String::new(),
            rows: Vec::new(),
            current_row: None,
            status: String::new(),
            status_bad: false,
            busy: false,
            loaded: false,
            save_question: None,
            http,
            events_in,
            events,
        };
        dialog.load();
        dialog
    }

    fn say(&mut self, line: impl Into<String>, bad: bool) {
        self.status = line.into();
        self.status_bad = bad;
    }

    /// Saving before the first load has finished would write an empty grid over
    /// whatever is really there.
    pub fn can_save(&self) -> bool {
        !self.busy && self.loaded
    }

    // ---- reading what is there ----

    /// Clears the grid and reads the assignments from the target on a worker thread.
    pub fn load(&mut self) {
        if self.busy {
            return;
        }

        self.assignments = JsonObject::new();
        self.machines.clear();
        self.packs.clear();
        self.seen_machines.clear();
        self.github_blob_sha.clear();
        self.loaded = false;

        self.busy = true;
        self.say("Reading...", false);

        let http = self.http.clone();
        let target = self.target.clone();
        let events = self.events_in.clone();
        std::thread::spawn(move || {
            let result = if target.github {
                load_from_github(http.as_ref(), &target)
            } else {
                load_from_relay(http.as_ref(), &target)
            };
            let _ = events.send(match result {
                Ok(loaded) => Event::Loaded(Box::new(loaded)),
                Err(line) => Event::LoadFailed(line),
            });
        });
    }

    /// Takes what the worker threads reported. Returns whether anything changed; the UI calls it once a frame.
    pub fn pump(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.events.try_recv() {
            changed = true;
            match event {
                Event::Loaded(loaded) => {
                    self.assignments = loaded.assignments;
                    self.packs = loaded.packs;
                    self.seen_machines = loaded.seen_machines;
                    self.github_blob_sha = loaded.github_blob_sha;
                    self.build_grid();
                }
                Event::LoadFailed(line) => {
                    self.busy = false;
                    self.say(line, true);
                }
                Event::Saved {
                    line,
                    bad,
                    blob_sha,
                } => {
                    self.busy = false;
                    if let Some(sha) = blob_sha {
                        self.github_blob_sha = sha;
                    }
                    self.say(line, bad);
                }
            }
        }
        changed
    }

    /// Wait for a load or save to finish. For tests.
    pub fn wait_idle(&mut self, limit: std::time::Duration) {
        let start = std::time::Instant::now();
        while self.busy && start.elapsed() < limit {
            self.pump();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.pump();
    }

    /// Everything gathered, turned into a grid.
    pub fn build_grid(&mut self) {
        // Machines from every source that knows any.
        self.machines.clear();
        self.machines.push(ANY.to_string());

        let mut keys: Vec<String> = self
            .assignments
            .iter()
            .map(|(key, _)| key.to_string())
            .collect();
        crate::job::sort_qt(&mut keys);

        for key in &keys {
            if key != ANY && !self.machines.contains(key) {
                self.machines.push(key.clone());
            }
        }
        for seen in &self.seen_machines {
            if !self.machines.contains(seen) {
                self.machines.push(seen.clone());
            }
        }

        // Packs likewise: the source's, the ones already assigned, and the dev
        // machine's own.
        for key in &keys {
            for value in self.assignments.get(key).items() {
                let pack = value.str().to_string();
                if !pack.is_empty() && !self.packs.contains(&pack) {
                    self.packs.push(pack);
                }
            }
        }
        for local in &self.local_packs {
            if !self.packs.contains(local) {
                self.packs.push(local.clone());
            }
        }

        crate::job::sort_qt(&mut self.packs);

        self.rows = self
            .machines
            .iter()
            .map(|machine| self.row_for(machine))
            .collect();
        self.current_row = None;

        self.loaded = true;
        self.busy = false;

        let where_ = if self.target.github {
            "repository"
        } else {
            "relay"
        };
        self.say(
            format!(
                "{} machine(s), {} pack(s) on the {}. Nothing is written until you press Save.",
                self.machines.len() - 1,
                self.packs.len(),
                where_
            ),
            false,
        );
    }

    fn row_for(&self, machine: &str) -> MachineRow {
        let assigned: Vec<String> = self
            .assignments
            .get(machine)
            .items()
            .iter()
            .map(|v| v.str().to_string())
            .collect();

        let mut row = MachineRow {
            machine: machine.to_string(),
            text: machine.to_string(),
            colour: None,
            tooltip: String::new(),
            ticks: self
                .packs
                .iter()
                .map(|pack| assigned.contains(pack))
                .collect(),
        };

        if machine == ANY {
            row.text = "*  (any other machine)".to_string();
            row.colour = Some(ANY_COLOUR);
        } else if !self.seen_machines.iter().any(|m| m == machine) {
            // Named here but never heard from. A typo in a machine name looks
            // exactly like a machine that is switched off.
            row.colour = Some(GREY);
            row.tooltip = "This machine has not checked in, so either it is off, \
                           it does not pull from here, or the name is wrong."
                .to_string();
        }
        row
    }

    // ---- writing it back ----

    /// The grid as the map both ends understand.
    pub fn collect(&self) -> JsonObject {
        let mut map = JsonObject::new();
        for (index, row) in self.rows.iter().enumerate() {
            let machine = self.machines.get(index).cloned().unwrap_or_default();
            if machine.is_empty() {
                continue;
            }
            let assigned: Vec<Json> = self
                .packs
                .iter()
                .enumerate()
                .filter(|(column, _)| row.ticks.get(*column).copied().unwrap_or(false))
                .map(|(_, pack)| Json::from(pack.as_str()))
                .collect();
            map.insert(&machine, Json::Array(assigned));
        }
        map
    }

    /// The file as written: `QJsonDocument::Indented`.
    pub fn body(&self) -> Vec<u8> {
        qt_json::to_indented(&Json::Object(self.collect())).into_bytes()
    }

    /// Save, asking first when a row has nothing ticked.
    pub fn save(&mut self) {
        if self.busy || !self.loaded {
            return;
        }

        let map = self.collect();

        // A row with nothing ticked means that machine takes nothing. That is a
        // real instruction and worth being sure about.
        let mut keys: Vec<String> = map.iter().map(|(key, _)| key.to_string()).collect();
        crate::job::sort_qt(&mut keys);
        let empties: Vec<String> = keys
            .iter()
            .filter(|key| map.get(key).items().is_empty())
            .map(|key| {
                if key == ANY {
                    "* (any other machine)".to_string()
                } else {
                    key.clone()
                }
            })
            .collect();

        if !empties.is_empty() {
            self.save_question = Some(SaveQuestion {
                title: "Machines taking nothing".to_string(),
                text: format!(
                    "{} row(s) have nothing ticked, which tells those machines to take no packs at all:\n\n    {}\n\nSave anyway?",
                    empties.len(),
                    empties.join("\n    ")
                ),
            });
            return;
        }

        self.write();
    }

    /// The answer to [`save_question`](Self::save_question): yes saves anyway, no leaves the far end alone.
    pub fn answer_save(&mut self, yes: bool) {
        if self.save_question.take().is_none() {
            return;
        }
        if !yes {
            self.say("Left alone.", false);
            return;
        }
        self.write();
    }

    fn write(&mut self) {
        self.busy = true;
        self.say("Saving...", false);

        let body = self.body();
        let http = self.http.clone();
        let target = self.target.clone();
        let blob = self.github_blob_sha.clone();
        let events = self.events_in.clone();
        std::thread::spawn(move || {
            let event = if target.github {
                save_to_github(http.as_ref(), &target, &blob, &body)
            } else {
                save_to_relay(http.as_ref(), &target, &body)
            };
            let _ = events.send(event);
        });
    }

    // ---- the two buttons that change the shape of the grid ----

    /// Add a machine typed by hand. `name` is what the input dialog returned.
    pub fn add_machine(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }

        if self
            .machines
            .iter()
            .any(|m| m.to_lowercase() == name.to_lowercase())
        {
            self.say(format!("{name} is already listed."), true);
            return;
        }

        self.machines.push(name.to_string());
        self.rows.push(MachineRow {
            machine: name.to_string(),
            text: name.to_string(),
            colour: Some(GREY),
            tooltip: "Added by hand. It has not checked in.".to_string(),
            ticks: vec![false; self.packs.len()],
        });

        self.say(
            format!("{name} added. Tick what it should take, then Save."),
            false,
        );
    }

    /// Removes the selected machine's row.
    pub fn remove_machine(&mut self) {
        let Some(row) = self.current_row.filter(|row| *row < self.rows.len()) else {
            self.say("Select a machine first.", true);
            return;
        };

        let machine = self.machines.get(row).cloned().unwrap_or_default();
        if machine == ANY {
            self.say(
                "The * row cannot be removed. Untick everything in it instead, \
                 which means an unlisted machine takes nothing.",
                true,
            );
            return;
        }

        self.machines.remove(row);
        self.rows.remove(row);
        self.current_row = None;

        self.say(
            format!("{machine} removed. It will follow the * row, or its own local setting."),
            false,
        );
    }
}

// ---- the conversations ----

/// Reads the assignments, packs and seen machines from a relay.
pub fn load_from_relay(http: &dyn Http, target: &PushTarget) -> Result<Loaded, String> {
    // The manifest carries the assignments and the packs together.
    let reply =
        http.send(Request::new("GET", relay_query(&target.host, "manifest")).authorised(target));
    if reply.status != 200 {
        return Err(if reply.status == 401 {
            "The relay refused that token.".to_string()
        } else {
            format!("Could not read the relay: {}", reply.error_string())
        });
    }

    let answer = qt_json::parse_object(&reply.body);
    let mut loaded = Loaded {
        assignments: (answer.get("assignments").unwrap_or(&Json::Null)).object_or_empty(),
        ..Default::default()
    };

    for value in answer.get("packs").items() {
        let name = value.object_or_empty().get("name").str().to_string();
        if !name.is_empty() && !loaded.packs.contains(&name) {
            loaded.packs.push(name);
        }
    }

    // Who has actually reported in. A relay knows; a repository cannot.
    let clients =
        http.send(Request::new("GET", relay_query(&target.host, "clients")).authorised(target));
    if clients.status == 200 {
        let answer = qt_json::parse_object(&clients.body);
        for value in answer.get("clients").items() {
            let host = value.object_or_empty().get("host").str().to_string();
            if !host.is_empty() && !loaded.seen_machines.contains(&host) {
                loaded.seen_machines.push(host);
            }
        }
    }

    Ok(loaded)
}

/// Reads the assignments and packs from a GitHub repository.
pub fn load_from_github(http: &dyn Http, target: &PushTarget) -> Result<Loaded, String> {
    let reply = http.send(Request::new("GET", target.manifest_url("")).authorised(target));
    if reply.status != 200 {
        return Err(if reply.status == 404 {
            "No such repository, or that token cannot see it.".to_string()
        } else {
            format!("Could not read the repository: {}", reply.error_string())
        });
    }

    let root = qt_json::parse_object(&reply.body);
    if root.get("truncated").bool_or(false) {
        return Err("That repository is too large for one tree listing.".to_string());
    }

    let mut loaded = Loaded::default();

    // A pack is a folder at the root, which is the same rule a client follows.
    for value in root.get("tree").items() {
        let entry = value.object_or_empty();
        let path = entry.get("path").str().to_string();
        let kind = entry.get("type").str().to_string();

        if kind == "blob" && path.eq_ignore_ascii_case("assignments.json") {
            loaded.github_blob_sha = entry.get("sha").str().to_string();
            continue;
        }

        if path.contains('/') || path.starts_with('.') {
            continue;
        }

        if kind == "tree" && !loaded.packs.contains(&path) {
            loaded.packs.push(path);
        }
    }

    if loaded.github_blob_sha.is_empty() {
        // No file yet: a repository nobody has assigned anything in, not a
        // failure, and saving will create it.
        return Ok(loaded);
    }

    let mut request = Request::new(
        "GET",
        format!("{}/git/blobs/{}", target.base(), loaded.github_blob_sha),
    )
    .authorised(target);
    request.header("Accept", "application/vnd.github.raw");

    let blob = http.send(request);
    if blob.status == 200 {
        // A document that is not an object starts from empty. The original says
        // so on the status line, which the grid's own summary then replaces.
        if let Some(Json::Object(map)) = qt_json::document(&blob.body) {
            loaded.assignments = map;
        }
    }

    Ok(loaded)
}

fn save_to_relay(http: &dyn Http, target: &PushTarget, body: &[u8]) -> Event {
    let request = Request::new("POST", relay_query(&target.host, "assignments"))
        .authorised(target)
        .with_body("application/json", body.to_vec());
    let reply = http.send(request);
    let answer = qt_json::parse_object(&reply.body);

    if reply.status != 200 {
        return Event::Saved {
            line: if reply.status == 401 {
                "That token cannot change assignments; the upload token is needed.".to_string()
            } else {
                format!("The relay refused it: {}", answer.get("error").str())
            },
            bad: true,
            blob_sha: None,
        };
    }

    // The relay says what it would not take. Both of these are silent otherwise.
    let mut notes = vec![format!(
        "Saved. {} machine(s).",
        i64::from(answer.get("clients").int_or(0))
    )];

    let dropped: Vec<String> = answer
        .get("dropped")
        .items()
        .iter()
        .map(|v| v.str().to_string())
        .collect();
    if !dropped.is_empty() {
        notes.push(format!("Refused: {}.", dropped.join(", ")));
    }

    let unknown: Vec<String> = answer
        .get("unknownPacks")
        .items()
        .iter()
        .map(|v| v.str().to_string())
        .collect();
    if !unknown.is_empty() {
        notes.push(format!("Not on the relay yet: {}.", unknown.join(", ")));
    }

    Event::Saved {
        line: notes.join("  "),
        bad: !dropped.is_empty(),
        blob_sha: None,
    }
}

/// The commit that writes `assignments.json`.
pub fn github_save_request(target: &PushTarget, blob_sha: &str, body: &[u8]) -> Request {
    let mut commit = JsonObject::new();
    commit.insert("message", Json::from("Update template assignments"));
    commit.insert(
        "content",
        Json::from(base64::engine::general_purpose::STANDARD.encode(body)),
    );

    // Replacing a file needs the blob being replaced.
    if !blob_sha.is_empty() {
        commit.insert("sha", Json::from(blob_sha));
    }
    if !target.branch.is_empty() {
        commit.insert("branch", Json::from(target.branch.as_str()));
    }

    Request::new(
        "PUT",
        format!("{}/contents/assignments.json", target.base()),
    )
    .authorised(target)
    .with_body(
        "application/json",
        qt_json::to_compact(&Json::Object(commit)).into_bytes(),
    )
}

fn save_to_github(http: &dyn Http, target: &PushTarget, blob_sha: &str, body: &[u8]) -> Event {
    let reply = http.send(github_save_request(target, blob_sha, body));
    let answer = qt_json::parse_object(&reply.body);

    if reply.status != 200 && reply.status != 201 {
        let mut why = answer.get("message").str().to_string();
        if reply.status == 409 || reply.status == 422 {
            why = "the file changed in the repository since this was loaded; press Reload"
                .to_string();
        }
        if reply.status == 403 || reply.status == 404 {
            why = "that token cannot write to this repository".to_string();
        }
        return Event::Saved {
            line: format!(
                "GitHub refused it: {}",
                if why.is_empty() {
                    reply.error_string()
                } else {
                    why
                }
            ),
            bad: true,
            blob_sha: None,
        };
    }

    // The new blob, so a second save in the same sitting does not conflict.
    let content = (answer.get("content").unwrap_or(&Json::Null)).object_or_empty();
    Event::Saved {
        line: "Saved. Clients pick it up on their next poll.".to_string(),
        bad: false,
        blob_sha: Some(content.get("sha").str().to_string()),
    }
}
