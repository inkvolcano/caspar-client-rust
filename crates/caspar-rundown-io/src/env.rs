//! What this crate needs from the rest of the client.

use chrono::NaiveDateTime;

/// One rundown tab, as far as its file is concerned
/// (`RundownTreeWidget`'s tree and `serialiseRundown`).
pub trait Tab {
    /// `invisibleRootItem()->childCount()`: the number of top-level rows. An
    /// empty rundown is never saved, auto-saved or asked about.
    fn top_level_count(&self) -> usize;

    /// `serialiseRundown()`: the bytes File > Save writes
    /// (`caspar_commands::rundown_xml::serialise_rundown`).
    fn serialise(&self) -> Vec<u8>;

    /// `pasteXml(data, false, true)` and what `openRundown` does around it
    /// that is the tab's own business: wiring gateways, the hard out of the
    /// timing bar, selecting the first row, the missing-media sweep. `Err`
    /// carries `lastParseError()`.
    fn paste(&mut self, xml: &str) -> Result<(), String>;

    /// [`Tab::serialise`] deferred: the rows are copied now, the returned
    /// function makes the bytes later on another thread. `None` (the
    /// default) when the tab cannot, and auto-save then serialises it on the
    /// window's thread.
    fn serialiser(&self) -> Option<Serialiser> {
        None
    }
}

/// Makes a tab's [`Tab::serialise`] bytes, on any thread.
pub type Serialiser = Box<dyn FnOnce() -> Vec<u8> + Send>;

/// The parts of `DatabaseManager` file handling reads and writes.
pub trait Store {
    /// `getConfigurationByName(name).getValue()`; empty when not set.
    fn config(&self, name: &str) -> String;
    /// `getOpenRecent()`: newest first.
    fn open_recent(&self) -> Vec<String>;
    /// `insertOpenRecent(path)`.
    fn insert_open_recent(&self, path: &str);
    /// `deleteOpenRecent()`: File > Open Recent Rundown > Clear Menu.
    fn delete_open_recent(&self);
}

impl Store for caspar_db::Database {
    fn config(&self, name: &str) -> String {
        self.get_configuration_by_name(name).value
    }

    fn open_recent(&self) -> Vec<String> {
        self.get_open_recent()
    }

    fn insert_open_recent(&self, path: &str) {
        caspar_db::Database::insert_open_recent(self, path);
    }

    fn delete_open_recent(&self) {
        caspar_db::Database::delete_open_recent(self);
    }
}

/// What file handling tells the rest of the window. None of these wait for
/// anything: a warning is queued for the shell to show.
pub trait Events {
    /// `StatusbarEvent(message)`; an empty message clears the status bar.
    fn status(&mut self, message: &str);
    /// `ActiveRundownChangedEvent(path)`: the focused tab now belongs to this
    /// path (the tabs own the tab text that follows from it).
    fn active_rundown_changed(&mut self, path: &str);
    /// `QMessageBox::warning(this, title, text)`.
    fn warning(&mut self, title: &str, text: &str);
}

/// Everything a call needs besides the tab.
pub struct Env<'a> {
    /// Where the settings and recent files are kept.
    pub store: &'a dyn Store,
    /// What the call reports to the rest of the client.
    pub events: &'a mut dyn Events,
    /// `QDir::homePath()`, with `/` separators
    /// (`caspar_settings::paths::home_path()`).
    pub home: &'a str,
    /// `QDateTime::currentDateTime()`: local time, names the version a save
    /// keeps.
    pub now: NaiveDateTime,
}

/// A `QFileDialog::getOpenFileName` / `getSaveFileName` the shell has to
/// show. Its answer is the chosen path, or an empty string when cancelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDialog {
    /// "Open Rundown" or "Save Rundown".
    pub title: &'static str,
    /// The folder it starts in.
    pub directory: String,
    /// "Rundown (*.xml)"
    pub filter: &'static str,
}

/// The file type filter of both dialogs.
pub const RUNDOWN_FILTER: &str = "Rundown (*.xml)";
