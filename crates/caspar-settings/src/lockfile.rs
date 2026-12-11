//! `QLockFile`, as `QSettings` takes it around writing an INI file
//! (`<file>.lock`, Qt 6.4 `qlockfile.cpp` and `qlockfile_unix.cpp`).
//!
//! The file holds five lines: the process id, the executable's file name,
//! the host name, `QSysInfo::machineUniqueId()` and
//! `QSysInfo::bootUniqueId()`. A lock is stale when its process is gone (on
//! this machine, since this boot) or it is older than 30 seconds; a stale
//! lock is removed under `<file>.lock.rmlock`. So the C++ and Rust Push
//! tools never write the same settings file at once, and each clears a lock
//! the other left behind.
//!
//! Not ported: the `flock` Qt also takes on the open file. It only stops a
//! remover between its stale check and its unlink, and a lock whose process
//! is running is never stale here or in Qt.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// `QLockFile`'s default `staleLockTime`.
pub const STALE_LOCK_TIME: Duration = Duration::from_secs(30);

/// A held or wanted lock file.
#[derive(Debug)]
pub struct LockFile {
    path: PathBuf,
    held: bool,
}

/// What a lock file says about its holder (`getLockInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockInfo {
    /// The holder's process id.
    pub pid: i64,
    /// Its executable's file name.
    pub app_name: String,
    /// Its host name.
    pub host_name: String,
    /// Its machine id; empty from Qt before 5.10.
    pub host_id: Vec<u8>,
    /// Its boot id; empty from Qt before 5.10.
    pub boot_id: Vec<u8>,
}

impl LockFile {
    /// A lock at `path`, not taken yet.
    pub fn new(path: impl Into<PathBuf>) -> LockFile {
        LockFile {
            path: path.into(),
            held: false,
        }
    }

    /// The lock file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `lock()`: waits however long it takes, removing a stale lock.
    pub fn lock(&mut self) -> io::Result<()> {
        self.try_lock(None)
    }

    /// `tryLock(timeout)`; `None` waits for ever. Sleeps 100 ms at first,
    /// doubling up to 5 s, as Qt does.
    pub fn try_lock(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        let start = std::time::Instant::now();
        let mut sleep = Duration::from_millis(100);
        loop {
            match self.try_lock_once() {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if is_apparently_stale(&self.path) {
                        let mut remover = LockFile::new(rmlock_path(&self.path));
                        // Qt takes the remover with tryLock(), whose own stale
                        // check clears a remover left by a killed process.
                        if remover.try_lock(Some(Duration::ZERO)).is_ok()
                            && is_apparently_stale(&self.path)
                            && std::fs::remove_file(&self.path).is_ok()
                        {
                            continue;
                        }
                    }
                }
                Err(e) => return Err(e),
            }
            let wait = match timeout {
                Some(limit) => {
                    let left = limit.saturating_sub(start.elapsed());
                    if left.is_zero() {
                        return Err(io::Error::new(
                            io::ErrorKind::WouldBlock,
                            "the lock is held by another process",
                        ));
                    }
                    sleep.min(left)
                }
                None => sleep,
            };
            std::thread::sleep(wait);
            if sleep < Duration::from_secs(5) {
                sleep *= 2;
            }
        }
    }

    /// `tryLock_sys`: create the file, or fail if it is there.
    fn try_lock_once(&mut self) -> io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&self.path)?;
        if let Err(e) = file.write_all(&contents()) {
            drop(file);
            let _ = std::fs::remove_file(&self.path);
            return Err(e);
        }
        // "Sync to disk if possible. Ignore errors (e.g. not supported)."
        let _ = file.sync_data();
        self.held = true;
        Ok(())
    }

    /// `unlock()`: removes the file if this holds it.
    pub fn unlock(&mut self) {
        if std::mem::take(&mut self.held) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl Drop for LockFile {
    fn drop(&mut self) {
        self.unlock();
    }
}

fn rmlock_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".rmlock");
    PathBuf::from(name)
}

/// `lockFileContents()`.
pub fn contents() -> Vec<u8> {
    let mut out = format!(
        "{}\n{}\n{}\n",
        std::process::id(),
        own_process_name(),
        gethostname::gethostname().to_string_lossy()
    )
    .into_bytes();
    out.extend_from_slice(&machine_unique_id());
    out.push(b'\n');
    out.extend_from_slice(&boot_unique_id());
    out.push(b'\n');
    out
}

/// `getLockInfo`: `None` unless the first line is a positive number.
pub fn lock_info(path: &Path) -> Option<LockInfo> {
    let data = std::fs::read(path).ok()?;
    // QIODevice::Text, readLine, chop(1): the last character of each line goes.
    let mut lines = data.split_inclusive(|&b| b == b'\n').map(|l| {
        let l = l
            .strip_suffix(b"\n")
            .unwrap_or(&l[..l.len().saturating_sub(1)]);
        l.strip_suffix(b"\r").unwrap_or(l).to_vec()
    });
    let pid_line = lines.next().unwrap_or_default();
    if pid_line.is_empty() {
        return None;
    }
    let text = |v: Vec<u8>| String::from_utf8_lossy(&v).into_owned();
    let app_name = text(lines.next().unwrap_or_default());
    let host_name = text(lines.next().unwrap_or_default());
    let host_id = lines.next().unwrap_or_default();
    let boot_id = lines.next().unwrap_or_default();
    let pid = qtcompat::to_long_long(&text(pid_line))?;
    (pid > 0).then_some(LockInfo {
        pid,
        app_name,
        host_name,
        host_id,
        boot_id,
    })
}

/// `isApparentlyStale()`.
pub fn is_apparently_stale(path: &Path) -> bool {
    if let Some(info) = lock_info(path) {
        let host = gethostname::gethostname().to_string_lossy().into_owned();
        let mut same_host = info.host_name.is_empty() || info.host_name == host;
        if !info.host_id.is_empty() {
            let ours = machine_unique_id();
            if !ours.is_empty() {
                same_host = ours == info.host_id;
            }
        }
        if same_host {
            if !info.boot_id.is_empty() && info.boot_id != boot_unique_id() {
                return true;
            }
            if !is_process_running(info.pid, &info.app_name) {
                return true;
            }
        }
    }
    let age = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(
            |modified| match SystemTime::now().duration_since(modified) {
                Ok(age) => age,
                Err(ahead) => ahead.duration(),
            },
        )
        .unwrap_or_default();
    age > STALE_LOCK_TIME
}

/// `QSysInfo::machineUniqueId()` on Linux: the first 32 bytes of the D-Bus
/// machine id.
pub fn machine_unique_id() -> Vec<u8> {
    for path in [
        "/var/lib/dbus/machine-id",
        "/usr/local/var/lib/dbus/machine-id",
    ] {
        match std::fs::read(path) {
            Ok(mut data) => {
                data.truncate(32);
                return data;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return Vec::new(),
        }
    }
    Vec::new()
}

/// `QSysInfo::bootUniqueId()` on Linux: the kernel's boot id, 36 bytes.
pub fn boot_unique_id() -> Vec<u8> {
    match std::fs::read("/proc/sys/kernel/random/boot_id") {
        Ok(data) if data.len() >= 36 => data[..36].to_vec(),
        _ => Vec::new(),
    }
}

/// `processNameByPid(applicationPid())`.
fn own_process_name() -> String {
    process_name(i64::from(std::process::id())).unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default()
    })
}

/// `processNameByPid` on Linux: the file name of `/proc/<pid>/exe`, "/ERROR/"
/// when the link cannot be read; `None` without procfs.
fn process_name(pid: i64) -> Option<String> {
    if !cfg!(target_os = "linux") || !Path::new("/proc/self/exe").exists() {
        return None;
    }
    let Ok(target) = std::fs::read_link(format!("/proc/{pid}/exe")) else {
        return Some("/ERROR/".to_string());
    };
    let target = target.to_string_lossy().into_owned();
    let target = target.strip_suffix(" (deleted)").unwrap_or(&target);
    Some(
        Path::new(target)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
}

/// `isProcessRunning`: the process exists and, where its name can be read,
/// is the application that took the lock.
fn is_process_running(pid: i64, app_name: &str) -> bool {
    if cfg!(target_os = "linux")
        && Path::new("/proc/self").exists()
        && !Path::new(&format!("/proc/{pid}")).exists()
    {
        return false;
    }
    if let Some(name) = process_name(pid) {
        let wanted = Path::new(app_name)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name != wanted {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_holds_qts_five_lines_and_goes_on_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("TemplatePush.conf.lock");
        let mut lock = LockFile::new(&path);
        lock.lock().unwrap();
        let info = lock_info(&path).unwrap();
        assert_eq!(info.pid, i64::from(std::process::id()));
        assert!(!info.app_name.is_empty());
        assert_eq!(info.host_name, gethostname::gethostname().to_string_lossy());
        assert_eq!(info.host_id, machine_unique_id());
        assert_eq!(info.boot_id, boot_unique_id());
        assert_eq!(
            std::fs::read(&path)
                .unwrap()
                .iter()
                .filter(|&&b| b == b'\n')
                .count(),
            5
        );
        // Held by a running process: not stale, and a second taker waits.
        assert!(!is_apparently_stale(&path));
        let mut other = LockFile::new(&path);
        assert!(other.try_lock(Some(Duration::from_millis(150))).is_err());
        lock.unlock();
        assert!(!path.exists());
        other.try_lock(Some(Duration::ZERO)).unwrap();
    }

    #[test]
    fn a_lock_whose_process_is_gone_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.conf.lock");
        let host = gethostname::gethostname().to_string_lossy().into_owned();
        // A pid no process has (Linux caps pids at 2^22).
        std::fs::write(&path, format!("99999999\nTemplatePush\n{host}\n\n\n")).unwrap();
        if cfg!(target_os = "linux") {
            assert!(is_apparently_stale(&path));
            let mut lock = LockFile::new(&path);
            lock.try_lock(Some(Duration::from_secs(2))).unwrap();
            assert_eq!(lock_info(&path).unwrap().pid, i64::from(std::process::id()));
        }
    }

    #[test]
    fn a_lock_from_another_machine_is_stale_only_after_30_seconds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b.conf.lock");
        std::fs::write(&path, "4242\nTemplatePush\nelsewhere\nffff\nbeef\n").unwrap();
        assert!(!is_apparently_stale(&path));
        let old = SystemTime::now() - Duration::from_secs(31);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(is_apparently_stale(&path));
    }

    #[test]
    fn a_remover_left_by_a_killed_process_is_cleared_too() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.conf.lock");
        let host = gethostname::gethostname().to_string_lossy().into_owned();
        let dead = format!("99999999\nTemplatePush\n{host}\n\n\n");
        std::fs::write(&path, &dead).unwrap();
        std::fs::write(rmlock_path(&path), &dead).unwrap();
        if cfg!(target_os = "linux") {
            let mut lock = LockFile::new(&path);
            lock.try_lock(Some(Duration::from_secs(2))).unwrap();
            assert_eq!(lock_info(&path).unwrap().pid, i64::from(std::process::id()));
            assert!(!rmlock_path(&path).exists());
        }
    }
}
