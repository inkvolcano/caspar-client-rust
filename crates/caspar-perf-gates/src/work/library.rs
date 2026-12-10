//! `library_load_10k_ms` and `library_read_10k_ms`: the client's real core
//! (DeviceManager, AmcpDevice, LibraryManager, the SQLite database) against
//! a server listing 10,000 clips, from telling the device manager to connect
//! to the Library's rows being stored (`MediaChangedEvent`); then the rows
//! read back as the Library panel reads them.
//!
//! The C++ side of the same path, measured on the same machine
//! (`docs/performance.md`): the CLS reply to the media list 254 ms, the
//! Library write 143 ms, the comparison 4 ms (PERFORMANCE.md P5), the read
//! back 53 ms.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_core::interfaces::{SharedDevice, Store};
use caspar_core::events::Event;
use caspar_core::library_manager::Services;
use caspar_core::{AmcpDevice, DeviceManager, EventManager, LibraryManager};
use caspar_db::{ConfigurationModel, Database, DeviceModel};
use caspar_perf::LIBRARY_CLIPS;

use super::fake_amcp::FakeAmcp;

/// How long one load may take before the round is given up.
const TIMEOUT: Duration = Duration::from_secs(30);

/// One round's two figures, in milliseconds, and the rows stored.
#[derive(Debug, Clone, Copy)]
pub struct Round {
    /// Connect to rows stored.
    pub load_ms: f64,
    /// Rows read back.
    pub read_ms: f64,
    /// Rows in the Library.
    pub rows: usize,
}

/// The clips of `cls_lines` the Library keeps: every line parses (one in
/// fifty is an old server's name-and-type line, which is kept too).
fn expected_rows() -> usize {
    caspar_perf::cls_lines(LIBRARY_CLIPS)
        .iter()
        .map(|l| caspar_common::media_listing::parse_line(l))
        .filter(|e| e.is_valid())
        .count()
}

/// One load into a fresh database in `dir`.
pub fn once(dir: &Path) -> Result<Round, String> {
    let server = FakeAmcp::start(LIBRARY_CLIPS).map_err(|e| e.to_string())?;
    let database = Database::open(dir.join("Database.s3db")).map_err(|e| format!("{e:?}"))?;
    database.initialize().map_err(|e| format!("{e:?}"))?;
    // Only this server: a new database may list one of its own.
    for device in database.get_devices() {
        database.delete_device(device.id);
    }
    database
        .insert_device(&DeviceModel::new(
            0,
            "perf",
            "127.0.0.1",
            i32::from(server.port),
            "",
            "",
            "",
            "",
            "No",
            0,
            "",
            0,
            0,
        ))
        .map_err(|e| format!("{e:?}"))?;
    for (name, value) in [
        ("AutoRefreshLibrary", "false"),
        ("EnableOscInputMonitor", "false"),
        ("EnableOscInputControl", "false"),
    ] {
        database.update_configuration(&ConfigurationModel::new(0, name, value));
    }
    let database = Arc::new(database);
    let store = || Arc::clone(&database) as Arc<dyn Store>;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("caspar-core")
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let handle = runtime.handle().clone();

    let events = Arc::new(EventManager::new());
    events.initialize();
    let slot: Arc<Mutex<Option<Arc<AmcpDevice>>>> = Arc::default();
    let devices = {
        let slot = Arc::clone(&slot);
        let handle = handle.clone();
        DeviceManager::new(store(), move |address: &str, port: i32| {
            let _guard = handle.enter();
            let device = AmcpDevice::spawn(address, port);
            *slot.lock().unwrap() = Some(Arc::clone(&device));
            device as SharedDevice
        })
    };
    let library = {
        let _guard = runtime.enter();
        LibraryManager::new(Services {
            events: Arc::clone(&events),
            devices: devices.clone(),
            database: store(),
        })
    };
    let mut media_changed = events.subscribe_where(|e| matches!(e, Event::MediaChanged(_)));
    library.initialize();
    let library_task = runtime.spawn(library.run());

    let started = Instant::now();
    {
        let _guard = runtime.enter();
        devices.initialize();
    }
    let changed =
        runtime.block_on(async { tokio::time::timeout(TIMEOUT, media_changed.recv()).await });
    let load_ms = started.elapsed().as_secs_f64() * 1000.0;

    let result = match changed {
        Ok(Some(_)) => {
            let read = Instant::now();
            let rows = database.get_library_media();
            let read_ms = read.elapsed().as_secs_f64() * 1000.0;
            Ok(Round {
                load_ms,
                read_ms,
                rows: rows.len(),
            })
        }
        _ => Err(format!(
            "the Library did not change within {} s",
            TIMEOUT.as_secs()
        )),
    };

    events.uninitialize();
    {
        let _guard = runtime.enter();
        devices.uninitialize();
        library_task.abort();
    }
    runtime.shutdown_timeout(Duration::from_secs(1));
    result
}

/// `rounds` loads, each into a fresh database, after one warm-up.
pub fn run(dir: &Path, rounds: usize) -> Result<(Vec<f64>, Vec<f64>), String> {
    let expected = expected_rows();
    let mut load = Vec::new();
    let mut read = Vec::new();
    for round in 0..=rounds {
        let folder = dir.join(format!("library-{round}"));
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let r = once(&folder)?;
        if r.rows != expected {
            return Err(format!(
                "the Library has {} rows, expected {expected}",
                r.rows
            ));
        }
        let _ = std::fs::remove_dir_all(&folder);
        if round > 0 {
            load.push(r.load_ms);
            read.push(r.read_ms);
        }
    }
    Ok((load, read))
}

#[cfg(test)]
mod tests {
    #[test]
    fn loads_every_clip() {
        let dir = tempfile::tempdir().unwrap();
        let (load, read) = super::run(dir.path(), 1).unwrap();
        assert_eq!((load.len(), read.len()), (1, 1));
    }
}
