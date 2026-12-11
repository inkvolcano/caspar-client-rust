//! `Widgets/SheetDataResolver.{h,cpp}`: rows for templates, the sixty-a-minute
//! budget, and demand-driven warming.
//!
//! The state and every decision about it live in [`ResolverState`], which takes
//! the time as an argument and does no I/O, so the quota rules are tested on
//! their own. [`SheetDataResolver`] is the tokio side: it reads the cache and the
//! Sheets API with reqwest, warms the cache, spaces out warming, and publishes
//! strain on a ten-second tick, as the original's timers did.
//!
//! The original's `rowsReady`/`rowsFailed` signals tagged with a request id become
//! an `async fn` that returns the rows or the reason.

use crate::connection::{parse_connection, TemplateSheetConnection};
use crate::project::{template_file_path, SheetsProject, SheetsProjectRegistry};
use crate::rows::{
    rows_from_api_json, rows_from_cache_json, rows_to_cache_json, SheetRow, SheetRowsOrigin, Source,
};
use crate::settings::Settings;
use caspar_common::qt_json::{self, Json, JsonObject, JsonValue};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

/// `QUrl::toPercentEncoding`: everything but the unreserved characters.
pub const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// `QUrl::toPercentEncoding(text)`.
pub fn percent_encode(text: &str) -> String {
    qtcompat::percent::to_percent_encoding_str(text)
}

/// Milliseconds since the epoch, `QDateTime::currentMSecsSinceEpoch`.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// `QString::left(n)`, counted in UTF-16 units as Qt counts.
pub(crate) fn left_utf16(text: &str, n: usize) -> String {
    qtcompat::string::left_utf16(text, n).to_string()
}

/// One API key's worth of reads over the last minute (`SheetsKeyUsage`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetsKeyUsage {
    /// Digest of the key, or `"sheet:<id>"` when no project owns it.
    pub key_id: String,
    /// Empty when the spreadsheet belongs to no discovered project.
    pub project: String,
    /// Reads by this client.
    pub client_reads: i32,
    /// Reads by templates.
    pub template_reads: i32,
    /// Reads other applications reported.
    pub external_reads: i32,
}

impl SheetsKeyUsage {
    /// Every read.
    pub fn total(&self) -> i32 {
        self.client_reads + self.template_reads + self.external_reads
    }
}

/// The busiest key's reads (`SheetDataResolver::quotaUsage`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuotaUsage {
    /// Reads by this client.
    pub client_calls: i32,
    /// Reads by templates.
    pub template_calls: i32,
    /// Reads other applications reported.
    pub external_calls: i32,
    /// The project of the busiest key.
    pub busiest_project: String,
}

/// What another application last told us it was spending.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalReport {
    /// The application.
    pub source: String,
    /// The machine.
    pub host: String,
    /// When it reported, in milliseconds since the epoch.
    pub received_at: i64,
    /// The window its counts cover, in seconds.
    pub window_seconds: i32,
    /// spreadsheetId -> reads in that window
    pub reads: BTreeMap<String, i32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
/// A tab's rows kept for when the sheet cannot be read.
pub struct CachedRows {
    /// When they were read, in milliseconds since the epoch.
    pub taken_at: i64,
    /// The rows.
    pub rows: Vec<SheetRow>,
    /// Where they came from.
    pub origin: SheetRowsOrigin,
}

/// A report older than this no longer counts.
pub const EXTERNAL_REPORT_STALE_MS: i64 = 90_000;
/// At most this many reporting applications are kept.
pub const MAXIMUM_EXTERNAL_SOURCES: usize = 64;
/// At most this many sheets are read from one report.
pub const MAXIMUM_SHEETS_PER_REPORT: usize = 64;
/// One copy per tab, kept a day: the last thing known about a sheet when the
/// internet is gone.
pub const ROW_CACHE_KEEP_MS: i64 = 24 * 60 * 60 * 1000;
/// Under this a held copy answers a read outright.
pub const ROW_CACHE_FRESH_MS: i64 = 10_000;

/// `spreadsheetId|tab`.
pub fn warm_key(spreadsheet_id: &str, tab: &str) -> String {
    format!("{spreadsheet_id}|{tab}")
}

/// Everything the resolver knows, and every rule about it. No I/O.
#[derive(Debug, Default)]
pub struct ResolverState {
    /// device|template -> connection
    pub connection_cache: HashMap<String, TemplateSheetConnection>,
    /// Per spreadsheet: when this client read it.
    pub client_call_stamps: BTreeMap<String, Vec<i64>>,
    /// Per spreadsheet: when templates reading it were played.
    pub template_play_stamps: BTreeMap<String, Vec<i64>>,
    /// Per spreadsheet: when templates read it.
    pub template_read_stamps: BTreeMap<String, Vec<i64>>,
    /// Per spreadsheet: when it was read through the proxy.
    pub proxy_read_stamps: BTreeMap<String, Vec<i64>>,
    /// "source|host" -> what it said
    pub external_reports: BTreeMap<String, ExternalReport>,
    /// spreadsheetId|tab -> when it was last refreshed
    pub warmed_at: HashMap<String, i64>,
    /// Tabs waiting to be read ahead of demand.
    pub warm_queue: VecDeque<(SheetsProject, String)>,
    /// `spreadsheetId|tab` to the rows last read.
    pub row_cache: HashMap<String, CachedRows>,
}

/// Spreadsheets whose reads are counted at once. Anything on the network can
/// report a read of any id to the sheet cache server (`/strain?tick=1`); past
/// this, ids with no read in the last minute are forgotten, then the one read
/// longest ago (DIFFERENCES.md).
pub const MAXIMUM_COUNTED_SPREADSHEETS: usize = 1024;
/// Reads of one spreadsheet counted in one minute; older ones go first past
/// this. Google allows 300 a minute for a whole project.
pub const MAXIMUM_READS_PER_MINUTE: usize = 100_000;

fn prune_window(stamps: &mut Vec<i64>, now: i64) {
    let cutoff = now - 60_000;
    // The leading stamps older than the window, all at once: removing them one
    // by one from the front costs the square of their number.
    let old = stamps
        .iter()
        .position(|s| *s >= cutoff)
        .unwrap_or(stamps.len());
    stamps.drain(..old);
}

fn record(map: &mut BTreeMap<String, Vec<i64>>, spreadsheet_id: &str, now: i64) {
    if !map.contains_key(spreadsheet_id) && map.len() >= MAXIMUM_COUNTED_SPREADSHEETS {
        let cutoff = now - 60_000;
        map.retain(|_, stamps| stamps.iter().any(|s| *s >= cutoff));
        if map.len() >= MAXIMUM_COUNTED_SPREADSHEETS {
            let oldest = map
                .iter()
                .min_by_key(|(_, stamps)| stamps.iter().max().copied().unwrap_or(i64::MIN))
                .map(|(id, _)| id.clone());
            if let Some(oldest) = oldest {
                map.remove(&oldest);
            }
        }
    }
    let stamps = map.entry(spreadsheet_id.to_string()).or_default();
    stamps.push(now);
    prune_window(stamps, now);
    if stamps.len() > MAXIMUM_READS_PER_MINUTE {
        let excess = stamps.len() - MAXIMUM_READS_PER_MINUTE;
        stamps.drain(..excess);
    }
}

fn count_in_window(map: &BTreeMap<String, Vec<i64>>, spreadsheet_id: &str, cutoff: i64) -> i32 {
    map.get(spreadsheet_id)
        .map(|s| s.iter().filter(|t| **t >= cutoff).count() as i32)
        .unwrap_or(0)
}

/// Which budget a spreadsheet draws on: its project's key fingerprint, or
/// `"sheet:<id>"` when no project with a key owns it. Also the project's name.
pub fn budget_group_for(
    registry: &SheetsProjectRegistry,
    spreadsheet_id: &str,
) -> (String, String) {
    let project = registry.project_by_spreadsheet_id(spreadsheet_id);
    let fingerprint = project.key_fingerprint();
    let group = if fingerprint.is_empty() {
        format!("sheet:{spreadsheet_id}")
    } else {
        fingerprint
    };
    (group, project.name)
}

/// `quotaLimit`: SheetsQuotaPerMinute when positive, else 60.
pub fn quota_limit(settings: &dyn Settings) -> i32 {
    match qtcompat::to_int(&settings.get("SheetsQuotaPerMinute")) {
        Some(n) if n > 0 => n,
        _ => 60,
    }
}

/// `warmStaleSeconds`: SheetsWarmStaleSeconds when positive, else 30.
pub fn warm_stale_seconds(settings: &dyn Settings) -> i64 {
    match qtcompat::to_int(&settings.get("SheetsWarmStaleSeconds")) {
        Some(n) if n > 0 => n as i64,
        _ => 30,
    }
}

/// `warmSpacingMs`: SheetsWarmSpacingMs when positive, else 1500.
pub fn warm_spacing_ms(settings: &dyn Settings) -> u64 {
    match qtcompat::to_int(&settings.get("SheetsWarmSpacingMs")) {
        Some(n) if n > 0 => n as u64,
        _ => 1500,
    }
}

/// `cacheServiceUrl`: the configured cache, this client's own when it hosts one,
/// or the PHP service at its usual address.
pub fn cache_service_url(settings: &dyn Settings) -> String {
    let configured = settings.get("SheetsCacheUrl").trim().to_string();
    if !configured.is_empty() {
        return configured;
    }
    if settings.get("SheetsHostCache") == "true" {
        let port = match qtcompat::to_int(&settings.get("SheetsHostCachePort")) {
            Some(p) if p > 0 => p,
            _ => 3000,
        };
        return format!("http://localhost:{port}/cache");
    }
    "http://localhost:3000/local_server.php".into()
}

impl ResolverState {
    /// An empty state.
    pub fn new() -> Self {
        Self::default()
    }

    /// A read this client made outside the resolver: a read is a read.
    pub fn note_client_read(&mut self, spreadsheet_id: &str, now: i64) {
        if spreadsheet_id.is_empty() {
            return;
        }
        record(&mut self.client_call_stamps, spreadsheet_id, now);
    }

    /// `recordApiCall`.
    pub fn record_api_call(&mut self, spreadsheet_id: &str, now: i64) {
        record(&mut self.client_call_stamps, spreadsheet_id, now);
    }

    /// A template saying it just read the sheet: counted, and it replaces the
    /// guess made from plays rather than being added to it.
    pub fn note_template_read(&mut self, spreadsheet_id: &str, now: i64) {
        if spreadsheet_id.is_empty() {
            return;
        }
        record(&mut self.template_read_stamps, spreadsheet_id, now);
    }

    /// A read through the keyless proxy: traffic, not budget.
    pub fn note_proxy_read(&mut self, spreadsheet_id: &str, now: i64) {
        record(&mut self.proxy_read_stamps, spreadsheet_id, now);
    }

    /// A sheet template went to air. Counted only for templates already known to
    /// declare a source (nothing is read from disk while something goes to air),
    /// and its tab becomes wanted for the next play. Returns whether a warm was queued.
    pub fn note_template_played(
        &mut self,
        registry: &SheetsProjectRegistry,
        device_name: &str,
        template_name: &str,
        stale_seconds: i64,
        now: i64,
    ) -> bool {
        let key = format!("{device_name}|{template_name}");
        let Some(connection) = self.connection_cache.get(&key).cloned() else {
            return false;
        };
        if !connection.is_valid() {
            return false;
        }
        let project = registry.project_for_template(template_name);
        if !project.is_valid() {
            return false;
        }
        record(&mut self.template_play_stamps, &project.spreadsheet_id, now);
        self.note_demand(&project, &connection.tab, stale_seconds, now)
    }

    /// Demand is the whole trigger for warming: queued unless what is held is
    /// still fresh or it is already waiting. Returns whether it was queued.
    pub fn note_demand(
        &mut self,
        project: &SheetsProject,
        tab: &str,
        stale_seconds: i64,
        now: i64,
    ) -> bool {
        if !project.is_valid() || tab.is_empty() {
            return false;
        }
        let key = warm_key(&project.spreadsheet_id, tab);
        if let Some(at) = self.warmed_at.get(&key) {
            if now - at < stale_seconds * 1000 {
                return false;
            }
        }
        if self
            .warm_queue
            .iter()
            .any(|(p, t)| p.spreadsheet_id == project.spreadsheet_id && t == tab)
        {
            return false;
        }
        self.warm_queue
            .push_back((project.clone(), tab.to_string()));
        true
    }

    /// How many tabs wait to be read ahead.
    pub fn warm_queue_length(&self) -> usize {
        self.warm_queue.len()
    }

    fn is_report_fresh(report: &ExternalReport, now: i64) -> bool {
        now - report.received_at <= EXTERNAL_REPORT_STALE_MS
    }

    fn external_spreadsheet_ids(&self, now: i64) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        for report in self.external_reports.values() {
            if !Self::is_report_fresh(report, now) {
                continue;
            }
            for id in report.reads.keys() {
                if !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
        }
        ids
    }

    /// Every spreadsheet anything has been counted against, in the original's order.
    pub fn known_spreadsheet_ids(&self, now: i64) -> Vec<String> {
        let mut ids: Vec<String> = self.client_call_stamps.keys().cloned().collect();
        for map in [
            &self.template_play_stamps,
            &self.template_read_stamps,
            &self.proxy_read_stamps,
        ] {
            for id in map.keys() {
                if !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
        }
        for id in self.external_spreadsheet_ids(now) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// Reads other applications reported for `spreadsheet_id` that still count at `now`.
    pub fn external_reads_for(&self, spreadsheet_id: &str, now: i64) -> i32 {
        self.external_reports
            .values()
            .filter(|r| Self::is_report_fresh(r, now))
            .map(|r| r.reads.get(spreadsheet_id).copied().unwrap_or(0))
            .sum()
    }

    /// Every key with reads in the last minute, busiest first.
    pub fn quota_usage_by_key(
        &self,
        registry: &SheetsProjectRegistry,
        now: i64,
    ) -> Vec<SheetsKeyUsage> {
        let cutoff = now - 60_000;
        let mut per_key: BTreeMap<String, SheetsKeyUsage> = BTreeMap::new();

        for id in self.known_spreadsheet_ids(now) {
            let (group, name) = budget_group_for(registry, &id);
            let usage = per_key.entry(group.clone()).or_default();
            usage.key_id = group;
            if usage.project.is_empty() {
                usage.project = name;
            }
            usage.client_reads += count_in_window(&self.client_call_stamps, &id, cutoff);
            // A read a template reported for itself is the truth; a play is only
            // a stand-in for when it has not.
            let counted = count_in_window(&self.template_read_stamps, &id, cutoff);
            usage.template_reads += if counted > 0 {
                counted
            } else {
                count_in_window(&self.template_play_stamps, &id, cutoff)
            };
            usage.external_reads += self.external_reads_for(&id, now);
        }

        let mut result: Vec<SheetsKeyUsage> =
            per_key.into_values().filter(|u| u.total() > 0).collect();
        result.sort_by_key(|u| std::cmp::Reverse(u.total()));
        result
    }

    /// The key closest to its own limit, not the sum across keys.
    pub fn quota_usage(&self, registry: &SheetsProjectRegistry, now: i64) -> QuotaUsage {
        match self.quota_usage_by_key(registry, now).first() {
            Some(worst) => QuotaUsage {
                client_calls: worst.client_reads,
                template_calls: worst.template_reads,
                external_calls: worst.external_reads,
                busiest_project: worst.project.clone(),
            },
            None => QuotaUsage::default(),
        }
    }

    /// A report from another application spending the same key. Read for numbers
    /// and identity and nothing else.
    pub fn accept_external_report(&mut self, report: &JsonObject, now: i64) -> Result<(), String> {
        let sheets = report.get("sheets").items();
        if sheets.is_empty() {
            return Err("Expected a sheets array with at least one entry".into());
        }

        let mut entry = ExternalReport {
            source: left_utf16(report.get("source").str(), 64),
            host: left_utf16(report.get("host").str(), 64),
            received_at: now,
            ..Default::default()
        };
        if entry.source.is_empty() {
            entry.source = "unknown".into();
        }
        if entry.host.is_empty() {
            entry.host = "unknown".into();
        }
        let window = report.get("windowSeconds").int_or(60);
        entry.window_seconds = if window > 0 { window } else { 60 };

        for sheet in sheets.iter().take(MAXIMUM_SHEETS_PER_REPORT) {
            let sheet = sheet.object_or_empty();
            let id = left_utf16(sheet.get("spreadsheetId").str(), 128);
            if id.is_empty() {
                continue;
            }
            // "reads" is the plain way to say it; the client's own report is also
            // accepted verbatim, which lets one client report to another.
            let reads = if sheet.contains("reads") {
                sheet.get("reads").int_or(0)
            } else {
                sheet.get("clientReads").int_or(0) + sheet.get("templateReads").int_or(0)
            };
            if reads > 0 {
                entry.reads.insert(id, reads);
            }
        }

        if entry.reads.is_empty() {
            return Err("No sheet entry carried a spreadsheetId and a read count".into());
        }

        let key = format!("{}|{}", entry.source, entry.host);
        // A reporter that keeps changing its name must not grow this without bound.
        if !self.external_reports.contains_key(&key)
            && self.external_reports.len() >= MAXIMUM_EXTERNAL_SOURCES
        {
            let mut oldest: Option<(String, i64)> = None;
            for (candidate, r) in &self.external_reports {
                if oldest.as_ref().is_none_or(|(_, at)| r.received_at < *at) {
                    oldest = Some((candidate.clone(), r.received_at));
                }
            }
            if let Some((oldest, _)) = oldest {
                self.external_reports.remove(&oldest);
            }
        }
        self.external_reports.insert(key, entry);
        Ok(())
    }

    /// What this client knows, said plainly (`strainReport`). `host` is this
    /// machine's name and `at` the current UTC time in ISO form.
    pub fn strain_report(
        &self,
        registry: &SheetsProjectRegistry,
        limit_per_minute: i32,
        host: &str,
        at: &str,
        now: i64,
    ) -> Json {
        let cutoff = now - 60_000;
        let mut sheets = Vec::new();
        for id in self.known_spreadsheet_ids(now) {
            let client_reads = count_in_window(&self.client_call_stamps, &id, cutoff);
            let counted_reads = count_in_window(&self.template_read_stamps, &id, cutoff);
            let play_reads = count_in_window(&self.template_play_stamps, &id, cutoff);
            let proxy_reads = count_in_window(&self.proxy_read_stamps, &id, cutoff);
            let external_reads = self.external_reads_for(&id, now);
            let template_reads = if counted_reads > 0 {
                counted_reads
            } else {
                play_reads
            };
            if client_reads == 0 && template_reads == 0 && proxy_reads == 0 && external_reads == 0 {
                continue;
            }
            let (group, project_name) = budget_group_for(registry, &id);
            sheets.push(Json::from(caspar_common::json_object! {
                "spreadsheetId" => id,
                "project" => project_name,
                "keyId" => group,
                "clientReads" => client_reads,
                "templateReads" => template_reads,
                "templateReadsAre" => if counted_reads > 0 { "counted" } else { "estimated" },
                "templateReadsCounted" => counted_reads,
                "templateReadsEstimated" => play_reads,
                "externalReads" => external_reads,
                "total" => client_reads + template_reads + external_reads,
                "proxyReads" => proxy_reads,
            }));
        }

        let reporters: Vec<Json> = self
            .external_reports
            .values()
            .map(|external| {
                Json::from(caspar_common::json_object! {
                    "source" => &external.source,
                    "host" => &external.host,
                    "ageSeconds" => (now - external.received_at) as f64 / 1000.0,
                    "stale" => !Self::is_report_fresh(external, now),
                })
            })
            .collect();

        Json::from(caspar_common::json_object! {
            "source" => "casparcg-client",
            "host" => host,
            "windowSeconds" => 60,
            "limitPerMinute" => limit_per_minute,
            "at" => at,
            "sheets" => sheets,
            "warmQueue" => self.warm_queue_length(),
            "reporters" => reporters,
            "note" => "clientReads are exact; templateReads are counted where a template reported them and otherwise estimated from plays; proxyReads cost nothing against the limit",
        })
    }

    /// Copies older than a day go.
    pub fn trim_row_cache(&mut self, now: i64) {
        self.row_cache
            .retain(|_, held| now - held.taken_at <= ROW_CACHE_KEEP_MS);
    }

    /// A copy read under ten seconds ago answers a read outright.
    pub fn fresh_rows(&self, key: &str, now: i64) -> Option<CachedRows> {
        self.row_cache
            .get(key)
            .filter(|held| now - held.taken_at < ROW_CACHE_FRESH_MS)
            .cloned()
    }

    /// The outage cover: a non-empty copy up to a day old, marked as a cached
    /// copy with the time it was actually made.
    pub fn outage_rows(&self, key: &str, now: i64) -> Option<(Vec<SheetRow>, SheetRowsOrigin)> {
        let held = self.row_cache.get(key)?;
        if held.rows.is_empty() || now - held.taken_at > ROW_CACHE_KEEP_MS {
            return None;
        }
        let mut origin = held.origin.clone();
        origin.source = Source::Memory;
        if origin.cached_at_ms.is_none() {
            origin.cached_at_ms = Some(held.taken_at);
        }
        Some((held.rows.clone(), origin))
    }

    /// Keeps `rows` under `key`.
    pub fn hold(&mut self, key: String, rows: Vec<SheetRow>, origin: SheetRowsOrigin, now: i64) {
        self.row_cache.insert(
            key,
            CachedRows {
                taken_at: now,
                rows,
                origin,
            },
        );
    }
}

/// `QDateTime::fromMSecsSinceEpoch(ms).toString(Qt::ISODate)`: local time,
/// no offset.
fn iso_local(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

/// When the answering cache says it wrote this copy: the client's own service
/// sends `X-Sheet-Cached-At` (ISO) and `Last-Modified`; the PHP one neither.
pub fn cached_at_of(headers: &reqwest::header::HeaderMap) -> Option<i64> {
    if let Some(stamp) = headers
        .get("X-Sheet-Cached-At")
        .and_then(|v| v.to_str().ok())
    {
        if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(stamp.trim()) {
            return Some(parsed.timestamp_millis());
        }
    }
    let last_modified = headers.get(reqwest::header::LAST_MODIFIED)?.to_str().ok()?;
    chrono::DateTime::parse_from_rfc2822(last_modified.trim())
        .ok()
        .map(|d| d.timestamp_millis())
}

/// The resolver: the state above, the network, and the two timers.
#[derive(Clone)]
pub struct SheetDataResolver {
    state: Arc<Mutex<ResolverState>>,
    settings: Arc<dyn Settings>,
    registry: Arc<RwLock<SheetsProjectRegistry>>,
    http: reqwest::Client,
    sheets_api: Arc<RwLock<String>>,
    warm_wake: Arc<tokio::sync::Notify>,
    /// The two timers [`start`](Self::start) runs, for [`stop`](Self::stop).
    /// Each holds a clone of the resolver, so without a stop they would run
    /// (and keep the resolver) until the runtime itself went.
    timers: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
}

impl SheetDataResolver {
    /// A resolver over the projects in `registry`.
    pub fn new(settings: Arc<dyn Settings>, registry: Arc<RwLock<SheetsProjectRegistry>>) -> Self {
        Self {
            state: Arc::new(Mutex::new(ResolverState::new())),
            settings,
            registry,
            http: crate::build_client("Sheets", || {
                crate::qnam_sockets(reqwest::Client::builder())
                    .proxy(crate::qt_system_proxy())
                    .user_agent("CasparCG-Client")
            }),
            sheets_api: Arc::new(RwLock::new("https://sheets.googleapis.com".into())),
            warm_wake: Arc::new(tokio::sync::Notify::new()),
            timers: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Point API reads somewhere else. For tests; the client always reads Google.
    pub fn set_sheets_api(&self, base: &str) {
        *self.sheets_api.write().unwrap() = base.trim_end_matches('/').to_string();
    }

    /// Where API reads go (`https://sheets.googleapis.com` unless a test moved it).
    pub fn sheets_api(&self) -> String {
        self.sheets_api.read().unwrap().clone()
    }

    /// The HTTP client API reads use (User-Agent `CasparCG-Client`).
    pub fn http(&self) -> reqwest::Client {
        self.http.clone()
    }

    /// The state, locked.
    pub fn state(&self) -> std::sync::MutexGuard<'_, ResolverState> {
        self.state.lock().unwrap()
    }

    /// The project registry.
    pub fn registry(&self) -> Arc<RwLock<SheetsProjectRegistry>> {
        self.registry.clone()
    }

    /// The settings.
    pub fn settings(&self) -> Arc<dyn Settings> {
        self.settings.clone()
    }

    /// Start the ten-second tick (strain out, old copies trimmed) and the warm
    /// queue. Must be called inside a tokio runtime.
    pub fn start(&self) {
        let tick = self.clone();
        let tick = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(10));
            // One catch-up tick after a sleep, as the original's QTimer.
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            interval.tick().await;
            loop {
                interval.tick().await;
                tick.publish_strain().await;
                tick.state().trim_row_cache(now_ms());
            }
        });

        let warm = self.clone();
        let warm = tokio::spawn(async move {
            loop {
                let next = warm.state().warm_queue.pop_front();
                match next {
                    Some((project, tab)) => {
                        warm.warm_now(&project, &tab).await;
                        if warm.state().warm_queue_length() > 0 {
                            // Spaced out on purpose: a rundown full of sheet
                            // templates should trickle, not burst.
                            tokio::time::sleep(Duration::from_millis(warm_spacing_ms(
                                &*warm.settings,
                            )))
                            .await;
                        }
                    }
                    None => warm.warm_wake.notified().await,
                }
            }
        });
        let mut timers = self.timers.lock().unwrap();
        timers.push(tick.abort_handle());
        timers.push(warm.abort_handle());
    }

    /// Stop the timers [`start`](Self::start) started: the original's
    /// `QTimer`s stopped with the application. Called on quit, so that no
    /// task is left for the runtime to cancel.
    pub fn stop(&self) {
        for timer in self.timers.lock().unwrap().drain(..) {
            timer.abort();
        }
    }

    /// The declaration a template carries, remembered per device and template.
    pub fn connection_for(
        &self,
        device_name: &str,
        template_name: &str,
    ) -> TemplateSheetConnection {
        let key = format!("{device_name}|{template_name}");
        if let Some(c) = self.state().connection_cache.get(&key) {
            return c.clone();
        }
        let connection = parse_connection(&template_file_path(
            &*self.settings,
            device_name,
            template_name,
        ));
        self.state()
            .connection_cache
            .insert(key, connection.clone());
        connection
    }

    /// Drop the remembered declaration so the file is read again.
    pub fn forget_connection(&self, device_name: &str, template_name: &str) {
        self.state()
            .connection_cache
            .remove(&format!("{device_name}|{template_name}"));
    }

    /// Counts a read by this client.
    pub fn note_client_read(&self, spreadsheet_id: &str) {
        self.state().note_client_read(spreadsheet_id, now_ms());
    }

    /// Counts a read by a template.
    pub fn note_template_read(&self, spreadsheet_id: &str) {
        self.state().note_template_read(spreadsheet_id, now_ms());
    }

    /// Notes that a template was played, so its sheet is read ahead.
    pub fn note_template_played(&self, device_name: &str, template_name: &str) {
        let registry = self.registry.read().unwrap().clone();
        let stale = warm_stale_seconds(&*self.settings);
        if self
            .state()
            .note_template_played(&registry, device_name, template_name, stale, now_ms())
        {
            self.warm_wake.notify_one();
        }
    }

    /// Notes that a tab is wanted, queueing a read ahead if it is stale.
    pub fn note_demand(&self, project: &SheetsProject, tab: &str) {
        let stale = warm_stale_seconds(&*self.settings);
        if self.state().note_demand(project, tab, stale, now_ms()) {
            self.warm_wake.notify_one();
        }
    }

    /// Takes a usage report from another application.
    pub fn accept_external_report(&self, report: &JsonObject) -> Result<(), String> {
        self.state().accept_external_report(report, now_ms())
    }

    /// Reads over the last minute, per API key.
    pub fn quota_usage_by_key(&self) -> Vec<SheetsKeyUsage> {
        let registry = self.registry.read().unwrap().clone();
        self.state().quota_usage_by_key(&registry, now_ms())
    }

    /// The busiest key's reads over the last minute.
    pub fn quota_usage(&self) -> QuotaUsage {
        let registry = self.registry.read().unwrap().clone();
        self.state().quota_usage(&registry, now_ms())
    }

    /// The reads per minute allowed (`SheetsQuotaPerMinute`).
    pub fn quota_limit(&self) -> i32 {
        quota_limit(&*self.settings)
    }

    /// The strain report other applications are sent.
    pub fn strain_report(&self) -> Json {
        let registry = self.registry.read().unwrap().clone();
        let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        self.state().strain_report(
            &registry,
            quota_limit(&*self.settings),
            &caspar_ops::template_installer::host_name(),
            &at,
            now_ms(),
        )
    }

    /// Where the strain report goes (`SheetsStrainReportUrl`).
    pub fn strain_report_url(&self) -> String {
        self.settings.get("SheetsStrainReportUrl")
    }

    /// The sheet cache service's address.
    pub fn cache_service_url(&self) -> String {
        cache_service_url(&*self.settings)
    }

    /// Every row of a tab: from memory when read a moment ago, else the cache,
    /// else the sheet, else (the internet gone) the copy held for a day.
    pub async fn fetch_rows(
        &self,
        project: &SheetsProject,
        tab: &str,
        force_reload: bool,
    ) -> Result<(Vec<SheetRow>, SheetRowsOrigin), String> {
        if !project.is_valid() || tab.is_empty() {
            return Err("No sheet project for this template".into());
        }

        self.note_demand(project, tab);

        let key = warm_key(&project.spreadsheet_id, tab);
        if !force_reload {
            if let Some(held) = self.state().fresh_rows(&key, now_ms()) {
                return Ok((held.rows, held.origin));
            }
        }

        let url = format!(
            "{}?spreadsheetId={}&sheetNumber={}",
            self.cache_service_url(),
            project.spreadsheet_id,
            percent_encode(tab)
        );
        if let Ok(reply) = self.http.get(&url).send().await {
            if reply.status().as_u16() == 200 {
                let cached_at = cached_at_of(reply.headers());
                if let Ok(body) = reply.bytes().await {
                    let (rows, columns) = rows_from_cache_json(&body);
                    if !rows.is_empty() {
                        let origin = SheetRowsOrigin {
                            source: Source::Cache,
                            cached_at_ms: cached_at,
                            columns,
                        };
                        self.state()
                            .hold(key, rows.clone(), origin.clone(), now_ms());
                        return Ok((rows, origin));
                    }
                }
            }
        }

        // A miss, a bypass, or no service at all: the sheet itself has to answer.
        self.request_from_api(project, tab).await
    }

    async fn request_from_api(
        &self,
        project: &SheetsProject,
        tab: &str,
    ) -> Result<(Vec<SheetRow>, SheetRowsOrigin), String> {
        self.state()
            .record_api_call(&project.spreadsheet_id, now_ms());

        let url = format!(
            "{}/v4/spreadsheets/{}/values/{}?key={}",
            self.sheets_api.read().unwrap(),
            project.spreadsheet_id,
            percent_encode(tab),
            project.api_key
        );
        let key = warm_key(&project.spreadsheet_id, tab);

        // `reply->errorString()` in Qt's words; an HTTP error names the URL
        // with its key redacted, as the panel's do.
        let body = match self.http.get(&url).send().await {
            Ok(reply) if reply.status().is_success() => reply
                .bytes()
                .await
                .map_err(|e| crate::net_error::reply_error_string(&e)),
            Ok(reply) => Err(format!(
                "Error transferring {} - server replied: {}",
                crate::panel::redacted_url(&url),
                crate::net_error::reply_reason(&reply)
            )),
            Err(error) => Err(crate::net_error::reply_error_string(&error)),
        };

        let body = match body {
            Ok(body) => body,
            Err(why) => {
                // The internet is likely gone. The last rows held for the tab, if
                // under a day old, are still the best answer there is.
                if let Some(held) = self.state().outage_rows(&key, now_ms()) {
                    log::warn!(
                        "Sheet {} tab {tab} unreachable ({why}); answering from the copy held since {}",
                        project.spreadsheet_id,
                        iso_local(held.1.cached_at_ms.unwrap_or_default())
                    );
                    return Ok(held);
                }
                return Err(format!("Sheet unreachable: {why}"));
            }
        };

        let (rows, columns) = rows_from_api_json(&body);
        if rows.is_empty() {
            return Err(format!("Tab '{tab}' returned no rows"));
        }

        // Paid for either way, so leave the cache warmer than we found it.
        self.warm_cache(project, tab, &rows).await;

        let origin = SheetRowsOrigin {
            source: Source::Sheet,
            cached_at_ms: Some(now_ms()),
            columns,
        };
        self.state()
            .hold(key, rows.clone(), origin.clone(), now_ms());
        Ok((rows, origin))
    }

    /// Write rows into the cache so templates find them warm. Best effort, never
    /// reports failure. `via=client` so a cache that counts writes as reads does
    /// not count this one: it follows a read already counted here.
    pub async fn warm_cache(&self, project: &SheetsProject, tab: &str, rows: &[SheetRow]) {
        if !project.is_valid() || tab.is_empty() || rows.is_empty() {
            return;
        }
        let url = format!(
            "{}?spreadsheetId={}&sheetNumber={}&via=client",
            self.cache_service_url(),
            project.spreadsheet_id,
            percent_encode(tab)
        );
        let _ = self
            .http
            .post(&url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(rows_to_cache_json(rows))
            .send()
            .await;
    }

    async fn warm_now(&self, project: &SheetsProject, tab: &str) {
        // Marked before the read, so a slow refresh cannot queue itself again.
        self.state()
            .warmed_at
            .insert(warm_key(&project.spreadsheet_id, tab), now_ms());

        if !project.proxy_url.trim().is_empty() {
            self.warm_from_proxy(project, tab).await;
            return;
        }

        // No proxy, so this comes out of the budget: only while there is room.
        let usage = self.quota_usage();
        if usage.client_calls + usage.template_calls >= self.quota_limit() / 2 {
            return;
        }
        let _ = self.request_from_api(project, tab).await;
    }

    /// Warming through the keyless proxy the templates name in project.js.
    async fn warm_from_proxy(&self, project: &SheetsProject, tab: &str) {
        let mut base = project.proxy_url.trim().to_string();
        if !base.ends_with('/') {
            base.push('/');
        }
        let url = format!("{base}{}/{}", project.spreadsheet_id, percent_encode(tab));
        let key = warm_key(&project.spreadsheet_id, tab);

        let body = match self.http.get(&url).send().await {
            Ok(reply) if reply.status().as_u16() == 200 => reply.bytes().await.ok(),
            _ => None,
        };
        let parsed = body
            .map(|b| rows_from_cache_json(&b))
            .filter(|(rows, _)| !rows.is_empty());
        let Some((rows, columns)) = parsed else {
            // Let it be asked for again shortly rather than pretending it is fresh.
            self.state().warmed_at.remove(&key);
            return;
        };

        {
            let mut state = self.state();
            let now = now_ms();
            state.note_proxy_read(&project.spreadsheet_id, now);
            let origin = SheetRowsOrigin {
                source: Source::Proxy,
                cached_at_ms: Some(now),
                columns,
            };
            state.hold(key, rows.clone(), origin, now);
        }
        self.warm_cache(project, tab, &rows).await;
    }

    /// Publish strain outward, when somewhere to publish it is configured and
    /// something happened.
    pub async fn publish_strain(&self) {
        let url = self.strain_report_url();
        if url.is_empty() {
            return;
        }
        let report = self.strain_report();
        if report.get("sheets").items().is_empty() {
            return;
        }
        let _ = self
            .http
            .post(&url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(qt_json::to_compact(&report))
            .send()
            .await;
    }
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 365).
    use super::*;

    #[test]
    fn the_clock_and_the_day_a_copy_is_kept() {
        let system = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        assert!((now_ms() - system).abs() < 5_000);
        assert_eq!(ROW_CACHE_KEEP_MS, 86_400_000);
    }

    #[test]
    fn keys_windows_and_settings() {
        assert_eq!(warm_key("abc", "Rows"), "abc|Rows");

        // A minute's window: a stamp exactly a minute old still counts.
        let mut stamps = vec![1_000, 40_000, 61_000, 100_000];
        prune_window(&mut stamps, 101_000);
        assert_eq!(stamps, [61_000, 100_000]);
        let mut stamps = vec![41_000, 100_000];
        prune_window(&mut stamps, 101_000);
        assert_eq!(stamps, [41_000, 100_000]);

        let settings = crate::MemorySettings::new();
        assert_eq!(quota_limit(&settings), 60);
        assert_eq!(warm_stale_seconds(&settings), 30);
        settings.set("SheetsQuotaPerMinute", "0");
        settings.set("SheetsWarmStaleSeconds", "0");
        assert_eq!(quota_limit(&settings), 60);
        assert_eq!(warm_stale_seconds(&settings), 30);
        settings.set("SheetsQuotaPerMinute", "1");
        settings.set("SheetsWarmStaleSeconds", "7");
        assert_eq!(quota_limit(&settings), 1);
        assert_eq!(warm_stale_seconds(&settings), 7);

        assert_eq!(warm_spacing_ms(&settings), 1500);
        settings.set("SheetsWarmSpacingMs", "0");
        assert_eq!(warm_spacing_ms(&settings), 1500);
        settings.set("SheetsWarmSpacingMs", "-5");
        assert_eq!(warm_spacing_ms(&settings), 1500);
        settings.set("SheetsWarmSpacingMs", "250");
        assert_eq!(warm_spacing_ms(&settings), 250);
        settings.set("SheetsWarmStaleSeconds", "-5");
        assert_eq!(warm_stale_seconds(&settings), 30);

        assert_eq!(
            cache_service_url(&settings),
            "http://localhost:3000/local_server.php"
        );
        settings.set("SheetsHostCache", "true");
        assert_eq!(cache_service_url(&settings), "http://localhost:3000/cache");
        settings.set("SheetsHostCachePort", "0");
        assert_eq!(cache_service_url(&settings), "http://localhost:3000/cache");
        settings.set("SheetsHostCachePort", "-1");
        assert_eq!(cache_service_url(&settings), "http://localhost:3000/cache");
        settings.set("SheetsHostCachePort", "8123");
        assert_eq!(cache_service_url(&settings), "http://localhost:8123/cache");
        settings.set("SheetsCacheUrl", " http://cache.example/sheets ");
        assert_eq!(cache_service_url(&settings), "http://cache.example/sheets");
    }

    #[test]
    fn when_the_cache_says_it_wrote_a_copy() {
        use reqwest::header::{HeaderMap, HeaderValue, LAST_MODIFIED};
        let mut headers = HeaderMap::new();
        assert_eq!(cached_at_of(&headers), None);
        headers.insert(
            LAST_MODIFIED,
            HeaderValue::from_static("Tue, 01 Sep 2026 10:00:00 GMT"),
        );
        assert_eq!(cached_at_of(&headers), Some(1_788_256_800_000));
        headers.insert(
            "X-Sheet-Cached-At",
            HeaderValue::from_static("2026-09-01T10:00:01.500Z"),
        );
        assert_eq!(cached_at_of(&headers), Some(1_788_256_801_500));
        headers.insert("X-Sheet-Cached-At", HeaderValue::from_static("garbage"));
        assert_eq!(cached_at_of(&headers), Some(1_788_256_800_000));
    }

    fn project(id: &str) -> SheetsProject {
        SheetsProject {
            name: "SEVILLE".into(),
            spreadsheet_id: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn demand_queues_a_tab_once_and_not_while_fresh() {
        let mut state = ResolverState::new();
        assert!(!state.note_demand(&project(""), "Rows", 30, 0), "no sheet");
        assert!(!state.note_demand(&project("s1"), "", 30, 0), "no tab");
        assert!(state.note_demand(&project("s1"), "Rows", 30, 100_000));
        assert!(
            !state.note_demand(&project("s1"), "Rows", 30, 100_000),
            "already waiting"
        );
        assert!(state.note_demand(&project("s1"), "Other", 30, 100_000));
        assert!(state.note_demand(&project("s2"), "Rows", 30, 100_000));
        assert_eq!(state.warm_queue_length(), 3);

        // Warmed at 100 s: fresh for 30 s, stale from then on.
        let mut state = ResolverState::new();
        state.warmed_at.insert(warm_key("s1", "Rows"), 100_000);
        assert!(!state.note_demand(&project("s1"), "Rows", 30, 129_999));
        assert!(state.note_demand(&project("s1"), "Rows", 30, 130_000));
    }

    #[test]
    fn calls_are_counted_per_spreadsheet_in_the_last_minute() {
        let registry = SheetsProjectRegistry::default();
        let mut state = ResolverState::new();
        state.note_client_read("s1", 1_000);
        state.record_api_call("s1", 50_000);
        state.note_client_read("s1", 60_000);
        state.note_client_read("", 60_000);
        // Asked at 70 s, before anything else is recorded (which would prune).
        let usage = state.quota_usage_by_key(&registry, 70_000);
        assert_eq!(usage.len(), 1);
        assert_eq!(usage[0].key_id, "sheet:s1");
        assert_eq!(
            usage[0].client_reads, 2,
            "the one at 1 s is past the minute"
        );
        assert_eq!(state.quota_usage(&registry, 70_000).client_calls, 2);
        let strain = state.strain_report(&registry, 60, "me", "now", 70_000);
        let strain = qt_json::to_compact(&strain);
        assert!(strain.contains(r#""clientReads":2"#), "{strain}");
    }

    fn report(source: &str, sheets: &str) -> JsonObject {
        qt_json::parse_object(
            format!(r#"{{"source":"{source}","host":"h","sheets":{sheets}}}"#).as_bytes(),
        )
    }

    #[test]
    fn external_reports_count_for_ninety_seconds_and_are_bounded() {
        let mut state = ResolverState::new();
        assert!(state
            .accept_external_report(&report("a", r#"[]"#), 0)
            .is_err());
        assert_eq!(
            state.accept_external_report(
                &report("a", r#"[{"spreadsheetId": "s1", "reads": 0}]"#),
                0
            ),
            Err("No sheet entry carried a spreadsheetId and a read count".into())
        );
        state
            .accept_external_report(
                &report(
                    "a",
                    r#"[{"spreadsheetId": "s1", "clientReads": 2, "templateReads": 3},
                           {"spreadsheetId": "s2", "reads": 1}]"#,
                ),
                10_000,
            )
            .unwrap();
        assert_eq!(state.external_reports["a|h"].window_seconds, 60);
        for (given, kept) in [(0, 60), (-3, 60), (30, 30)] {
            let mut with_window = report("w", r#"[{"spreadsheetId": "s1", "reads": 1}]"#);
            with_window.insert("windowSeconds", Json::Integer(given));
            let mut other = ResolverState::new();
            other.accept_external_report(&with_window, 0).unwrap();
            assert_eq!(other.external_reports["w|h"].window_seconds, kept);
        }
        assert_eq!(state.external_reads_for("s1", 10_000), 5);
        assert_eq!(state.external_reads_for("s2", 10_000), 1);
        assert_eq!(
            state.external_reads_for("s1", 100_000),
            5,
            "90 s old still counts"
        );
        assert_eq!(state.external_reads_for("s1", 100_001), 0);
        assert!(ResolverState::is_report_fresh(
            &state.external_reports["a|h"],
            100_000
        ));
        assert!(!ResolverState::is_report_fresh(
            &state.external_reports["a|h"],
            100_001
        ));

        // At most 64 reporters: a new one pushes out the oldest.
        let mut state = ResolverState::new();
        for i in 0..MAXIMUM_EXTERNAL_SOURCES {
            state
                .accept_external_report(
                    &report(&format!("r{i}"), r#"[{"spreadsheetId": "s", "reads": 1}]"#),
                    // r0 and r1 are equally old: the first found goes.
                    1_000 + (i as i64 - 1).max(0),
                )
                .unwrap();
        }
        // An old reporter reporting again replaces itself, pushing out nobody.
        state
            .accept_external_report(
                &report("r5", r#"[{"spreadsheetId": "s", "reads": 1}]"#),
                5_000,
            )
            .unwrap();
        assert_eq!(state.external_reports.len(), MAXIMUM_EXTERNAL_SOURCES);
        assert!(state.external_reports.contains_key("r0|h"));
        state
            .accept_external_report(
                &report("new", r#"[{"spreadsheetId": "s", "reads": 1}]"#),
                6_000,
            )
            .unwrap();
        assert_eq!(state.external_reports.len(), MAXIMUM_EXTERNAL_SOURCES);
        assert!(
            !state.external_reports.contains_key("r0|h"),
            "the oldest went"
        );
        assert!(state.external_reports.contains_key("r1|h"));
        assert!(state.external_reports.contains_key("new|h"));
    }

    #[test]
    fn held_rows_answer_for_ten_seconds_and_cover_an_outage_for_a_day() {
        let mut state = ResolverState::new();
        let rows = vec![SheetRow::from([("A".to_string(), "1".to_string())])];
        state.hold("k".into(), rows.clone(), SheetRowsOrigin::default(), 1_000);
        state.hold(
            "empty".into(),
            Vec::new(),
            SheetRowsOrigin::default(),
            1_000,
        );
        assert_eq!(state.fresh_rows("k", 10_999).unwrap().rows, rows);
        assert!(state.fresh_rows("k", 11_000).is_none());
        assert!(state.fresh_rows("other", 1_000).is_none());

        let (held, origin) = state.outage_rows("k", 1_000 + ROW_CACHE_KEEP_MS).unwrap();
        assert_eq!(held, rows);
        assert_eq!(origin.source, Source::Memory);
        assert_eq!(origin.cached_at_ms, Some(1_000));
        assert!(state.outage_rows("k", 1_001 + ROW_CACHE_KEEP_MS).is_none());
        assert!(state.outage_rows("empty", 1_000).is_none());

        state.trim_row_cache(1_000 + ROW_CACHE_KEEP_MS);
        assert!(state.row_cache.contains_key("k"));
        state.trim_row_cache(1_001 + ROW_CACHE_KEEP_MS);
        assert!(state.row_cache.is_empty());
    }
}
