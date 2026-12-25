//! `DatabaseManager`: every query the client makes, with the same SQL, the same
//! transactions and the same caches.
//!
//! As in the C++, a query that fails is logged and the call carries on with
//! whatever it has (an empty list, an empty model): the client is on air and a
//! settings read that fails must not take it down. Only [`Database::initialize`]
//! reports failure, where the C++ called `qFatal`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::types::{ToSql, ValueRef};
use rusqlite::{Connection, Row};

use crate::models::*;
use crate::playout::PlayoutType;
use crate::scripts::{change_script, statements, DATABASE_VERSION, SCHEMA};
use crate::value::{to_int, to_long_long, to_opt_string, to_string};

/// The type names `Rundown::AUDIO` and friends in `src/Common/Global.h`.
const AUDIO: &str = "AUDIO";
const MOVIE: &str = "MOVIE";
const STILL: &str = "STILL";
const TEMPLATE: &str = "TEMPLATE";
const DATA: &str = "DATA";

/// A statement that failed, described as Qt described it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlError {
    /// The statement, as `QSqlQuery::lastQuery()` gave it.
    pub query: String,
    /// SQLite's own message.
    pub message: String,
    /// Whether it failed while being prepared or while being run, which is all
    /// that decides the wording Qt added.
    pub stage: Stage,
}

/// Where a statement failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// While it was prepared.
    Prepare,
    /// While it was run.
    Step,
    /// A statement with placeholders that SQLite would not prepare (a table or
    /// column that is not there). Qt's `prepare()` fails, and `exec()` then
    /// counts the query's placeholders against a statement that has none and
    /// reports only "Parameter count mismatch", without SQLite's message.
    Bind,
    /// A statement without placeholders that went through
    /// `QSqlQuery::prepare` and would not prepare: `exec()` then has no query
    /// to run and says so, without SQLite's message.
    NoQuery,
}

impl SqlError {
    /// `QSqlError::text()`: the database's message, then the driver's.
    pub fn text(&self) -> String {
        let driver = match self.stage {
            Stage::Prepare => "Unable to execute statement",
            Stage::Step => "Unable to fetch row",
            Stage::Bind => return "Parameter count mismatch".to_string(),
            Stage::NoQuery => return "No query Unable to fetch row".to_string(),
        };
        if self.message.is_empty() {
            driver.to_string()
        } else {
            format!("{} {}", self.message, driver)
        }
    }
}

impl fmt::Display for SqlError {
    /// The C++ client's log line: `Failed to execute sql query: %s, Error: %s`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Failed to execute sql query: {}, Error: {}",
            self.query,
            self.text()
        )
    }
}

impl std::error::Error for SqlError {}

/// SQLite's message alone, as `sqlite3_errmsg` gave it to Qt (rusqlite adds
/// the statement and offset to a syntax error; Qt did not).
/// [`sqlite_message`], noting a write that did not reach the file because of
/// the file itself (locked, read-only, full, damaged) for the window.
fn sqlite_message_noting(error: &rusqlite::Error, query: &str) -> String {
    let message = sqlite_message(error);
    if is_storage_failure(error) && !is_read(query) {
        note_failure(WriteFailure {
            query: query.to_string(),
            error: message.clone(),
        });
    }
    message
}

/// A statement that only reads.
fn is_read(query: &str) -> bool {
    let head = query.trim_start().get(..6).unwrap_or("");
    head.eq_ignore_ascii_case("SELECT") || head.eq_ignore_ascii_case("PRAGMA")
}

/// Failures of the file rather than of the statement: what another client
/// or program holding the database, permissions or the disk cause.
fn is_storage_failure(error: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::*;
    matches!(
        error.sqlite_error_code(),
        Some(
            DatabaseBusy
                | DatabaseLocked
                | ReadOnly
                | SystemIoFailure
                | DiskFull
                | CannotOpen
                | DatabaseCorrupt
                | NotADatabase
                | FileLockingProtocolFailed
        )
    )
}

/// A change that did not reach the database file, for the window to show.
/// The C++ client logged these (or, for a failed COMMIT, nothing) and carried
/// on as if the change was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteFailure {
    /// The statement, or `COMMIT`.
    pub query: String,
    /// SQLite's message, such as "database is locked".
    pub error: String,
}

impl WriteFailure {
    /// What the window says about it.
    pub fn message(&self) -> String {
        format!(
            "A change was not saved to the database ({}). Another program, such as a second client, may be using it.",
            self.error
        )
    }
}

/// Failures noted on this thread while it holds a database's lock, moved to
/// the database when the lock is let go.
#[derive(Default)]
struct Pending {
    failures: Vec<WriteFailure>,
    rolled_back: bool,
}

thread_local! {
    static PENDING: RefCell<Pending> = RefCell::new(Pending::default());
}

fn note_failure(failure: WriteFailure) {
    PENDING.with(|pending| pending.borrow_mut().failures.push(failure));
}

/// The most failures kept until the window takes them.
const MAX_FAILURES: usize = 32;

fn sqlite_message(error: &rusqlite::Error) -> String {
    match error {
        rusqlite::Error::SqliteFailure(_, Some(message)) => message.clone(),
        rusqlite::Error::SqlInputError { msg, .. } => msg.clone(),
        other => other.to_string(),
    }
}

/// Named parameters, as `QSqlQuery::bindValue(":Name", ...)` took them.
type Params<'a> = &'a [(&'a str, &'a dyn ToSql)];

/// Runs one statement and returns `sqlite3_changes()`.
///
/// `QSqlQuery::exec(QString)` trims the statement before running it, so a
/// script statement is trimmed here too (it shows in the error text).
fn exec(conn: &Connection, query: &str, params: Params<'_>) -> Result<usize, SqlError> {
    let query = query.trim();
    let fail = |error: rusqlite::Error, stage| SqlError {
        query: query.to_string(),
        message: sqlite_message_noting(&error, query),
        stage,
    };
    let mut statement = conn
        .prepare(query)
        .map_err(|e| fail(e, prepare_stage(params)))?;
    for (name, value) in params {
        // A parameter the statement does not have is ignored, as Qt ignored a
        // bindValue with no matching placeholder.
        if let Ok(Some(index)) = statement.parameter_index(name) {
            statement
                .raw_bind_parameter(index, value)
                .map_err(|e| fail(e, Stage::Step))?;
        }
    }
    match statement.raw_execute() {
        Ok(_) => Ok(conn.changes() as usize),
        Err(rusqlite::Error::ExecuteReturnedResults) => Ok(0),
        Err(error) => Err(fail(error, Stage::Step)),
    }
}

/// How a statement that would not prepare failed in Qt: a query with
/// placeholders went through `QSqlQuery::prepare`, one without through
/// `exec(QString)` (checked against Qt 6.4 by oracle/db_differential).
fn prepare_stage(params: Params<'_>) -> Stage {
    if params.is_empty() {
        Stage::Prepare
    } else {
        Stage::Bind
    }
}

/// Runs a query and maps every row, logging a failure and keeping the rows read.
fn select<T>(
    conn: &Connection,
    query: &str,
    params: Params<'_>,
    map: impl Fn(&Row<'_>) -> T,
) -> Vec<T> {
    match try_select(conn, query, params, map) {
        Ok(rows) => rows,
        Err((error, rows)) => {
            log::error!("{error}");
            rows
        }
    }
}

#[allow(clippy::type_complexity)]
fn try_select<T>(
    conn: &Connection,
    query: &str,
    params: Params<'_>,
    map: impl Fn(&Row<'_>) -> T,
) -> Result<Vec<T>, (SqlError, Vec<T>)> {
    let fail = |error: rusqlite::Error, stage| SqlError {
        query: query.to_string(),
        message: sqlite_message(&error),
        stage,
    };
    let mut statement = conn
        .prepare(query)
        .map_err(|e| (fail(e, prepare_stage(params)), Vec::new()))?;
    for (name, value) in params {
        if let Ok(Some(index)) = statement.parameter_index(name) {
            statement
                .raw_bind_parameter(index, value)
                .map_err(|e| (fail(e, Stage::Step), Vec::new()))?;
        }
    }
    let mut rows = statement.raw_query();
    let mut out = Vec::new();
    loop {
        match rows.next() {
            Ok(Some(row)) => out.push(map(row)),
            Ok(None) => return Ok(out),
            Err(e) => return Err((fail(e, Stage::Step), out)),
        }
    }
}

/// `sql.first()` then reading the row: a missing row reads as zeros and
/// empty strings, which is what an invalid `QVariant` converts to.
fn select_first<T: Default>(
    conn: &Connection,
    query: &str,
    params: Params<'_>,
    map: impl Fn(&Row<'_>) -> T,
) -> T {
    select(conn, query, params, map)
        .into_iter()
        .next()
        .unwrap_or_default()
}

fn log_exec(conn: &Connection, query: &str, params: Params<'_>) -> Result<usize, SqlError> {
    let result = exec(conn, query, params);
    if let Err(error) = &result {
        log::error!("{error}");
    }
    result
}

fn transaction(conn: &Connection) {
    if let Err(e) = conn.execute_batch("BEGIN") {
        log::warn!("BEGIN failed: {e}");
    }
}

/// `QSqlDatabase::commit()`, except when it fails.
///
/// The C++ client ignores a failed COMMIT. SQLite then keeps the transaction
/// open, holding the file's PENDING lock, so another client on the same
/// database can neither write nor even read it until this client's next
/// write commits (oracle/two_clients_db, work item 291), and the change is
/// lost if the client quits first. Here the transaction is rolled back, the
/// failure is reported to the window ([`Database::take_write_failures`]) and
/// the caches are read again, so the window shows what the file holds.
fn commit(conn: &Connection) {
    let _ = try_commit(conn);
}

/// [`commit`], saying whether it committed. For the writes whose callers
/// must not carry on as if it had: the schema, each change script (a later
/// script would otherwise stamp a version past the one that was undone) and
/// a new device.
fn try_commit(conn: &Connection) -> Result<(), SqlError> {
    let Err(e) = conn.execute_batch("COMMIT") else {
        return Ok(());
    };
    log::error!(
        "Failed to commit a change to the database, Error: {}",
        sqlite_message(&e)
    );
    note_failure(WriteFailure {
        query: "COMMIT".to_string(),
        error: sqlite_message(&e),
    });
    if !conn.is_autocommit() {
        rollback(conn);
    }
    PENDING.with(|pending| pending.borrow_mut().rolled_back = true);
    Err(SqlError {
        query: "COMMIT".to_string(),
        message: sqlite_message(&e),
        stage: Stage::Step,
    })
}

fn rollback(conn: &Connection) {
    if let Err(e) = conn.execute_batch("ROLLBACK") {
        log::warn!("ROLLBACK failed: {e}");
    }
}

fn int(row: &Row<'_>, index: usize) -> i32 {
    to_int(row.get_ref(index).unwrap_or(ValueRef::Null))
}

fn long(row: &Row<'_>, index: usize) -> i64 {
    to_long_long(row.get_ref(index).unwrap_or(ValueRef::Null))
}

fn text(row: &Row<'_>, index: usize) -> String {
    to_string(row.get_ref(index).unwrap_or(ValueRef::Null))
}

fn opt_text(row: &Row<'_>, index: usize) -> Option<String> {
    to_opt_string(row.get_ref(index).unwrap_or(ValueRef::Null))
}

const DEVICE_COLUMNS: &str = "SELECT d.Id, d.Name, d.Address, d.Port, d.Username, d.Password, d.Description, d.Version, d.Shadow, d.Channels, d.ChannelFormats, d.PreviewChannel, d.LockedChannel, d.TemplatePath, d.MediaPath, d.ServerPath FROM Device d";

fn device_row(row: &Row<'_>) -> DeviceModel {
    DeviceModel {
        id: int(row, 0),
        name: text(row, 1),
        address: text(row, 2),
        port: int(row, 3),
        username: text(row, 4),
        password: text(row, 5),
        description: text(row, 6),
        version: text(row, 7),
        shadow: text(row, 8),
        channels: int(row, 9),
        channel_formats: text(row, 10),
        preview_channel: int(row, 11),
        locked_channel: int(row, 12),
        template_path: text(row, 13),
        media_path: text(row, 14),
        server_path: text(row, 15),
    }
}

const LIBRARY_COLUMNS: &str = "SELECT l.Id, l.Name, d.Name, t.Value, l.ThumbnailId, l.Timecode, l.Size, l.Timestamp FROM Library l, Device d, Type t ";

/// Label and name are both the row's name, as every C++ library query had it.
fn library_row(row: &Row<'_>) -> LibraryModel {
    LibraryModel {
        id: int(row, 0),
        label: text(row, 1),
        name: text(row, 1),
        device_name: text(row, 2),
        r#type: text(row, 3),
        thumbnail_id: int(row, 4),
        timecode: text(row, 5),
        timecode_null: row.get_ref(5).is_ok_and(|v| v == ValueRef::Null),
        size: long(row, 6),
        timestamp: opt_text(row, 7),
    }
}

fn format_row(row: &Row<'_>) -> FormatModel {
    FormatModel {
        id: int(row, 0),
        name: text(row, 1),
        width: int(row, 2),
        height: int(row, 3),
        frames_per_second: text(row, 4),
    }
}

fn preset_row(row: &Row<'_>) -> PresetModel {
    PresetModel {
        id: int(row, 0),
        name: text(row, 1),
        value: text(row, 2),
    }
}

fn osc_output_row(row: &Row<'_>) -> OscOutputModel {
    OscOutputModel {
        id: int(row, 0),
        name: text(row, 1),
        address: text(row, 2),
        port: int(row, 3),
        description: text(row, 4),
    }
}

/// `QString("%%1%").arg(filter)`.
fn like(filter: &str) -> String {
    format!("%{filter}%")
}

#[derive(Clone)]
struct CachedSetting {
    id: i32,
    value: String,
}

struct Inner {
    conn: Connection,
    /// Every setting, read once. `get_configuration_by_name` had 210 callers in
    /// the C++, several on paths an operator feels. Every write to
    /// Configuration goes through `update_configuration`, which keeps this in
    /// step; the change scripts and a new database clear it.
    settings: HashMap<String, CachedSetting>,
    settings_loaded: bool,
    /// Devices and formats by name, remembered once read. The Device table is
    /// written only by the device functions, which clear this; the Format table
    /// only by a new database or the change scripts, which clear both.
    devices_by_name: HashMap<String, DeviceModel>,
    formats_by_name: HashMap<String, FormatModel>,
}

/// The client's database. `DatabaseManager` in the C++, without the global
/// instance: whoever opens it shares it (it is `Sync`).
pub struct Database {
    inner: Mutex<Inner>,
    /// Writes that did not reach the file, until the window takes them.
    failures: Mutex<Vec<WriteFailure>>,
    failed: AtomicBool,
    /// Moves on every write to the Device table, a new database and a
    /// rolled-back write: [`Database::devices_revision`]. Atomic so the
    /// window reads it every frame without waiting on the connection, which
    /// the core thread holds across SQLite I/O.
    devices_revision: AtomicU64,
}

/// How long a statement waits for another connection holding the file: Qt's
/// `QSQLITE_BUSY_TIMEOUT` default, which rusqlite also sets.
pub const BUSY_TIMEOUT: Duration = Duration::from_millis(5000);

/// The lock on a database's connection. Letting it go hands what failed
/// meanwhile to the database.
struct Locked<'a> {
    guard: MutexGuard<'a, Inner>,
    database: &'a Database,
}

impl Deref for Locked<'_> {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.guard
    }
}

impl DerefMut for Locked<'_> {
    fn deref_mut(&mut self) -> &mut Inner {
        &mut self.guard
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        let pending = PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
        if pending.rolled_back {
            // The caches may hold the change that was rolled back.
            self.guard.clear_caches();
            self.database.devices_changed();
        }
        if !pending.failures.is_empty() {
            let mut failures = self
                .database
                .failures
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for failure in pending.failures {
                if failures.len() < MAX_FAILURES {
                    failures.push(failure);
                }
            }
            self.database.failed.store(true, Ordering::Release);
        }
    }
}

impl Database {
    /// Opens (or creates) the database file. Call [`Database::initialize`] next.
    ///
    /// On Windows a path near or past `MAX_PATH` (a profile folder deep in a
    /// share, say) is handed to SQLite in its `\\?\` form, which SQLite
    /// passes to Windows unchanged and which has no length limit. The C++
    /// client's Qt SQLite driver could not open such a database at all.
    ///
    /// Another client on the same file is waited for up to 5 s, as Qt's SQLite
    /// driver waits (`QSQLITE_BUSY_TIMEOUT`, 5000 ms by default).
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let conn = Connection::open(sqlite_path(path.as_ref()))?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        Ok(Self::from_connection(conn))
    }

    /// Wraps a connection that is already open, such as an in-memory one.
    pub fn from_connection(conn: Connection) -> Self {
        Self {
            inner: Mutex::new(Inner {
                conn,
                settings: HashMap::new(),
                settings_loaded: false,
                devices_by_name: HashMap::new(),
                formats_by_name: HashMap::new(),
            }),
            failures: Mutex::new(Vec::new()),
            failed: AtomicBool::new(false),
            devices_revision: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> Locked<'_> {
        // A panic elsewhere while holding the lock leaves nothing half-written
        // that SQLite has not already rolled back, so carry on.
        Locked {
            guard: self.inner.lock().unwrap_or_else(|e| e.into_inner()),
            database: self,
        }
    }

    /// Writes that did not reach the file since the last call: the database
    /// was locked by another client or program for longer than the busy
    /// timeout, read-only, full or damaged. The window shows them (work item
    /// 291); the C++ client only logged them. Cheap when there are none, so
    /// the window can ask every frame.
    pub fn take_write_failures(&self) -> Vec<WriteFailure> {
        if !self.failed.swap(false, Ordering::AcqRel) {
            return Vec::new();
        }
        std::mem::take(&mut *self.failures.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Runs `f` with the connection, for things this API does not cover (and
    /// for tests). Caches are not cleared: do not write through this.
    pub fn with_connection<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        f(&self.lock().conn)
    }

    /// A second connection to the same database file, read only, for reads
    /// that run on another thread (the Library's lists of tens of thousands
    /// of clips) without holding this connection's lock: the window keeps
    /// using this one meanwhile. `None` for a database that is not a file
    /// (`--dbmemory`) or a file that cannot be opened again.
    pub fn reader(&self) -> Option<Database> {
        let path = self.lock().conn.path().map(str::to_string)?;
        if path.is_empty() {
            return None;
        }
        Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .ok()
        .map(Self::from_connection)
    }

    /// Gives the connection back.
    pub fn into_connection(self) -> Connection {
        let Database { inner, .. } = self;
        inner.into_inner().unwrap_or_else(|e| e.into_inner()).conn
    }

    /// `initialize()`: builds a new database, or brings an existing one up to
    /// [`DATABASE_VERSION`] by running each change script after the version it
    /// records, each in its own transaction. Then makes sure the three Device
    /// path columns exist, as the C++ did as a safety net.
    ///
    /// An error is where the C++ called `qFatal`: the failing script has been
    /// rolled back, the ones before it are committed, and the client must not
    /// carry on with this database.
    pub fn initialize(&self) -> Result<(), SqlError> {
        let mut inner = self.lock();
        // A new or upgraded database may have other devices and formats.
        self.devices_changed();

        // QSqlDatabase::tables(): a file that is not a database, is damaged
        // or is locked by another program answers no tables at all, without a
        // word, and the client goes on to create the schema in it. That is
        // where it fails, with the message below (oracle/failure_modes).
        let tables: i64 = inner
            .conn
            .query_row(
                "SELECT count(*) FROM (SELECT name FROM sqlite_master WHERE type='table' UNION ALL SELECT name FROM sqlite_temp_master WHERE type='table')",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        if tables == 0 {
            inner.create_database()?;
        } else {
            inner.upgrade_database()?;
        }

        inner.ensure_device_paths();
        Ok(())
    }

    /// `getConfigurationByName`. A name with no row answers id 0 and an empty
    /// name and value, as the C++ query did.
    pub fn get_configuration_by_name(&self, name: &str) -> ConfigurationModel {
        let mut inner = self.lock();
        if !inner.settings_loaded {
            inner.load_settings();
        }
        match inner.settings.get(name) {
            Some(setting) => ConfigurationModel::new(setting.id, name, setting.value.clone()),
            None => ConfigurationModel::default(),
        }
    }

    /// `getAllConfigurations`: name to value, ordered as `QMap<QString, ...>`
    /// orders (UTF-16), a name stored twice answering with its last row.
    pub fn get_all_configurations(&self) -> Vec<(String, String)> {
        let inner = self.lock();
        let rows = match try_select(
            &inner.conn,
            "SELECT Name, Value FROM Configuration",
            &[],
            |row| (text(row, 0), text(row, 1)),
        ) {
            Ok(rows) => rows,
            Err((error, _)) => {
                log::error!("{error}");
                return Vec::new();
            }
        };
        let mut map: HashMap<String, String> = HashMap::new();
        for (name, value) in rows {
            map.insert(name, value);
        }
        let mut all: Vec<(String, String)> = map.into_iter().collect();
        all.sort_by(|a, b| qtcompat::compare_utf16(&a.0, &b.0));
        all
    }

    /// `updateConfiguration`: updates every row of that name, or inserts one.
    pub fn update_configuration(&self, model: &ConfigurationModel) {
        let mut inner = self.lock();
        let inner = &mut *inner;
        transaction(&inner.conn);

        let result = log_exec(
            &inner.conn,
            "UPDATE Configuration SET Value = :Value WHERE Name = :Name",
            &[(":Value", &model.value), (":Name", &model.name)],
        );
        let updated = result.is_ok();
        // QSqlQuery::numRowsAffected() is -1 once exec() has failed (the
        // query is not active), so a failed update (a locked database) never
        // goes on to insert (oracle/failure_modes, db-locked-write).
        let affected = result.map_or(-1, |changes| changes as i64);

        if affected == 0 {
            match exec(
                &inner.conn,
                "INSERT INTO Configuration (Name, Value) VALUES (:Name, :Value)",
                &[(":Name", &model.name), (":Value", &model.value)],
            ) {
                Err(error) => log::error!(
                    "Failed to insert configuration: {}, Error: {}",
                    error.query,
                    error.text()
                ),
                Ok(_) => {
                    if inner.settings_loaded {
                        inner.settings.insert(
                            model.name.clone(),
                            CachedSetting {
                                id: inner.conn.last_insert_rowid() as i32,
                                value: model.value.clone(),
                            },
                        );
                    }
                }
            }
        } else if updated && inner.settings_loaded {
            match inner.settings.get_mut(&model.name) {
                Some(setting) => setting.value = model.value.clone(),
                // A row the cache never saw: read again.
                None => inner.settings_loaded = false,
            }
        }

        commit(&inner.conn);
    }

    /// `getFormat()`: every format.
    pub fn get_formats(&self) -> Vec<FormatModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT f.Id, f.Name, f.Width, f.Height, f.FramesPerSecond FROM Format f",
            &[],
            format_row,
        )
    }

    /// `getFormat(name)`. Remembered, a name with no row included.
    pub fn get_format(&self, name: &str) -> FormatModel {
        let mut inner = self.lock();
        if let Some(model) = inner.formats_by_name.get(name) {
            return model.clone();
        }
        let model = select_first(
            &inner.conn,
            "SELECT f.Id, f.Name, f.Width, f.Height, f.FramesPerSecond FROM Format f WHERE f.Name = :Name",
            &[(":Name", &name)],
            format_row,
        );
        inner
            .formats_by_name
            .insert(name.to_string(), model.clone());
        model
    }

    /// `getLayoutPresets(scope)`, by name ignoring case.
    pub fn get_layout_presets(&self, scope: &str) -> Vec<LayoutPresetModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT l.Id, l.Name, l.Scope, l.Data FROM LayoutPreset l WHERE l.Scope = :Scope ORDER BY l.Name COLLATE NOCASE",
            &[(":Scope", &scope)],
            |row| LayoutPresetModel {
                id: int(row, 0),
                name: text(row, 1),
                scope: text(row, 2),
                data: text(row, 3),
            },
        )
    }

    /// `saveLayoutPreset`: saving over a name already used (ignoring case)
    /// replaces its data; otherwise a new preset.
    pub fn save_layout_preset(&self, name: &str, scope: &str, data: &str) {
        let inner = self.lock();
        let conn = &inner.conn;
        transaction(conn);
        let updated = log_exec(
            conn,
            "UPDATE LayoutPreset SET Data = :Data WHERE Scope = :Scope AND Name = :Name COLLATE NOCASE",
            &[(":Data", &data), (":Scope", &scope), (":Name", &name)],
        );
        // numRowsAffected() is -1 after a failed exec(): no insert then.
        if updated == Ok(0) {
            let _ = log_exec(
                conn,
                "INSERT INTO LayoutPreset (Name, Scope, Data) VALUES(:Name, :Scope, :Data)",
                &[(":Name", &name), (":Scope", &scope), (":Data", &data)],
            );
        }
        commit(conn);
    }

    /// `renameLayoutPreset`.
    pub fn rename_layout_preset(&self, id: i32, name: &str) {
        self.write(
            "UPDATE LayoutPreset SET Name = :Name WHERE Id = :Id",
            &[(":Name", &name), (":Id", &id)],
        );
    }

    /// `deleteLayoutPreset`.
    pub fn delete_layout_preset(&self, id: i32) {
        self.write("DELETE FROM LayoutPreset WHERE Id = :Id", &[(":Id", &id)]);
    }

    /// `getOpenRecent`: newest first.
    pub fn get_open_recent(&self) -> Vec<String> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT o.Id, o.Value FROM OpenRecent o ORDER BY o.Id DESC",
            &[],
            |row| text(row, 1),
        )
    }

    /// `insertOpenRecent`: adds a path and drops the oldest past ten. A path
    /// already in the list stays where it is, as in the original, but
    /// quietly: the original leaves it to the table's UNIQUE constraint,
    /// which logs a critical line each time (DIFFERENCES.md).
    pub fn insert_open_recent(&self, path: &str) {
        let inner = self.lock();
        let conn = &inner.conn;
        transaction(conn);
        let _ = log_exec(
            conn,
            "INSERT OR IGNORE INTO OpenRecent (Value) VALUES(:Value)",
            &[(":Value", &path)],
        );
        let count = select(conn, "SELECT Count(*) FROM OpenRecent", &[], |row| {
            int(row, 0)
        });
        if count.first().is_some_and(|&n| n > 10) {
            let _ = log_exec(
                conn,
                "DELETE FROM OpenRecent WHERE Id IN (SELECT min(Id) FROM OpenRecent)",
                &[],
            );
        }
        commit(conn);
    }

    /// `deleteOpenRecent`: clears the list.
    pub fn delete_open_recent(&self) {
        self.write("DELETE FROM OpenRecent", &[]);
    }

    /// `getPreset()`.
    pub fn get_presets(&self) -> Vec<PresetModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT p.Id, p.Name, p.Value FROM Preset p",
            &[],
            preset_row,
        )
    }

    /// `getPreset(name)`.
    pub fn get_preset(&self, name: &str) -> PresetModel {
        let inner = self.lock();
        select_first(
            &inner.conn,
            "SELECT p.Id, p.Name, p.Value FROM Preset p WHERE p.Name = :Name",
            &[(":Name", &name)],
            preset_row,
        )
    }

    /// `getPresetByFilter`: names containing `filter` (SQL `LIKE`, so `%` and
    /// `_` in it are wildcards, as they were).
    pub fn get_preset_by_filter(&self, filter: &str) -> Vec<PresetModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT p.Id, p.Name, p.Value FROM Preset p WHERE p.Name LIKE :Name ORDER BY p.Name, p.Id",
            &[(":Name", &like(filter))],
            preset_row,
        )
    }

    /// `insertPreset`. The model's id is not used.
    pub fn insert_preset(&self, model: &PresetModel) {
        self.write(
            "INSERT INTO Preset (Name, Value) VALUES(:Name, :Value)",
            &[(":Name", &model.name), (":Value", &model.value)],
        );
    }

    /// `deletePreset`.
    pub fn delete_preset(&self, id: i32) {
        self.write("DELETE FROM Preset WHERE Id = :Id", &[(":Id", &id)]);
    }

    fn id_values(&self, query: &str) -> Vec<(i32, String)> {
        let inner = self.lock();
        select(&inner.conn, query, &[], |row| (int(row, 0), text(row, 1)))
    }

    /// `getBlendMode`.
    pub fn get_blend_modes(&self) -> Vec<BlendModeModel> {
        self.id_values("SELECT b.Id, b.Value FROM BlendMode b")
            .into_iter()
            .map(|(id, value)| BlendModeModel { id, value })
            .collect()
    }

    /// `getChroma`.
    pub fn get_chromas(&self) -> Vec<ChromaModel> {
        self.id_values("SELECT c.Id, c.Value FROM Chroma c")
            .into_iter()
            .map(|(id, value)| ChromaModel { id, value })
            .collect()
    }

    /// `getDirection`.
    pub fn get_directions(&self) -> Vec<DirectionModel> {
        self.id_values("SELECT d.Id, d.Value FROM Direction d")
            .into_iter()
            .map(|(id, value)| DirectionModel { id, value })
            .collect()
    }

    /// `getTransition`.
    pub fn get_transitions(&self) -> Vec<TransitionModel> {
        self.id_values("SELECT t.Id, t.Value FROM Transition t")
            .into_iter()
            .map(|(id, value)| TransitionModel { id, value })
            .collect()
    }

    /// `getTween`.
    pub fn get_tweens(&self) -> Vec<TweenModel> {
        self.id_values("SELECT t.Id, t.Value FROM Tween t")
            .into_iter()
            .map(|(id, value)| TweenModel { id, value })
            .collect()
    }

    /// `getOscOutput`: by name.
    pub fn get_osc_outputs(&self) -> Vec<OscOutputModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT o.Id, o.Name, o.Address, o.Port, o.Description FROM OscOutput o ORDER BY o.Name",
            &[],
            osc_output_row,
        )
    }

    /// `insertOscOutput`. The model's id is not used.
    pub fn insert_osc_output(&self, model: &OscOutputModel) {
        self.write(
            "INSERT INTO OscOutput (Name, Address, Port, Description) VALUES(:Name, :Address, :Port, :Description)",
            &[
                (":Name", &model.name),
                (":Address", &model.address),
                (":Port", &model.port),
                (":Description", &model.description),
            ],
        );
    }

    /// `getOscOutputByName`.
    pub fn get_osc_output_by_name(&self, name: &str) -> OscOutputModel {
        let inner = self.lock();
        select_first(
            &inner.conn,
            "SELECT o.Id, o.Name, o.Address, o.Port, o.Description FROM OscOutput o WHERE o.Name = :Name",
            &[(":Name", &name)],
            osc_output_row,
        )
    }

    /// `getOscOutputByAddress`.
    pub fn get_osc_output_by_address(&self, address: &str) -> OscOutputModel {
        let inner = self.lock();
        select_first(
            &inner.conn,
            "SELECT o.Id, o.Name, o.Address, o.Port, o.Description FROM OscOutput o WHERE o.Address = :Address",
            &[(":Address", &address)],
            osc_output_row,
        )
    }

    /// `updateOscOutput`, by id.
    pub fn update_osc_output(&self, model: &OscOutputModel) {
        self.write(
            "UPDATE OscOutput SET Name = :Name, Address = :Address, Port = :Port, Description = :Description WHERE Id = :Id",
            &[
                (":Name", &model.name),
                (":Address", &model.address),
                (":Port", &model.port),
                (":Description", &model.description),
                (":Id", &model.id),
            ],
        );
    }

    /// `deleteOscOutput`.
    pub fn delete_osc_output(&self, id: i32) {
        self.write("DELETE FROM OscOutput WHERE Id = :Id", &[(":Id", &id)]);
    }

    /// `getGpiPorts`. Ports count from 0, the table from 1.
    ///
    /// Deliberate difference: an `Action` that is not a playout type threw out
    /// of `Playout::fromString` and ended the program; the row is now skipped
    /// and logged.
    pub fn get_gpi_ports(&self) -> Vec<GpiPortModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT g.Id, g.RisingEdge, g.Action FROM GpiPort g ORDER BY Id",
            &[],
            |row| (int(row, 0), int(row, 1), text(row, 2)),
        )
        .into_iter()
        .filter_map(
            |(id, rising, action)| match PlayoutType::from_name(&action) {
                Ok(action) => Some(GpiPortModel::new(id - 1, rising == 1, action)),
                Err(error) => {
                    log::error!("GpiPort {id}: {error}");
                    None
                }
            },
        )
        .collect()
    }

    /// `getGpoPorts`. Ports count from 0, the table from 1.
    pub fn get_gpo_ports(&self) -> Vec<GpoPortModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT g.Id, g.RisingEdge, g.PulseLengthMillis FROM GpoPort g ORDER BY Id",
            &[],
            |row| GpoPortModel::new(int(row, 0) - 1, int(row, 1) == 1, int(row, 2)),
        )
    }

    /// `updateGpiPort`.
    pub fn update_gpi_port(&self, model: &GpiPortModel) {
        // RisingEdge is bound as the text "1" or "0", as the C++ did; the
        // column's INTEGER affinity stores it as a number.
        let rising = if model.rising_edge { "1" } else { "0" };
        self.write(
            "UPDATE GpiPort SET Action = :Action, RisingEdge = :RisingEdge WHERE Id = :Id",
            &[
                (":Action", &model.action.as_str()),
                (":RisingEdge", &rising),
                (":Id", &(model.port + 1)),
            ],
        );
    }

    /// `updateGpoPort`.
    pub fn update_gpo_port(&self, model: &GpoPortModel) {
        let rising = if model.rising_edge { "1" } else { "0" };
        self.write(
            "UPDATE GpoPort SET PulseLengthMillis = :PulseLengthMillis, RisingEdge = :RisingEdge WHERE Id = :Id",
            &[
                (":PulseLengthMillis", &model.pulse_length_millis),
                (":RisingEdge", &rising),
                (":Id", &(model.port + 1)),
            ],
        );
    }

    /// `getType`.
    pub fn get_types(&self) -> Vec<TypeModel> {
        self.lock().get_types()
    }

    /// `getTypeByValue`. Only the id is read: the C++ selected one column and
    /// read the name from a second that was not there, so the name is always
    /// empty. Kept, since callers only ever used the id.
    pub fn get_type_by_value(&self, value: &str) -> TypeModel {
        let inner = self.lock();
        select_first(
            &inner.conn,
            "SELECT t.Id FROM Type t WHERE t.Value = :Value",
            &[(":Value", &value)],
            |row| TypeModel::new(int(row, 0), ""),
        )
    }

    /// `getDevice`: every device, by name.
    pub fn get_devices(&self) -> Vec<DeviceModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            &format!("{DEVICE_COLUMNS} ORDER BY d.Name"),
            &[],
            device_row,
        )
    }

    /// `getDeviceById`.
    pub fn get_device_by_id(&self, device_id: i32) -> DeviceModel {
        let inner = self.lock();
        select_first(
            &inner.conn,
            &format!("{DEVICE_COLUMNS} WHERE d.Id = :Id"),
            &[(":Id", &device_id)],
            device_row,
        )
    }

    /// `getDeviceByName`. Remembered until a device is written.
    pub fn get_device_by_name(&self, name: &str) -> DeviceModel {
        let mut inner = self.lock();
        if let Some(model) = inner.devices_by_name.get(name) {
            return model.clone();
        }
        let model = select_first(
            &inner.conn,
            &format!("{DEVICE_COLUMNS} WHERE d.Name = :Name"),
            &[(":Name", &name)],
            device_row,
        );
        inner
            .devices_by_name
            .insert(name.to_string(), model.clone());
        model
    }

    /// `getDeviceByAddress`.
    pub fn get_device_by_address(&self, address: &str) -> DeviceModel {
        self.lock().get_device_by_address(address)
    }

    /// `insertDevice`. The model's id is not used. On failure, the error text
    /// the C++ returned, and nothing written.
    pub fn insert_device(&self, model: &DeviceModel) -> Result<(), String> {
        let mut inner = self.lock();
        inner.devices_by_name.clear();
        self.devices_changed();
        let conn = &inner.conn;
        transaction(conn);
        let result = log_exec(
            conn,
            "INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) VALUES(:Name, :Address, :Port, :Username, :Password, :Description, :Version, :Shadow, :Channels, :ChannelFormats, :PreviewChannel, :LockedChannel, :TemplatePath, :MediaPath, :ServerPath)",
            &[
                (":Name", &model.name),
                (":Address", &model.address),
                (":Port", &model.port),
                (":Username", &model.username),
                (":Password", &model.password),
                (":Description", &model.description),
                (":Version", &model.version),
                (":Shadow", &model.shadow),
                (":Channels", &model.channels),
                (":ChannelFormats", &model.channel_formats),
                (":PreviewChannel", &model.preview_channel),
                (":LockedChannel", &model.locked_channel),
                (":TemplatePath", &model.template_path),
                (":MediaPath", &model.media_path),
                (":ServerPath", &model.server_path),
            ],
        );
        match result {
            Ok(_) => try_commit(conn).map_err(|error| error.text()),
            Err(error) => {
                rollback(conn);
                Err(error.text())
            }
        }
    }

    /// `updateDevice`, by id.
    pub fn update_device(&self, model: &DeviceModel) {
        self.write_device(
            "UPDATE Device SET Name = :Name, Address = :Address, Port = :Port, Username = :Username, Password = :Password, Description = :Description, Version = :Version, Shadow = :Shadow, Channels = :Channels, ChannelFormats = :ChannelFormats, PreviewChannel = :PreviewChannel, LockedChannel = :LockedChannel, TemplatePath = :TemplatePath, MediaPath = :MediaPath, ServerPath = :ServerPath WHERE Id = :Id",
            &[
                (":Name", &model.name),
                (":Address", &model.address),
                (":Port", &model.port),
                (":Username", &model.username),
                (":Password", &model.password),
                (":Description", &model.description),
                (":Version", &model.version),
                (":Shadow", &model.shadow),
                (":Channels", &model.channels),
                (":ChannelFormats", &model.channel_formats),
                (":PreviewChannel", &model.preview_channel),
                (":LockedChannel", &model.locked_channel),
                (":TemplatePath", &model.template_path),
                (":MediaPath", &model.media_path),
                (":ServerPath", &model.server_path),
                (":Id", &model.id),
            ],
        );
    }

    /// A number that changes whenever the Device or Format table may have
    /// changed (a device written or deleted, a server's INFO stored, a new
    /// database): readers of either can skip reading while it stands still.
    pub fn devices_revision(&self) -> u64 {
        self.devices_revision.load(Ordering::Acquire)
    }

    fn devices_changed(&self) {
        self.devices_revision.fetch_add(1, Ordering::AcqRel);
    }

    /// `updateDeviceVersion`: the version of every device at the model's address.
    pub fn update_device_version(&self, model: &DeviceModel) {
        self.write_device(
            "UPDATE Device SET Version = :Version WHERE Address = :Address",
            &[(":Version", &model.version), (":Address", &model.address)],
        );
    }

    /// `updateDeviceChannels`, by address.
    pub fn update_device_channels(&self, model: &DeviceModel) {
        self.write_device(
            "UPDATE Device SET Channels = :Channels WHERE Address = :Address",
            &[(":Channels", &model.channels), (":Address", &model.address)],
        );
    }

    /// `updateDeviceChannelFormats`, by address.
    pub fn update_device_channel_formats(&self, model: &DeviceModel) {
        self.write_device(
            "UPDATE Device SET ChannelFormats = :ChannelFormats WHERE Address = :Address",
            &[
                (":ChannelFormats", &model.channel_formats),
                (":Address", &model.address),
            ],
        );
    }

    /// `deleteDevice`: the device, its library, and its library's thumbnails.
    ///
    /// The order is the C++ order, Library rows last, so the thumbnails are
    /// found through them before they go.
    pub fn delete_device(&self, id: i32) {
        let mut inner = self.lock();
        inner.devices_by_name.clear();
        self.devices_changed();
        let conn = &inner.conn;
        transaction(conn);
        let _ = log_exec(conn, "DELETE FROM Device WHERE Id = :Id", &[(":Id", &id)]);
        let _ = log_exec(
            conn,
            "DELETE FROM Thumbnail WHERE Id IN (SELECT l.ThumbnailId FROM Library l WHERE DeviceId = :DeviceId)",
            &[(":DeviceId", &id)],
        );
        let _ = log_exec(
            conn,
            "DELETE FROM Library WHERE DeviceId = :DeviceId",
            &[(":DeviceId", &id)],
        );
        commit(conn);
    }

    fn library(&self, query: &str, params: Params<'_>) -> Vec<LibraryModel> {
        let inner = self.lock();
        select(&inner.conn, query, params, library_row)
    }

    /// `getLibraryMedia`: movies, stills and audio on every device.
    pub fn get_library_media(&self) -> Vec<LibraryModel> {
        self.lock().get_library_media()
    }

    /// `getLibraryTemplate`.
    pub fn get_library_template(&self) -> Vec<LibraryModel> {
        self.library(
            &format!("{LIBRARY_COLUMNS}WHERE  l.DeviceId = d.Id AND l.TypeId = t.Id AND l.TypeId = 5 ORDER BY l.Name, l.DeviceId"),
            &[],
        )
    }

    /// `getLibraryData`.
    pub fn get_library_data(&self) -> Vec<LibraryModel> {
        self.library(
            &format!("{LIBRARY_COLUMNS}WHERE  l.DeviceId = d.Id AND l.TypeId = t.Id AND l.TypeId = 2 ORDER BY l.Name, l.DeviceId"),
            &[],
        )
    }

    /// The three `getLibrary...ByFilter` functions, which differ only in the
    /// type condition. An empty filter with no devices ran no query at all in
    /// the C++ (it failed and logged); it answers nothing here too.
    ///
    /// Deliberate difference: the device addresses are bound as parameters
    /// rather than pasted between quotes, so an address with a `'` in it
    /// matches itself instead of breaking the query.
    fn library_by_filter(
        &self,
        type_condition: &str,
        filter: &str,
        devices: &[String],
    ) -> Vec<LibraryModel> {
        if filter.is_empty() && devices.is_empty() {
            // Nothing was prepared; exec() had no query (checked on Qt 6.4).
            log::error!("Failed to execute sql query: , Error: No query Unable to fetch row");
            return Vec::new();
        }

        let device_names: Vec<String> = (0..devices.len()).map(|i| format!(":D{i}")).collect();
        let head = format!(
            "{LIBRARY_COLUMNS}WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND {type_condition}"
        );
        let mut query = head.clone();
        // The statement as the C++ built it, addresses pasted between quotes,
        // for the log.
        let mut shown = head;
        if !filter.is_empty() {
            query.push_str(" AND l.Name LIKE :Name");
            shown.push_str(" AND l.Name LIKE :Name");
        }
        if !devices.is_empty() {
            query.push_str(&format!(" AND d.Address IN ({})", device_names.join(", ")));
            shown.push_str(&format!(" AND d.Address IN ('{}')", devices.join("', '")));
        }
        query.push_str(" ORDER BY l.Name, l.DeviceId");
        shown.push_str(" ORDER BY l.Name, l.DeviceId");

        let pattern = like(filter);
        let mut params: Vec<(&str, &dyn ToSql)> = Vec::new();
        if !filter.is_empty() {
            params.push((":Name", &pattern));
        }
        for (name, address) in device_names.iter().zip(devices) {
            params.push((name.as_str(), address));
        }
        let inner = self.lock();
        match try_select(&inner.conn, &query, &params, library_row) {
            Ok(rows) => rows,
            Err((mut error, rows)) => {
                error.query = shown;
                if matches!(error.stage, Stage::Prepare | Stage::Bind) {
                    // The C++ statement had a placeholder only for the filter.
                    error.stage = if filter.is_empty() {
                        Stage::NoQuery
                    } else {
                        Stage::Bind
                    };
                }
                log::error!("{error}");
                rows
            }
        }
    }

    /// `getLibraryMediaByFilter`.
    pub fn get_library_media_by_filter(
        &self,
        filter: &str,
        devices: &[String],
    ) -> Vec<LibraryModel> {
        self.library_by_filter(
            "(l.TypeId = 1 OR l.TypeId = 3 OR l.TypeId = 4)",
            filter,
            devices,
        )
    }

    /// `getLibraryTemplateByFilter`.
    pub fn get_library_template_by_filter(
        &self,
        filter: &str,
        devices: &[String],
    ) -> Vec<LibraryModel> {
        self.library_by_filter("l.TypeId = 5", filter, devices)
    }

    /// `getLibraryDataByFilter`.
    pub fn get_library_data_by_filter(
        &self,
        filter: &str,
        devices: &[String],
    ) -> Vec<LibraryModel> {
        self.library_by_filter("l.TypeId = 2", filter, devices)
    }

    /// `getLibraryByDeviceId`.
    pub fn get_library_by_device_id(&self, device_id: i32) -> Vec<LibraryModel> {
        self.library(
            &format!("{LIBRARY_COLUMNS}WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND d.Id = :Id ORDER BY l.Name, l.DeviceId"),
            &[(":Id", &device_id)],
        )
    }

    /// The names alone of one server's entries of one type (`MOVIE`), as
    /// [`Database::get_library_by_device_id`] orders them: the Inspector
    /// lists a server's clips each time a row on another server is
    /// selected, and reading whole entries took most of that.
    pub fn get_library_names(&self, device_id: i32, kind: &str) -> Vec<String> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT l.Name FROM Library l, Device d, Type t WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND d.Id = :Id AND t.Value = :Kind ORDER BY l.Name, l.DeviceId",
            &[(":Id", &device_id), (":Kind", &kind)],
            |row| text(row, 0),
        )
    }

    /// `getLibraryByDeviceIdAndFilter`.
    pub fn get_library_by_device_id_and_filter(
        &self,
        device_id: i32,
        filter: &str,
    ) -> Vec<LibraryModel> {
        if filter.is_empty() {
            return self.get_library_by_device_id(device_id);
        }
        self.library(
            &format!("{LIBRARY_COLUMNS}WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND d.Id = :Id AND l.Name LIKE :Name ORDER BY l.Name, l.DeviceId"),
            &[(":Id", &device_id), (":Name", &like(filter))],
        )
    }

    /// `getLibraryMediaByDeviceAddress`, in the order the rows were added.
    pub fn get_library_media_by_device_address(&self, address: &str) -> Vec<LibraryModel> {
        self.library(
            &format!("{LIBRARY_COLUMNS}WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND (l.TypeId = 1 OR l.TypeId = 3 OR l.TypeId = 4) AND d.Address = :Address ORDER BY l.Id, l.DeviceId"),
            &[(":Address", &address)],
        )
    }

    /// `getLibraryTemplateByDeviceAddress`, in the order the rows were added.
    pub fn get_library_template_by_device_address(&self, address: &str) -> Vec<LibraryModel> {
        self.library(
            &format!("{LIBRARY_COLUMNS}WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND l.TypeId = 5 AND d.Address = :Address ORDER BY l.Id, l.DeviceId"),
            &[(":Address", &address)],
        )
    }

    /// `getLibraryDataByDeviceAddress`, in the order the rows were added.
    pub fn get_library_data_by_device_address(&self, address: &str) -> Vec<LibraryModel> {
        self.library(
            &format!("{LIBRARY_COLUMNS}WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND l.TypeId = 2 AND d.Address = :Address ORDER BY l.Id, l.DeviceId"),
            &[(":Address", &address)],
        )
    }

    /// `getLibraryByNameAndDeviceId`.
    pub fn get_library_by_name_and_device_id(
        &self,
        name: &str,
        device_id: i32,
    ) -> Vec<LibraryModel> {
        self.lock()
            .get_library_by_name_and_device_id(name, device_id)
    }

    /// `updateLibraryMediaDetails`: fills in size and timestamp on rows that
    /// already exist, by name, for the device at `address`.
    pub fn update_library_media_details(&self, address: &str, models: &[LibraryModel]) {
        if models.is_empty() {
            return;
        }
        let inner = self.lock();
        let device_id = inner.get_device_by_address(address).id;
        let conn = &inner.conn;
        transaction(conn);
        for model in models {
            let _ = log_exec(
                conn,
                "UPDATE Library SET Size = :Size, Timestamp = :Timestamp WHERE DeviceId = :DeviceId AND Name = :Name",
                &[
                    (":Size", &model.size),
                    (":Timestamp", &model.timestamp),
                    (":DeviceId", &device_id),
                    (":Name", &model.name),
                ],
            );
        }
        commit(conn);
    }

    /// `updateLibraryMedia`: deletes and inserts in one transaction, rolled
    /// back whole if any statement fails, so a failed refresh leaves the
    /// library stale rather than empty.
    ///
    /// A model whose type is none of AUDIO, MOVIE and STILL takes the type of
    /// the model before it (or -1 for the first), as in the C++.
    pub fn update_library_media(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        let inner = self.lock();
        let device_id = inner.get_device_by_address(address).id;
        let types = inner.get_types();
        let type_id = |name: &str| types.iter().find(|t| t.name == name).map(|t| t.id);

        let mut type_ids = Vec::with_capacity(insert_models.len());
        let mut current = -1;
        for model in insert_models {
            if [AUDIO, MOVIE, STILL].contains(&model.r#type.as_str()) {
                current = type_id(&model.r#type).unwrap_or(current);
            }
            type_ids.push(current);
        }
        inner.refresh_library(
            address,
            device_id,
            delete_models,
            insert_models,
            &type_ids,
            false,
        );
    }

    /// `updateLibraryTemplate`.
    pub fn update_library_template(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        let inner = self.lock();
        let device_id = inner.get_device_by_address(address).id;
        let template = inner
            .get_types()
            .into_iter()
            .find(|t| t.name == TEMPLATE)
            .map_or(-1, |t| t.id);
        let type_ids = vec![template; insert_models.len()];
        inner.refresh_library(
            address,
            device_id,
            delete_models,
            insert_models,
            &type_ids,
            false,
        );
    }

    /// `updateLibraryData`. Deleting a dataset deletes its thumbnail too.
    pub fn update_library_data(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        let inner = self.lock();
        let device_id = inner.get_device_by_address(address).id;
        let types = inner.get_types();

        let mut type_ids = Vec::with_capacity(insert_models.len());
        let mut current = -1;
        for model in insert_models {
            if model.r#type == DATA {
                current = types
                    .iter()
                    .find(|t| t.name == DATA)
                    .map_or(current, |t| t.id);
            }
            type_ids.push(current);
        }
        inner.refresh_library(
            address,
            device_id,
            delete_models,
            insert_models,
            &type_ids,
            true,
        );
    }

    /// `deleteLibrary`: every library row of a device.
    pub fn delete_library(&self, device_id: i32) {
        self.write(
            "DELETE FROM Library WHERE DeviceId = :DeviceId",
            &[(":DeviceId", &device_id)],
        );
    }

    /// `getThumbnailByDeviceAddress`.
    pub fn get_thumbnail_by_device_address(&self, address: &str) -> Vec<ThumbnailModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT t.Id, t.Data, t.Timestamp, t.Size, l.Name, d.Address FROM Thumbnail t, Library l, Device d WHERE d.Address = :Address AND l.DeviceId = d.Id AND l.ThumbnailId = t.Id",
            &[(":Address", &address)],
            |row| ThumbnailModel {
                id: int(row, 0),
                data: text(row, 1),
                timestamp: text(row, 2),
                size: text(row, 3),
                name: text(row, 4),
                address: text(row, 5),
            },
        )
    }

    /// [`get_thumbnail_by_device_address`](Self::get_thumbnail_by_device_address)
    /// without the pictures: `data` is left empty. What `LibraryManager`
    /// needs to tell new thumbnails from stored ones (name, timestamp,
    /// size). The original loads every stored picture for that, which with
    /// 50,000 clips is gigabytes read on every `THUMBNAIL LIST` answer.
    pub fn get_thumbnail_keys_by_device_address(&self, address: &str) -> Vec<ThumbnailModel> {
        let inner = self.lock();
        select(
            &inner.conn,
            "SELECT t.Id, t.Timestamp, t.Size, l.Name, d.Address FROM Thumbnail t, Library l, Device d WHERE d.Address = :Address AND l.DeviceId = d.Id AND l.ThumbnailId = t.Id",
            &[(":Address", &address)],
            |row| ThumbnailModel {
                id: int(row, 0),
                data: String::new(),
                timestamp: text(row, 1),
                size: text(row, 2),
                name: text(row, 3),
                address: text(row, 4),
            },
        )
    }

    /// `getThumbnailByNameAndDeviceName`.
    pub fn get_thumbnail_by_name_and_device_name(
        &self,
        name: &str,
        device_name: &str,
    ) -> ThumbnailModel {
        let inner = self.lock();
        select_first(
            &inner.conn,
            "SELECT t.Id, t.Data, t.Timestamp, t.Size, l.Name, d.Name, d.Address FROM Thumbnail t, Library l, Device d WHERE l.Name = :Name AND d.Name = :DeviceName AND l.DeviceId = d.Id AND l.ThumbnailId = t.Id",
            &[(":Name", &name), (":DeviceName", &device_name)],
            // value("Name") found the first column of that name, l.Name.
            |row| ThumbnailModel {
                id: int(row, 0),
                data: text(row, 1),
                timestamp: text(row, 2),
                size: text(row, 3),
                name: text(row, 4),
                address: text(row, 6),
            },
        )
    }

    /// `updateThumbnail`: stores the thumbnail of every library row with the
    /// model's name on the device at the model's address, updating the one it
    /// has or adding one.
    pub fn update_thumbnail(&self, model: &ThumbnailModel) {
        let inner = self.lock();
        let device_id = inner.get_device_by_address(&model.address).id;
        let rows = inner.get_library_by_name_and_device_id(&model.name, device_id);
        let conn = &inner.conn;
        transaction(conn);
        for row in &rows {
            if row.thumbnail_id > 0 {
                let _ = log_exec(
                    conn,
                    "UPDATE Thumbnail SET Data = :Data, Timestamp = :Timestamp, Size = :Size WHERE Id = :Id",
                    &[
                        (":Data", &model.data),
                        (":Timestamp", &model.timestamp),
                        (":Size", &model.size),
                        (":Id", &row.thumbnail_id),
                    ],
                );
            } else {
                let inserted = log_exec(
                    conn,
                    "INSERT INTO Thumbnail (Data, Timestamp, Size) VALUES(:Data, :Timestamp, :Size)",
                    &[
                        (":Data", &model.data),
                        (":Timestamp", &model.timestamp),
                        (":Size", &model.size),
                    ],
                );
                // QSqlQuery::lastInsertId() is an invalid QVariant (0) after a
                // failed exec, not the connection's previous insert.
                let last_insert_id = match inserted {
                    Ok(_) => conn.last_insert_rowid() as i32,
                    Err(_) => 0,
                };
                let _ = log_exec(
                    conn,
                    "UPDATE Library SET ThumbnailId = :ThumbnailId WHERE Id = :Id",
                    &[(":ThumbnailId", &last_insert_id), (":Id", &row.id)],
                );
            }
        }
        commit(conn);
    }

    /// `deleteThumbnails`: every thumbnail, and the links to them from media
    /// rows. Template and data rows keep their (now dangling) ids, as before.
    pub fn delete_thumbnails(&self) {
        let inner = self.lock();
        let conn = &inner.conn;
        transaction(conn);
        let _ = log_exec(conn, "DELETE FROM Thumbnail", &[]);
        for model in inner.get_library_media() {
            if model.thumbnail_id > 0 {
                let _ = log_exec(
                    conn,
                    "UPDATE Library SET ThumbnailId = 0 WHERE Id = :Id",
                    &[(":Id", &model.id)],
                );
            }
        }
        commit(conn);
    }

    /// One statement in its own transaction, the shape of most C++ writers.
    fn write(&self, query: &str, params: Params<'_>) {
        let inner = self.lock();
        transaction(&inner.conn);
        let _ = log_exec(&inner.conn, query, params);
        commit(&inner.conn);
    }

    /// `write` for the Device table, which forgets the devices read by name.
    fn write_device(&self, query: &str, params: Params<'_>) {
        let mut inner = self.lock();
        inner.devices_by_name.clear();
        // Moved while the lock is held: a reader that sees the new number
        // waits for the lock, so reads what was written.
        self.devices_changed();
        transaction(&inner.conn);
        let _ = log_exec(&inner.conn, query, params);
        commit(&inner.conn);
    }
}

/// Where the C++ called `qFatal` on a failed query while creating or
/// upgrading the database (DatabaseManager.cpp:96, 104, 115, 132, 187, 198):
/// the same text, at error level, and [`Database::initialize`] returns the
/// error instead of ending the process. The failed script is rolled back and
/// the window stays up to say so (caspar-core's `open_database`).
// difference: db/failed-setup-query-is-not-fatal
fn failed_setup_query(error: &SqlError) {
    log::error!(
        "Failed to execute sql query: {}, Error: {}",
        error.query,
        error.text()
    );
}

impl Inner {
    fn clear_caches(&mut self) {
        self.settings_loaded = false;
        self.devices_by_name.clear();
        self.formats_by_name.clear();
    }

    /// `createDatabase()`: Schema.sql, then the version stamp.
    fn create_database(&mut self) -> Result<(), SqlError> {
        self.clear_caches();
        let conn = &self.conn;
        transaction(conn);

        let fatal = |error: SqlError| {
            rollback(conn);
            failed_setup_query(&error);
            error
        };

        for query in statements(SCHEMA) {
            exec(conn, query, &[]).map_err(fatal)?;
        }

        // The C++ client gave a new database on Windows a server on this machine.
        if cfg!(windows) {
            exec(
                conn,
                "INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) VALUES('Localhost', '127.0.0.1', 5250, '', '', '', '', 'No', 0, '', 0, 0, '', '', '')",
                &[],
            )
            .map_err(fatal)?;
        }

        // Schema.sql has no DurationUnit (change script 232 adds it, and a new
        // database runs no scripts), so a new install read durations in
        // frames on the rows while the scheduler played milliseconds. nick's
        // decision Q12 gives a new database the row; known issue 59.
        exec(
            conn,
            "INSERT INTO Configuration (Name, Value) VALUES('DurationUnit', 'Milliseconds')",
            &[],
        )
        .map_err(fatal)?;

        let version = DATABASE_VERSION.to_string();
        exec(
            conn,
            "UPDATE Configuration SET Value = :Value WHERE Name = 'DatabaseVersion'",
            &[(":Value", &version)],
        )
        .map_err(fatal)?;

        // A schema that was rolled back is no database at all.
        try_commit(conn).inspect_err(failed_setup_query)
    }

    /// `upgradeDatabase()`: each change script after the recorded version, in
    /// order, each in a transaction with the version stamp.
    fn upgrade_database(&mut self) -> Result<(), SqlError> {
        // The change scripts write settings directly, so whatever was read
        // before them is read again after. The same for devices and formats.
        self.clear_caches();
        let conn = &self.conn;

        let rows = try_select(
            conn,
            "SELECT c.Id, c.Name, c.Value FROM Configuration c WHERE c.Name = 'DatabaseVersion'",
            &[],
            |row| int(row, 2),
        )
        .map_err(|(error, _)| {
            failed_setup_query(&error);
            error
        })?;
        let mut version = rows.first().copied().unwrap_or(0);

        while version < DATABASE_VERSION {
            let number = version + 1;
            if let Some(script) = change_script(number) {
                transaction(conn);
                for query in statements(script) {
                    if let Err(error) = exec(conn, query, &[]) {
                        // A column or table that is already there is the state
                        // the script wanted, not a failure. SQLite has no ADD
                        // COLUMN IF NOT EXISTS, so the error is the only sign.
                        // A database where initialize() added the Device paths
                        // by hand meets 223, 235 and 240 this way.
                        let reason = error.text().to_lowercase();
                        if reason.contains("duplicate column name")
                            || reason.contains("already exists")
                        {
                            let start: String = query.trim().chars().take(60).collect();
                            log::debug!(
                                "ChangeScript-{number}: {start} was already applied, continuing"
                            );
                            continue;
                        }
                        // Anything else stops everything: carrying on past a
                        // script that did not apply would leave a database the
                        // code believes is newer than it is.
                        rollback(conn);
                        failed_setup_query(&error);
                        return Err(error);
                    }
                }

                if let Err(error) = exec(
                    conn,
                    "UPDATE Configuration SET Value = :Value WHERE Name = 'DatabaseVersion'",
                    &[(":Value", &number)],
                ) {
                    rollback(conn);
                    failed_setup_query(&error);
                    return Err(error);
                }

                // A script that was rolled back stops the upgrade: the next
                // one would stamp a version past it, and it would never run
                // again. The original's failed COMMIT left the transaction
                // open for the next script's to commit, so its upgrades
                // completed; stopping here keeps that (the next start runs
                // the script again).
                if let Err(error) = try_commit(conn) {
                    failed_setup_query(&error);
                    return Err(error);
                }
                log::debug!("Successfully updated to ChangeScript-{number}");
            }
            version += 1;
        }
        Ok(())
    }

    /// The safety net the C++ added for databases that missed a migration:
    /// Device.TemplatePath, MediaPath and ServerPath, added if missing, each
    /// with the original's two log lines.
    fn ensure_device_paths(&mut self) {
        let columns = select(&self.conn, "PRAGMA table_info(Device)", &[], |row| {
            text(row, 1)
        });
        let has = |name: &str| columns.iter().any(|c| c == name);
        let add = |column: &str| {
            let query = format!("ALTER TABLE Device ADD COLUMN {column} TEXT DEFAULT ''");
            exec(&self.conn, &query, &[])
                .err()
                .map(|error| error.text())
        };
        if !has("TemplatePath") {
            log::warn!("Device.TemplatePath column missing - adding it now");
            if let Some(error) = add("TemplatePath") {
                log::error!("Failed to add TemplatePath column: {error}");
            }
        }
        if !has("MediaPath") {
            log::warn!("Device.MediaPath column missing - adding it now");
            if let Some(error) = add("MediaPath") {
                log::error!("Failed to add MediaPath column: {error}");
            }
        }
        if !has("ServerPath") {
            log::warn!("Device.ServerPath column missing - adding it now");
            if let Some(error) = add("ServerPath") {
                log::error!("Failed to add ServerPath column: {error}");
            }
        }
    }

    fn load_settings(&mut self) {
        self.settings.clear();
        let rows = match try_select(
            &self.conn,
            "SELECT c.Id, c.Name, c.Value FROM Configuration c ORDER BY c.Id",
            &[],
            |row| (int(row, 0), text(row, 1), text(row, 2)),
        ) {
            Ok(rows) => rows,
            Err((error, _)) => {
                // Not marked loaded, so the next read tries again.
                log::error!("{error}");
                return;
            }
        };
        for (id, name, value) in rows {
            // A name stored twice answers with its first row, as the query did.
            self.settings
                .entry(name)
                .or_insert(CachedSetting { id, value });
        }
        self.settings_loaded = true;
    }

    fn get_types(&self) -> Vec<TypeModel> {
        select(&self.conn, "SELECT t.Id, t.Value FROM Type t", &[], |row| {
            TypeModel::new(int(row, 0), text(row, 1))
        })
    }

    fn get_device_by_address(&self, address: &str) -> DeviceModel {
        select_first(
            &self.conn,
            &format!("{DEVICE_COLUMNS} WHERE d.Address = :Address"),
            &[(":Address", &address)],
            device_row,
        )
    }

    fn get_library_media(&self) -> Vec<LibraryModel> {
        select(
            &self.conn,
            &format!("{LIBRARY_COLUMNS}WHERE  l.DeviceId = d.Id AND l.TypeId = t.Id AND (l.TypeId = 1 OR l.TypeId = 3 OR l.TypeId = 4) ORDER BY l.Name, l.DeviceId"),
            &[],
            library_row,
        )
    }

    fn get_library_by_name_and_device_id(&self, name: &str, device_id: i32) -> Vec<LibraryModel> {
        select(
            &self.conn,
            &format!("{LIBRARY_COLUMNS}WHERE  l.Name = :Name AND l.DeviceId = :DeviceId AND l.DeviceId = d.Id AND l.TypeId = t.Id"),
            &[(":Name", &name), (":DeviceId", &device_id)],
            library_row,
        )
    }

    /// The body shared by the three library refreshes.
    fn refresh_library(
        &self,
        address: &str,
        device_id: i32,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
        type_ids: &[i32],
        data: bool,
    ) {
        let conn = &self.conn;
        transaction(conn);
        let mut failures = 0;

        for model in delete_models {
            if data {
                if log_exec(
                    conn,
                    "DELETE FROM Thumbnail WHERE Id = :Id",
                    &[(":Id", &model.thumbnail_id)],
                )
                .is_err()
                {
                    failures += 1;
                }
                if log_exec(
                    conn,
                    "DELETE FROM Library WHERE Id = :Id AND TypeId = 2",
                    &[(":Id", &model.id)],
                )
                .is_err()
                {
                    failures += 1;
                }
            } else if log_exec(
                conn,
                "DELETE FROM Library WHERE Id = :Id",
                &[(":Id", &model.id)],
            )
            .is_err()
            {
                failures += 1;
            }
        }

        for (model, type_id) in insert_models.iter().zip(type_ids) {
            if log_exec(
                conn,
                "INSERT INTO Library (Name, DeviceId, TypeId, ThumbnailId, Timecode, Size, Timestamp) VALUES(:Name, :DeviceId, :TypeId, :ThumbnailId, :Timecode, :Size, :Timestamp)",
                &[
                    (":Name", &model.name),
                    (":DeviceId", &device_id),
                    (":TypeId", type_id),
                    (":ThumbnailId", &model.thumbnail_id),
                    // NULL only for the C++ null QString: a model built from
                    // `Default` and given a timecode keeps it.
                    (
                        ":Timecode",
                        &(!(model.timecode_null && model.timecode.is_empty()))
                            .then_some(&model.timecode),
                    ),
                    (":Size", &model.size),
                    (":Timestamp", &model.timestamp),
                ],
            )
            .is_err()
            {
                failures += 1;
            }
        }

        if failures > 0 {
            // The deletes have run and the inserts meant to replace them have
            // not, so committing would leave the library empty rather than
            // stale - the 2026-09-10 migration bug. A stale library still plays.
            rollback(conn);
            log::warn!(
                "Library refresh for {address} refused: {failures} statement(s) failed, keeping the rows it had"
            );
            return;
        }
        commit(conn);
    }
}

/// The path SQLite is given for `path`: see [`Database::open`].
#[cfg(windows)]
fn sqlite_path(path: &Path) -> std::path::PathBuf {
    // Well under 260: Windows refuses a folder past 248 (MAX_PATH less an
    // 8.3 name), and SQLite adds "-journal" and "-wal" to the name.
    if path.as_os_str().len() < 240 {
        return path.to_path_buf();
    }
    let Ok(absolute) = std::path::absolute(path) else {
        return path.to_path_buf();
    };
    let text = absolute.to_string_lossy();
    if text.starts_with(r"\\?\") || text.starts_with(r"\\.\") {
        absolute
    } else if let Some(share) = text.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{share}").into()
    } else {
        format!(r"\\?\{text}").into()
    }
}

#[cfg(not(windows))]
fn sqlite_path(path: &Path) -> std::path::PathBuf {
    path.to_path_buf()
}
