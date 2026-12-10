//! Which recovery copies belong to a client that is running now (work item
//! 292).
//!
//! Neither client has a single-instance guard, so two can run on one home
//! (`~/.CasparCG/Client/AutoSave` is the same folder for both). The C++
//! client treats every copy in the folder as its own: a clean quit of one
//! client removes the other's copies, two rundowns of one name in two
//! clients overwrite each other's copy, and a client that starts while
//! another runs offers that client's live copies for recovery (and removes
//! them after Open or Delete).
//!
//! A [`Session`] is the running client's claim on the folder: a hidden file
//! `.session-<id>.lock` that it keeps locked while it runs, and
//! `.session-<id>.copies` listing the copies it has written. Another client
//! leaves the listed copies alone while the lock is held. When the client
//! ends without a clean quit, the operating system lets go of the lock, and
//! the next client to look sees the session has ended: its copies are then
//! everyone's, offered for recovery as before. The C++ client never sees
//! these files (Qt's `entryList` leaves hidden files out, and the names do
//! not end in `.xml`), so it behaves as it always did.
//!
//! One session per home per process: a process is one client. Tests that
//! need two clients in one process give the same folder two spellings
//! (`<home>` and `<home>/.`).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File, TryLockError};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::autosave;

const PREFIX: &str = ".session-";
const LOCK: &str = ".lock";
const COPIES: &str = ".copies";

struct Claimed {
    id: String,
    directory: String,
    /// Held locked while the client runs.
    _lock: File,
    /// File names of the copies written, as written.
    owned: BTreeSet<String>,
}

impl Claimed {
    fn lock_path(&self) -> String {
        format!("{}/{PREFIX}{}{LOCK}", self.directory, self.id)
    }

    fn copies_path(&self) -> String {
        format!("{}/{PREFIX}{}{COPIES}", self.directory, self.id)
    }

    fn write_list(&self) {
        let mut text = String::new();
        for name in &self.owned {
            text.push_str(name);
            text.push('\n');
        }
        // Written beside and renamed, so another client never reads half a
        // list; if the rename is refused (Windows, the file open in a reader
        // at that moment), written in place.
        let path = self.copies_path();
        let part = format!("{path}.part");
        if fs::write(&part, &text).is_ok() && fs::rename(&part, &path).is_ok() {
            return;
        }
        let _ = fs::remove_file(&part);
        let _ = fs::write(&path, &text);
    }
}

fn sessions() -> MutexGuard<'static, HashMap<String, Claimed>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Claimed>>> = OnceLock::new();
    SESSIONS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// The running client's claim on the recovery folder under one home. Ends
/// cleanly (its files removed) when dropped.
#[derive(Debug)]
pub struct Session {
    home: String,
}

impl Session {
    /// Claims the folder under `home` for this client. `None` when the folder
    /// cannot be made or the lock cannot be taken (a read-only home, a share
    /// without locks): the client then works as the C++ one does.
    pub fn claim(home: &str) -> Option<Session> {
        let mut sessions = sessions();
        if sessions.contains_key(home) {
            return None;
        }
        let directory = autosave::directory(home);
        fs::create_dir_all(&directory).ok()?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let id = format!("{}-{nanos}", std::process::id());
        // Locked before the list exists: a lock file without a list is a
        // client starting, which others leave alone (see `held_by_others`).
        let lock_path = format!("{directory}/{PREFIX}{id}{LOCK}");
        let lock = File::create(&lock_path).ok()?;
        if lock.try_lock().is_err() {
            let _ = fs::remove_file(&lock_path);
            return None;
        }
        let claimed = Claimed {
            id,
            directory,
            _lock: lock,
            owned: BTreeSet::new(),
        };
        claimed.write_list();
        sessions.insert(home.to_string(), claimed);
        Some(Session {
            home: home.to_string(),
        })
    }

    /// The home it was claimed under.
    pub fn home(&self) -> &str {
        &self.home
    }

    /// Lets go the way a crash does: the lock goes, the files stay, and the
    /// next client to look offers the copies for recovery. For tests.
    pub fn end_as_a_crash(self) {
        let claimed = sessions().remove(&self.home);
        drop(claimed);
        std::mem::forget(self);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(claimed) = sessions().remove(&self.home) {
            let (copies, lock) = (claimed.copies_path(), claimed.lock_path());
            // Closed first: Windows does not remove a file that is open.
            drop(claimed);
            let _ = fs::remove_file(copies);
            let _ = fs::remove_file(lock);
        }
    }
}

/// Whether this process has a session under `home`.
pub(crate) fn active(home: &str) -> bool {
    sessions().contains_key(home)
}

/// Notes a copy (its file name) as this client's.
pub(crate) fn own(home: &str, name: &str) {
    if let Some(claimed) = sessions().get_mut(home) {
        if claimed.owned.insert(name.to_string()) {
            claimed.write_list();
        }
    }
}

/// A copy (its file name) this client removed.
pub(crate) fn disown(home: &str, name: &str) {
    if let Some(claimed) = sessions().get_mut(home) {
        if claimed.owned.remove(name) {
            claimed.write_list();
        }
    }
}

/// Every copy this client removed.
pub(crate) fn disown_all(home: &str) {
    if let Some(claimed) = sessions().get_mut(home) {
        if !claimed.owned.is_empty() {
            claimed.owned.clear();
            claimed.write_list();
        }
    }
}

/// The copies (file names, lower case) this client wrote.
pub(crate) fn mine(home: &str) -> HashSet<String> {
    sessions()
        .get(home)
        .map(|claimed| claimed.owned.iter().map(|n| n.to_lowercase()).collect())
        .unwrap_or_default()
}

/// The copies (file names, lower case) that other running clients wrote.
/// Sessions that ended without a clean quit are tidied away here, which
/// hands their copies to recovery.
pub(crate) fn held_by_others(home: &str) -> HashSet<String> {
    let own_id = sessions().get(home).map(|claimed| claimed.id.clone());
    let directory = autosave::directory(home);
    let mut held = HashSet::new();
    let Ok(entries) = fs::read_dir(&directory) else {
        return held;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(id) = name
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.strip_suffix(LOCK))
        else {
            continue;
        };
        if own_id.as_deref() == Some(id) {
            continue;
        }
        let lock_path = format!("{directory}/{name}");
        let copies_path = format!("{directory}/{PREFIX}{id}{COPIES}");
        let running = match File::open(&lock_path) {
            Ok(file) => match file.try_lock_shared() {
                Ok(()) => false,
                Err(TryLockError::WouldBlock) => true,
                // Cannot tell: leave its copies alone.
                Err(TryLockError::Error(_)) => true,
            },
            Err(_) => true,
        };
        if !running {
            // Ended. A lock file with no list yet is a client between
            // taking its lock and writing the list: leave it.
            if Path::new(&copies_path).exists() {
                let _ = fs::remove_file(&copies_path);
                let _ = fs::remove_file(&lock_path);
            }
            continue;
        }
        if let Ok(text) = fs::read_to_string(&copies_path) {
            held.extend(
                text.lines()
                    .filter(|line| !line.is_empty())
                    .map(str::to_lowercase),
            );
        }
    }
    held
}

/// Whether a file in the folder (`<stem>.xml` or `<stem>.xml.part`) is a copy
/// in `held`.
pub(crate) fn is_held(held: &HashSet<String>, file_name: &str) -> bool {
    let name = file_name.to_lowercase();
    let name = name.strip_suffix(".part").unwrap_or(&name);
    held.contains(name)
}
