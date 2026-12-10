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
//! a crash's, offered for recovery at the next start. A clean quit of
//! another client keeps them until Open or Delete in the recovery offer
//! deals with them; then the ended session's files go too. The C++ client never sees
//! these files (Qt's `entryList` leaves hidden files out, and the names do
//! not end in `.xml`), so it behaves as it always did.
//!
//! One session per home per process: a process is one client. Tests that
//! need two clients in one process give the same folder two spellings
//! (`<home>` and `<home>/.`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, TryLockError};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::autosave;

const PREFIX: &str = ".session-";
const LOCK: &str = ".lock";
const COPIES: &str = ".copies";
/// How often [`Session::claim`] tries for its lock, 10 ms apart, while
/// another client's scan holds it shared.
const CLAIM_TRIES: u32 = 100;
/// A lock file with no list that is older than this is a client that ended
/// while starting, not one starting now.
const STARTING: Duration = Duration::from_secs(60);

struct Claimed {
    id: String,
    directory: String,
    /// Held locked while the client runs.
    _lock: File,
    /// File names of the copies written, as written, with what the file
    /// looked like after this client last wrote it.
    owned: BTreeMap<String, Option<Stamp>>,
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
        for name in self.owned.keys() {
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
        // Another client scanning the folder takes a shared lock on every
        // lock file for a moment, this one included: wait that out.
        let mut tries = 0;
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if tries < CLAIM_TRIES => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => {
                    let _ = fs::remove_file(&lock_path);
                    return None;
                }
            }
        }
        let claimed = Claimed {
            id,
            directory,
            _lock: lock,
            owned: BTreeMap::new(),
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
        if claimed.owned.insert(name.to_string(), None).is_none() {
            claimed.write_list();
        }
    }
}

/// A copy (its file name) this client has just written in full: what the
/// file looks like now is what [`mine`] expects of it.
pub(crate) fn wrote(home: &str, name: &str) {
    if let Some(claimed) = sessions().get_mut(home) {
        let stamp = stamp(&format!("{}/{name}", claimed.directory));
        if let Some(entry) = claimed.owned.get_mut(name) {
            *entry = stamp;
        }
    }
}

/// When a file was last written, and its size.
type Stamp = (SystemTime, u64);

fn stamp(path: &str) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// A copy (its file name) this client removed.
pub(crate) fn disown(home: &str, name: &str) {
    if let Some(claimed) = sessions().get_mut(home) {
        if claimed.owned.remove(name).is_some() {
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

/// The copies (file names, lower case) this client wrote. A listed copy
/// that is no longer in the folder (removed by a C++ client's clean quit,
/// or never written because the write failed), or that was written since
/// by someone else (a C++ client, after removing it), is dropped from the
/// list first, so the other's copy is not taken for this client's.
pub(crate) fn mine(home: &str) -> HashSet<String> {
    let mut sessions = sessions();
    let Some(claimed) = sessions.get_mut(home) else {
        return HashSet::new();
    };
    let directory = claimed.directory.clone();
    let before = claimed.owned.len();
    claimed.owned.retain(|name, written| {
        let path = format!("{directory}/{name}");
        match written {
            Some(written) => stamp(&path).as_ref() == Some(written),
            None => Path::new(&path).exists() || Path::new(&format!("{path}.part")).exists(),
        }
    });
    if claimed.owned.len() != before {
        claimed.write_list();
    }
    claimed.owned.keys().map(|n| n.to_lowercase()).collect()
}

/// The copies (file names, lower case) that other clients listed.
#[derive(Debug, Default)]
pub(crate) struct Others {
    /// Listed by a client that is running: its live work, left alone.
    pub running: HashSet<String>,
    /// Listed by a client that ended without a clean quit: a crash's work,
    /// offered for recovery at the next start and kept until Open or Delete
    /// deals with it.
    pub ended: HashSet<String>,
}

impl Others {
    /// Both kinds.
    pub fn all(&self) -> HashSet<String> {
        self.running.union(&self.ended).cloned().collect()
    }
}

/// The copies that other running clients wrote ([`Others::running`]).
pub(crate) fn held_by_others(home: &str) -> HashSet<String> {
    others(home).running
}

/// What the other clients' sessions list. An ended session whose copies are
/// all gone (opened or deleted from the recovery offer) is tidied away here.
pub(crate) fn others(home: &str) -> Others {
    let own_id = sessions().get(home).map(|claimed| claimed.id.clone());
    let directory = autosave::directory(home);
    let mut others = Others::default();
    let Ok(entries) = fs::read_dir(&directory) else {
        return others;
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
        let listed: Option<Vec<String>> = fs::read_to_string(&copies_path).ok().map(|text| {
            text.lines()
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect()
        });
        if running {
            if let Some(listed) = listed {
                others
                    .running
                    .extend(listed.iter().map(|n| n.to_lowercase()));
            }
            continue;
        }
        let Some(listed) = listed else {
            // A lock file with no list yet is a client between taking its
            // lock and writing the list: leave it, unless it is old.
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|modified| modified.elapsed().ok())
                .is_some_and(|age| age > STARTING);
            if old {
                let _ = fs::remove_file(&lock_path);
            }
            continue;
        };
        let left: Vec<&String> = listed
            .iter()
            .filter(|n| {
                Path::new(&format!("{directory}/{n}")).exists()
                    || Path::new(&format!("{directory}/{n}.part")).exists()
            })
            .collect();
        if left.is_empty() {
            let _ = fs::remove_file(&copies_path);
            let _ = fs::remove_file(&lock_path);
        } else {
            others.ended.extend(left.iter().map(|n| n.to_lowercase()));
        }
    }
    others
}

/// Whether a file in the folder (`<stem>.xml` or `<stem>.xml.part`) is a copy
/// in `held`.
pub(crate) fn is_held(held: &HashSet<String>, file_name: &str) -> bool {
    let name = file_name.to_lowercase();
    let name = name.strip_suffix(".part").unwrap_or(&name);
    held.contains(name)
}
