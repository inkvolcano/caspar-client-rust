//! Runs `tests/scenario.txt` through this crate and compares what happens
//! with what the original client's own functions did with the same script
//! (`oracle/rundown_io`, golden output in `tests/golden/scenario.txt`).
//!
//! The sections named in `DIFFERENT` are the deliberate differences of
//! DIFFERENCES.md: there the port's output is pinned in
//! `tests/golden/differences.txt` and must *not* be the original's.
//! Regenerate that file with `UPDATE_DIFFERENCES=1 cargo test -p
//! caspar-rundown-io --test oracle`.
//!
//! Linux only: the script uses file names, hidden files and a
//! case-sensitive folder the way the oracle's machine has them.
#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use caspar_rundown_io::autosave::{self, AutoSaveTimer};
use caspar_rundown_io::open::{open_request, OpenRequest};
use caspar_rundown_io::prompts::{self, close_prompt};
use caspar_rundown_io::recovery;
use caspar_rundown_io::{
    auto_save_stem_for, Answer, Env, Events, QuitCheck, QuitStep, RecoveryChoice, RecoveryOffer,
    RundownFile, SaveRequest, Session, Store, Tab,
};

const DIFFERENT: [&str; 4] = [
    "save that cannot be written",
    "tick with two rundowns of one name",
    "recovery of a copy that cannot be opened",
    "two clients on one home",
];

type Log = Rc<RefCell<Vec<String>>>;

fn md5(bytes: &[u8]) -> String {
    qtcompat::hash::md5_hex(bytes)
}

/// The oracle's `TreeWidget`: what it holds is the bytes it serialises to.
#[derive(Default)]
struct Rows {
    content: Vec<u8>,
    children: usize,
    log: Log,
}

impl Rows {
    fn set(&mut self, content: Vec<u8>) {
        self.children = usize::from(contains(&content, b"<item"));
        self.content = content;
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

impl Tab for Rows {
    fn top_level_count(&self) -> usize {
        self.children
    }

    fn serialise(&self) -> Vec<u8> {
        self.content.clone()
    }

    fn paste(&mut self, xml: &str) -> Result<(), String> {
        self.log.borrow_mut().push(format!(
            "paste: {} chars, md5 {}",
            xml.encode_utf16().count(),
            md5(xml.as_bytes())
        ));
        if xml.contains("BROKEN") {
            return Err("broken on line 1".to_string());
        }
        self.set(xml.as_bytes().to_vec());
        Ok(())
    }
}

struct Database {
    config: RefCell<HashMap<String, String>>,
    recent: RefCell<Vec<String>>,
    log: Log,
}

impl Store for Database {
    fn config(&self, name: &str) -> String {
        self.config.borrow().get(name).cloned().unwrap_or_default()
    }

    fn open_recent(&self) -> Vec<String> {
        self.recent.borrow().clone()
    }

    fn insert_open_recent(&self, path: &str) {
        self.log.borrow_mut().push(format!("recent+: {path}"));
        let mut recent = self.recent.borrow_mut();
        recent.insert(0, path.to_string());
        recent.truncate(10);
    }

    fn delete_open_recent(&self) {
        self.log.borrow_mut().push("recent cleared".to_string());
        self.recent.borrow_mut().clear();
    }
}

struct Bus(Log);

impl Events for Bus {
    fn status(&mut self, message: &str) {
        self.0.borrow_mut().push(format!("status: {message}"));
    }

    fn active_rundown_changed(&mut self, path: &str) {
        self.0.borrow_mut().push(format!("active: {path}"));
    }

    fn warning(&mut self, title: &str, text: &str) {
        self.0
            .borrow_mut()
            .push(format!("warning: {title} | {text}"));
    }
}

struct OpenTab {
    name: String,
    pane: usize,
    text: String,
    file: RundownFile,
    rows: Rows,
}

struct Client {
    t: String,
    home: String,
    log: Log,
    database: Database,
    tabs: Vec<OpenTab>,
    focused: usize,
    answers: VecDeque<String>,
    timer: AutoSaveTimer,
    made: usize,
    /// Running clients by number (`client N`), each a [`Session`] on its own
    /// spelling of the one home.
    sessions: HashMap<String, Session>,
}

fn unescape(text: &str) -> Vec<u8> {
    let input = text.as_bytes();
    let mut bytes = Vec::new();
    let mut i = 0;
    while i < input.len() {
        if input[i] != b'\\' || i + 1 >= input.len() {
            bytes.push(input[i]);
            i += 1;
            continue;
        }
        i += 1;
        match input[i] {
            b'n' => bytes.push(b'\n'),
            b'r' => bytes.push(b'\r'),
            b's' => bytes.push(b' '),
            b'0' => {}
            b'x' => {
                let hex = std::str::from_utf8(&input[i + 1..i + 3]).unwrap();
                bytes.push(u8::from_str_radix(hex, 16).unwrap());
                i += 2;
            }
            other => bytes.push(other),
        }
        i += 1;
    }
    bytes
}

fn unescape_text(text: &str) -> String {
    String::from_utf8(unescape(text)).unwrap()
}

/// `QString::section(' ', n, n)` and `section(' ', n)`.
fn word(line: &str, n: usize) -> &str {
    line.split(' ').nth(n).unwrap_or("")
}

fn from_word(line: &str, n: usize) -> &str {
    let mut rest = line;
    for _ in 0..n {
        match rest.split_once(' ') {
            Some((_, after)) => rest = after,
            None => return "",
        }
    }
    rest
}

/// Replaces `dddd-dd-dd dddddd`, the stamp in a version's name.
fn mask_stamp(name: &str) -> String {
    const SHAPE: &[u8] = b"dddd-dd-dd dddddd";
    let bytes = name.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let matches = bytes.len() - i >= SHAPE.len()
            && SHAPE
                .iter()
                .zip(&bytes[i..])
                .all(|(shape, byte)| match shape {
                    b'd' => byte.is_ascii_digit(),
                    other => other == byte,
                });
        if matches {
            out.push_str("<STAMP>");
            i += SHAPE.len();
        } else {
            let len = name[i..].chars().next().unwrap().len_utf8();
            out.push_str(&name[i..i + len]);
            i += len;
        }
    }
    out
}

fn nullable(value: Option<String>) -> String {
    match value {
        Some(value) if value.encode_utf16().count() > 200 => {
            format!("<{} chars>", value.encode_utf16().count())
        }
        Some(value) => format!("\"{value}\""),
        None => "<null>".to_string(),
    }
}

impl Client {
    fn out(&self, line: impl Into<String>) {
        self.log.borrow_mut().push(line.into());
    }

    fn reset(&mut self) {
        self.tabs.clear();
        self.focused = 0;
        self.database.config.borrow_mut().clear();
        self.database.recent.borrow_mut().clear();
        self.answers.clear();
        self.timer = AutoSaveTimer::new();
        self.made = 0;
    }

    fn next_answer(&mut self) -> String {
        self.answers
            .pop_front()
            .unwrap_or_else(|| "<none>".to_string())
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.name == name)
    }

    fn add_tab(&mut self, name: &str, pane: usize, text: &str) -> usize {
        self.tabs.push(OpenTab {
            name: name.to_string(),
            pane,
            text: text.to_string(),
            file: RundownFile::new(),
            rows: Rows {
                log: self.log.clone(),
                ..Rows::default()
            },
        });
        self.tabs.len() - 1
    }

    /// The tabs of one pane, in tab order.
    fn pane(&self, pane: usize) -> Vec<usize> {
        (0..self.tabs.len())
            .filter(|&i| self.tabs[i].pane == pane)
            .collect()
    }

    fn save(&mut self, at: usize, save_as: bool) {
        let mut bus = Bus(self.log.clone());
        let mut env = Env {
            store: &self.database,
            events: &mut bus,
            home: &self.home,
            now: chrono::Local::now().naive_local(),
        };
        let tab = &mut self.tabs[at];
        let path = match tab.file.save_request(save_as, &tab.rows, &env) {
            SaveRequest::Nothing => return,
            SaveRequest::Path(path) => path,
            SaveRequest::Ask(dialog) => {
                let answer = self
                    .answers
                    .pop_front()
                    .unwrap_or_else(|| "<none>".to_string());
                self.log.borrow_mut().push(format!(
                    "save dialog: {} | {} | {} -> {answer}",
                    dialog.title, dialog.directory, dialog.filter
                ));
                answer
            }
        };
        tab.file.save_to(&path, &tab.rows, &mut env);
    }

    fn state(&self, tab: &OpenTab) {
        self.out(format!(
            "state: active={} hash={} unsaved={} autoSaveHash={} autoSavePath={}",
            tab.file.active_rundown(),
            tab.file.hex_hash(),
            if tab.file.check_for_save(&tab.rows) {
                "yes"
            } else {
                "no"
            },
            tab.file.auto_save_hash(),
            tab.file.auto_save_path(),
        ));
    }

    fn list(&self, path: &str, indent: &str) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        let mut lines: Vec<(String, Option<String>)> = Vec::new();
        for entry in entries.flatten() {
            let name = mask_stamp(&entry.file_name().into_string().unwrap());
            // A running Rust client's claim on the folder (Session): its
            // name holds a process id, and the C++ client has none.
            if name.starts_with(".session-") {
                continue;
            }
            let full = entry.path().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                lines.push((format!("{name}/"), Some(full)));
            } else {
                let bytes = self.portable(fs::read(&full).unwrap());
                lines.push((
                    format!("{name} {} bytes, md5 {}", bytes.len(), md5(&bytes)),
                    None,
                ));
            }
        }
        lines.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
        for (line, folder) in lines {
            self.out(format!("{indent}{line}"));
            if let Some(folder) = folder {
                self.list(&folder, &format!("{indent}  "));
            }
        }
    }

    /// A recovery copy names the rundown's path, which starts with the
    /// scratch folder: written as $T, so sizes and hashes do not depend on
    /// where that is.
    fn portable(&self, bytes: Vec<u8>) -> Vec<u8> {
        let needle = qtcompat::percent::to_percent_encoding(self.t.as_bytes());
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(&needle) {
                out.extend_from_slice(b"$T");
                i += needle.len();
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        out
    }

    fn box_line(&mut self, title: &str, text: &str, informative: &str, buttons: &str) -> String {
        let answer = self.next_answer();
        let mut line = format!("box: {title} | {text}");
        if !informative.is_empty() {
            line.push_str(&format!(" | {informative}"));
        }
        self.out(format!("{line} | {buttons} -> {answer}"));
        answer
    }

    fn ask(&mut self, prompt: &prompts::Prompt) -> Answer {
        let buttons = prompts::BUTTONS.map(|(label, _)| label).join(" / ");
        let answer = self.box_line(prompt.title, &prompt.text, "", &buttons);
        prompts::BUTTONS
            .iter()
            .find(|(label, _)| *label == answer)
            .map_or(Answer::Cancel, |(_, answer)| *answer)
    }

    fn quit(&mut self) -> bool {
        let mut order = self.pane(0);
        order.extend(self.pane(1));
        let names: Vec<String> = order.iter().map(|&i| self.tabs[i].name.clone()).collect();
        let mut check = QuitCheck::new(names);
        loop {
            let home = self.home.clone();
            let step = check.next(&home, |name| {
                let tab = &self.tabs[self.index(name)?];
                Some((tab.file.check_for_save(&tab.rows), tab.text.clone()))
            });
            match step {
                QuitStep::Ask(_, prompt) => {
                    let answer = self.ask(&prompt);
                    match check.answer(answer) {
                        Some(QuitStep::Save(name)) => {
                            let at = self.index(&name).unwrap();
                            self.save(at, false);
                        }
                        Some(QuitStep::Abort) => return false,
                        _ => {}
                    }
                }
                QuitStep::Quit => return true,
                QuitStep::Abort => return false,
                QuitStep::Save(_) => unreachable!(),
            }
        }
    }

    fn close(&mut self, pane: usize, index: i64) {
        let tabs = self.pane(pane);
        if index < 0 || index as usize >= tabs.len() {
            return;
        }
        let at = tabs[index as usize];
        if self.tabs[at].file.check_for_save(&self.tabs[at].rows) {
            let prompt = close_prompt(&self.tabs[at].text);
            match self.ask(&prompt) {
                Answer::Yes => self.save(at, false),
                Answer::Cancel => return,
                Answer::No => {}
            }
        }
        let closed = self.tabs.remove(at);
        self.out(format!("tab closed: {}", closed.name));
    }

    fn recover(&mut self) {
        let Some(offer) = RecoveryOffer::pending(&self.home) else {
            return;
        };
        let buttons = recovery::BUTTONS
            .map(|(label, choice)| {
                if choice == RecoveryChoice::Open {
                    format!("[{label}]")
                } else {
                    label.to_string()
                }
            })
            .join(" / ");
        let answer = self.box_line(offer.title, &offer.text, offer.informative, &buttons);
        let choice = recovery::BUTTONS
            .iter()
            .find(|(label, _)| *label == answer)
            .map_or(RecoveryChoice::NotNow, |(_, choice)| *choice);

        let home = self.home.clone();
        offer.resolve(choice, &home, |entry| {
            self.made += 1;
            let name = format!("r{}", self.made);
            let at = self.add_tab(&name, self.focused, "New Rundown");
            self.out(format!("new tab: {name}"));

            let mut bus = Bus(self.log.clone());
            let mut env = Env {
                store: &self.database,
                events: &mut bus,
                home: &self.home,
                now: chrono::Local::now().naive_local(),
            };
            let tab = &mut self.tabs[at];
            tab.file.open_auto_save_copy(
                &entry.path,
                entry.original.as_deref(),
                &mut tab.rows,
                &mut env,
            )
        });
    }

    fn open_event(&mut self, event_path: &str) {
        let path = match open_request(event_path, &self.database, &self.home) {
            OpenRequest::Path(path) => path,
            OpenRequest::Ask(dialog) => {
                let answer = self.next_answer();
                self.out(format!(
                    "open dialog: {} | {} | {} -> {answer}",
                    dialog.title, dialog.directory, dialog.filter
                ));
                answer
            }
        };
        if path.is_empty() {
            return;
        }

        // RundownWidget::openRundown: a new tab, the tab text, then the file.
        self.made += 1;
        let name = format!("o{}", self.made);
        let at = self.add_tab(&name, self.focused, "New Rundown");
        self.out(format!("active: {path}"));
        self.open(at, &path);
        self.out(format!("new tab: {name}"));
    }

    fn open(&mut self, at: usize, path: &str) {
        let mut bus = Bus(self.log.clone());
        let mut env = Env {
            store: &self.database,
            events: &mut bus,
            home: &self.home,
            now: chrono::Local::now().naive_local(),
        };
        let tab = &mut self.tabs[at];
        tab.file.open(path, &mut tab.rows, &mut env);
    }

    fn run(&mut self, line: &str) {
        let command = word(line, 0);
        let a = unescape_text(&word(line, 1).replace("$T", &self.t));
        let rest = from_word(line, 2).replace("$T", &self.t);
        let b = word(&rest, 0).to_string();
        let tab = self.index(&a);

        match command {
            "reset" => self.reset(),
            "wipe" => {
                let _ = fs::remove_dir_all(&a);
            }
            "mkdir" => fs::create_dir_all(&a).unwrap(),
            "rm" => {
                let _ = fs::remove_file(&a);
            }
            "write" => {
                if let Some(parent) = std::path::Path::new(&a).parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&a, unescape(&rest));
            }
            "writelong" => {
                let mut bytes = b"<!-- casparcg-client autosave of: ".to_vec();
                bytes.extend(std::iter::repeat_n(b'a', b.parse().unwrap()));
                bytes.extend_from_slice(b" -->\n<items/>");
                fs::write(&a, bytes).unwrap();
            }
            "config" => {
                self.database.config.borrow_mut().insert(a, rest);
            }
            "answer" => {
                let answer = unescape_text(&from_word(line, 1).replace("$T", &self.t));
                self.answers.push_back(answer);
            }
            "tab" => {
                self.add_tab(&a, usize::from(b == "1"), from_word(&rest, 1));
            }
            "focus" => self.focused = usize::from(a == "1"),
            "content" => self.tabs[tab.unwrap()].rows.set(unescape(&rest)),
            "repository" => {
                self.tabs[tab.unwrap()]
                    .file
                    .set_repository_rundown(b == "1");
            }
            "open" => self.open(tab.unwrap(), &rest),
            "save" => self.save(tab.unwrap(), false),
            "saveas" => self.save(tab.unwrap(), true),
            "state" => match tab {
                Some(at) => self.state(&self.tabs[at]),
                None => self.out("state: no such tab"),
            },
            "autosave" => {
                let tab = &mut self.tabs[tab.unwrap()];
                let written = tab.file.write_auto_save_copy(&rest, &tab.rows);
                self.out(format!("written: {}", if written { "yes" } else { "no" }));
            }
            "stem" => {
                let active = unescape_text(from_word(line, 1));
                self.out(format!("stem: {}", auto_save_stem_for(&active)));
            }
            "ls" => self.list(&a, "  "),
            "cat" => match fs::read(&a) {
                Err(_) => self.out("cat: <missing>"),
                Ok(bytes) => {
                    let mut text = String::new();
                    for byte in self.portable(bytes) {
                        if (0x20..0x7f).contains(&byte) && byte != b'\\' {
                            text.push(byte as char);
                        } else {
                            text.push_str(&format!("\\x{byte:02x}"));
                        }
                    }
                    self.out(format!("cat: {text}"));
                }
            },
            "recent" => self.out(format!(
                "recent: {}",
                self.database.open_recent().join(" | ")
            )),
            "directory" => self.out(format!("directory: {}", autosave::directory(&self.home))),
            "enabled" => self.out(format!(
                "enabled: {}",
                if autosave::enabled(&self.database) {
                    "yes"
                } else {
                    "no"
                }
            )),
            "minutes" => self.out(format!("minutes: {}", autosave::minutes(&self.database))),
            "pending" => {
                for path in autosave::pending(&self.home) {
                    let original = nullable(autosave::original_path(&path));
                    self.out(format!("pending: {path} original={original}"));
                }
            }
            "original" => self.out(format!(
                "original: {}",
                nullable(autosave::original_path(&a))
            )),
            "clear" => autosave::clear(&self.home),
            // `client N`: client N acts from here on (it starts if it is not
            // running), on the same home spelt its own way so that one
            // process can hold two sessions. `client N crash` ends it the
            // way a crash does; `client none` ends them all cleanly.
            "client" => {
                let base = format!("{}/home", self.t);
                if a == "none" {
                    self.sessions.clear();
                    self.home = base;
                } else if b == "crash" {
                    if let Some(session) = self.sessions.remove(&a) {
                        session.end_as_a_crash();
                    }
                } else {
                    let n: usize = a.parse().unwrap();
                    self.home = format!("{base}{}", "/.".repeat(n - 1));
                    if !self.sessions.contains_key(&a) {
                        let session = Session::claim(&self.home).expect("session");
                        self.sessions.insert(a, session);
                    }
                }
            }
            "apply" => {
                self.timer.apply(&self.database, &self.home, Instant::now());
                match self.timer.interval() {
                    Some(interval) => self.out(format!("timer: start {}", interval.as_millis())),
                    None => self.out("timer: stop"),
                }
            }
            "tick" => {
                let mut bus = Bus(self.log.clone());
                let mut env = Env {
                    store: &self.database,
                    events: &mut bus,
                    home: &self.home,
                    now: chrono::Local::now().naive_local(),
                };
                // The primary pane's tabs first, then the secondary's.
                let (primary, secondary): (Vec<_>, Vec<_>) =
                    self.tabs.iter_mut().partition(|tab| tab.pane == 0);
                autosave::tick(
                    &mut env,
                    primary
                        .into_iter()
                        .chain(secondary)
                        .map(|tab| (&mut tab.file, &tab.rows as &dyn Tab)),
                );
            }
            "quit" => {
                let quit = self.quit();
                self.out(format!("quit: {}", if quit { "yes" } else { "no" }));
            }
            "close" => self.close(usize::from(a == "1"), b.parse().unwrap()),
            "recover" => self.recover(),
            "openevent" => {
                let path = from_word(line, 1).replace("$T", &self.t);
                self.open_event(&path);
            }
            other => panic!("unknown command: {other}"),
        }
    }
}

fn esc(text: &str, t: &str) -> String {
    text.replace(t, "$T")
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

/// Runs the script; the output by section.
fn sections() -> &'static BTreeMap<String, Vec<String>> {
    static SECTIONS: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    SECTIONS.get_or_init(|| {
        let scratch = tempfile::tempdir().unwrap();
        let t = fs::canonicalize(scratch.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        fs::create_dir_all(format!("{t}/home")).unwrap();
        // The script opens one rundown by a relative path.
        std::env::set_current_dir(&t).unwrap();

        let log: Log = Log::default();
        let mut client = Client {
            home: format!("{t}/home"),
            t: t.clone(),
            log: log.clone(),
            database: Database {
                config: RefCell::default(),
                recent: RefCell::default(),
                log: log.clone(),
            },
            tabs: Vec::new(),
            focused: 0,
            answers: VecDeque::new(),
            timer: AutoSaveTimer::new(),
            made: 0,
            sessions: HashMap::new(),
        };

        let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut current = String::new();
        for line in include_str!("scenario.txt").split('\n') {
            if line.is_empty() || line.starts_with("; ") {
                continue;
            }
            if let Some(name) = line.strip_prefix("# ") {
                current = name.to_string();
                sections.entry(current.clone()).or_default();
                continue;
            }
            log.borrow_mut().push(format!("> {line}"));
            client.run(line);
            let lines: Vec<String> = log.borrow_mut().drain(..).map(|l| esc(&l, &t)).collect();
            sections.get_mut(&current).unwrap().extend(lines);
        }
        std::env::set_current_dir("/").unwrap();
        sections
    })
}

fn parse(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current = String::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("# ") {
            current = name.to_string();
            sections.entry(current.clone()).or_default();
        } else {
            sections.get_mut(&current).unwrap().push(line.to_string());
        }
    }
    sections
}

fn golden() -> BTreeMap<String, Vec<String>> {
    parse(include_str!("golden/scenario.txt"))
}

fn assert_same(name: &str, ours: &[String], theirs: &[String]) {
    for (number, (a, b)) in ours.iter().zip(theirs).enumerate() {
        assert_eq!(a, b, "section \"{name}\", line {}", number + 1);
    }
    assert_eq!(ours.len(), theirs.len(), "section \"{name}\": length");
}

// difference: rundown-io/recovered-rundown-never-had-file-listed
// difference: rundown-io/recovery-copy-stays-folder-after-rundown
// difference: rundown-io/yes-quit-prompt-rundown-without-file
// difference: rundown-io/opening-file-drops-every-carriage-return
// difference: rundown-io/opening-file-cannot-read-does-nothing
#[test]
fn the_script_runs_as_it_does_in_the_original() {
    let ours = sections();
    let golden = golden();
    assert_eq!(
        ours.keys().collect::<Vec<_>>(),
        golden.keys().collect::<Vec<_>>()
    );
    let mut compared = 0;
    for (name, theirs) in &golden {
        if DIFFERENT.contains(&name.as_str()) {
            continue;
        }
        assert_same(name, &ours[name], theirs);
        compared += theirs.len();
    }
    assert!(compared > 700, "only {compared} lines compared");
}

// difference: rundown-io/save-cannot-written-says-so
// difference: rundown-io/two-rundowns-one-name-each-get
// difference: rundown-io/recovery-copy-cannot-opened-kept
// difference: rundown-io/message-damaged-recovery-copy-names-copy
// difference: rundown-io/two-clients-keep-their-copies
#[test]
fn the_deliberate_differences_are_the_ones_written_down() {
    let ours = sections();
    let golden = golden();

    let mut text = String::new();
    for name in DIFFERENT {
        text.push_str(&format!("# {name}\n"));
        for line in &ours[name] {
            text.push_str(line);
            text.push('\n');
        }
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/differences.txt");
    if std::env::var_os("UPDATE_DIFFERENCES").is_some() {
        fs::write(path, &text).unwrap();
    }
    let pinned = parse(&fs::read_to_string(path).unwrap());

    for name in DIFFERENT {
        assert_same(name, &ours[name], &pinned[name]);
        assert_ne!(
            ours[name], golden[name],
            "section \"{name}\" is no longer different from the original: drop it from DIFFERENT and DIFFERENCES.md"
        );
    }
}
