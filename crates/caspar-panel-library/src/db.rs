//! [`DbViewModel`]: the Library's [`LibraryViewModel`] over the client's real
//! database, in place of the [`crate::mock`] one.
//!
//! The library tables are filled by caspar-core's `LibraryManager` from each
//! server's CLS/TLS/DATA LIST replies, on connect and on its refresh timers;
//! it fires `MediaChanged`, `TemplateChanged` and `DataChanged` when they
//! change. The panel hears those through the bus (see [`crate::bridge`]) and
//! reads the tables again here, as `LibraryWidget` did through
//! `DatabaseManager`.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use caspar_db::{ConfigurationModel, Database};

use crate::events::LibraryEvent;
use crate::view_model::{
    DeviceModel, LibraryModel, LibraryViewModel, MediaReader, OgrafManifest, PresetModel,
};

/// Where the device list comes from: `DeviceManager::getDeviceModels()`.
type DeviceSource = Box<dyn Fn() -> Vec<DeviceModel> + Send>;

/// `PanelHelper`'s collapsed key for a panel.
fn collapsed_key(panel: &str) -> String {
    format!("PanelCollapsed_{panel}")
}

/// The Library's view of the client: queries go to the database, events are
/// queued for the shell to put on the bus.
pub struct DbViewModel {
    db: Arc<Database>,
    devices: DeviceSource,
    outbox: Vec<LibraryEvent>,
    reader: Option<Arc<dyn MediaReader>>,
}

/// The media rows (AUDIO, MOVIE and STILL, Schema.sql's Type rows 1, 3 and
/// 4) in the Library table.
fn count_media(db: &Database) -> usize {
    db.with_connection(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM Library WHERE TypeId IN (1, 3, 4)",
            [],
            |row| row.get::<_, i64>(0),
        )
        .map(|n| usize::try_from(n).unwrap_or(0))
        .unwrap_or(0)
    })
}

/// [`MediaReader`] over a second, read-only connection to the database file.
struct DbMediaReader {
    db: Database,
    wake: Box<dyn Fn() + Send + Sync>,
    /// The media rows the last read found (a full read's length, or a
    /// count after a filtered one), on this connection or on the window's
    /// thread ([`MediaReader::note_size`]); 0 until the first count.
    known: AtomicUsize,
    /// Reads running on the connection (they can overlap: a refresh starts
    /// a new read while the last one runs).
    running: AtomicUsize,
}

impl MediaReader for DbMediaReader {
    /// What the last read found, so a library that grows past
    /// [`MediaReader::BACKGROUND_FROM`] moves its reads off the window's
    /// thread at the next refresh (the first count was kept for good
    /// before). The connection is queried only for the very first answer,
    /// when nothing has been read yet and no read is running, so the
    /// window's thread never waits for a read here.
    fn size(&self) -> usize {
        let known = self.known.load(Ordering::Relaxed);
        if known > 0 || self.running.load(Ordering::Acquire) > 0 {
            return known;
        }
        let counted = count_media(&self.db);
        // A count of 0 is kept as 1, so an empty library is not counted
        // again at every refresh.
        let _ =
            self.known
                .compare_exchange(0, counted.max(1), Ordering::Relaxed, Ordering::Relaxed);
        counted
    }

    fn note_size(&self, rows: usize) {
        self.known.store(rows.max(1), Ordering::Relaxed);
    }

    fn media(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        /// Counts the read out however it ends.
        struct Running<'a>(&'a AtomicUsize);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::AcqRel);
            }
        }
        self.running.fetch_add(1, Ordering::AcqRel);
        let _running = Running(&self.running);
        if filter.is_empty() && devices.is_empty() {
            let all = self.db.get_library_media();
            self.note_size(all.len());
            all
        } else {
            let some = self.db.get_library_media_by_filter(filter, devices);
            // The size a filtered read cannot tell, counted here on this
            // thread (deep review of #433).
            self.note_size(count_media(&self.db));
            some
        }
    }

    fn wake(&self) {
        (self.wake)();
    }
}

impl DbViewModel {
    /// Reads devices straight from the Device table, in name order. A shell
    /// with a running device manager should use [`DbViewModel::with_devices`]
    /// so the list is the manager's, as in the original.
    pub fn new(db: Arc<Database>) -> Self {
        let source = Arc::clone(&db);
        DbViewModel {
            db,
            devices: Box::new(move || source.get_devices()),
            outbox: Vec::new(),
            reader: None,
        }
    }

    /// Reads big media lists on another thread, over a second connection to
    /// the database file, and calls `wake` when one is done so the window
    /// draws it. Without a file (an in-memory database) the reads stay on
    /// the window's thread.
    pub fn with_background_reads(mut self, wake: impl Fn() + Send + Sync + 'static) -> Self {
        self.reader = self.db.reader().map(|db| {
            Arc::new(DbMediaReader {
                db,
                wake: Box::new(wake),
                known: AtomicUsize::new(0),
                running: AtomicUsize::new(0),
            }) as Arc<dyn MediaReader>
        });
        self
    }

    /// Takes the device list from somewhere else, such as caspar-core's
    /// `DeviceManager::device_models`.
    pub fn with_devices(mut self, devices: impl Fn() -> Vec<DeviceModel> + Send + 'static) -> Self {
        self.devices = Box::new(devices);
        self
    }

    /// The database the view model reads.
    pub fn database(&self) -> &Arc<Database> {
        &self.db
    }

    /// The events the panel fired since the last call, oldest first. The
    /// shell puts them on the bus once per frame; the four `*Changed` ones
    /// must come back to [`crate::LibraryPanel::handle`].
    pub fn take_events(&mut self) -> Vec<LibraryEvent> {
        std::mem::take(&mut self.outbox)
    }
}

impl LibraryViewModel for DbViewModel {
    fn library_media(&self) -> Vec<LibraryModel> {
        self.db.get_library_media()
    }

    fn library_media_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.db.get_library_media_by_filter(filter, devices)
    }

    fn library_template(&self) -> Vec<LibraryModel> {
        self.db.get_library_template()
    }

    fn library_template_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.db.get_library_template_by_filter(filter, devices)
    }

    fn library_data(&self) -> Vec<LibraryModel> {
        self.db.get_library_data()
    }

    fn library_data_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.db.get_library_data_by_filter(filter, devices)
    }

    fn presets(&self) -> Vec<PresetModel> {
        self.db.get_presets()
    }

    fn presets_by_filter(&self, filter: &str) -> Vec<PresetModel> {
        self.db.get_preset_by_filter(filter)
    }

    fn insert_preset(&mut self, preset: PresetModel) {
        self.db.insert_preset(&preset);
    }

    fn delete_preset(&mut self, id: i32) {
        self.db.delete_preset(id);
    }

    fn configuration(&self, name: &str) -> String {
        self.db.get_configuration_by_name(name).value
    }

    fn update_configuration(&mut self, name: &str, value: &str) {
        self.db
            .update_configuration(&ConfigurationModel::new(0, name, value));
    }

    fn device_models(&self) -> Vec<DeviceModel> {
        (self.devices)()
    }

    fn load_ograf_manifest(&self, path: &Path) -> OgrafManifest {
        caspar_common::ograf_manifest::load(path)
    }

    /// `PanelHelper::isCollapsed`: the `PanelCollapsed_<panel>` setting the
    /// shell's layout also reads.
    fn is_panel_collapsed(&self, panel: &str) -> bool {
        self.configuration(&collapsed_key(panel)) == "true"
    }

    fn set_panel_collapsed(&mut self, panel: &str, collapsed: bool) {
        // PanelHelper::setPanelCollapsed writes "" for expanded.
        let value = if collapsed { "true" } else { "" };
        self.update_configuration(&collapsed_key(panel), value);
    }

    fn fire(&mut self, event: LibraryEvent) {
        self.outbox.push(event);
    }

    fn media_reader(&self) -> Option<Arc<dyn MediaReader>> {
        self.reader.clone()
    }

    fn media_count(&self) -> Option<usize> {
        Some(count_media(&self.db))
    }
}
