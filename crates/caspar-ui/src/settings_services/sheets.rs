//! Settings > Sheets, the Live Run Sheet check and the web server address on
//! `caspar-sheets`: the sheet cache the client hosts (`SheetCacheServer`),
//! the sheet projects (`SheetsProjectRegistry`) and the live run sheet
//! (`LiveRunSheet`).
//!
//! | `SettingsServices` call | Original | Here |
//! |---|---|---|
//! | `sheet_cache_port` | `SheetCacheServer::configuredPort` | [`cache_server::configured_port`] |
//! | `sheet_cache_directory` | `SheetCacheServer::cacheDirectory` | [`cache_server::cache_directory`] |
//! | `cached_sheet_count` | `SheetCacheServer::cachedSheetCount` | [`cache_server::cached_sheet_count`] |
//! | `clear_sheet_cache` | `SheetCacheServer::clearCache` | [`cache_server::clear_cache`] |
//! | `start_web_server` | `SheetCacheServer::start` | [`SheetsServices::start_web_server`] |
//! | `restart_web_server` | `SheetCacheServer::stop` + `start` | [`SheetsServices::restart_web_server`] |
//! | `discover_sheet_projects` | `SheetsProjectRegistry::discover` + `projects` | [`SheetsServices::discover_projects`] |
//! | `read_local_flag` / `write_local_flag` | `SheetsProjectRegistry::readLocalFlag` / `writeLocalFlag` | [`project::read_local_flag`], [`SheetsProjectRegistry::write_local_flag`] |
//! | `read_api_key` / `write_api_key` | `SheetsProjectRegistry::readApiKey` / `writeApiKey` | [`project::read_api_key`], [`SheetsProjectRegistry::write_api_key`] |
//! | `live_run_sheet_enabled` / `set_live_run_sheet` | `LiveRunSheet::isEnabled` / `setEnabled` | [`live_run_sheet::is_enabled`] / [`live_run_sheet::set_enabled`] |
//!
//! The original's server, registry and resolver are singletons, so what
//! Settings writes (an API key, a project's `local` flag) is what the Sheets
//! panel and the template data resolver read next. Here one
//! [`SheetsServices`] is made by [`crate::services::Services`] and shared:
//! the Settings dialog and the Sheets panel ([`crate::host::sheets`]) hold
//! clones of the same registry, resolver and server.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use caspar_panel_settings::deps::SheetsProject;
use caspar_sheets::cache_server::{self, CacheContext, RunSheetPages, SheetCacheServer};
use caspar_sheets::live_run_sheet::{self, LiveRunSheet};
use caspar_sheets::project::{self, SheetsProjectRegistry};
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::{InstallerPacks, MemorySettings, Settings};

/// How often a (re)start tries the port again while the stopped listener is
/// still being dropped.
const BIND_ATTEMPTS: u32 = 20;
const BIND_RETRY: Duration = Duration::from_millis(50);

/// The sheets side of the client, shared by Settings and the Sheets panel.
#[derive(Clone)]
pub struct SheetsServices {
    /// The client's settings (the database), or settings in memory.
    pub settings: Arc<dyn Settings>,
    /// `SheetsProjectRegistry::instance()`.
    pub registry: Arc<RwLock<SheetsProjectRegistry>>,
    /// `SheetDataResolver::instance()`, over [`Self::registry`].
    pub resolver: SheetDataResolver,
    /// `SheetCacheServer::instance()`.
    pub server: Arc<SheetCacheServer>,
    /// `LiveRunSheet::instance()`: served at `/runsheet` while the setting
    /// is on. The rundowns reach it through [`LiveRunSheet::set_view`].
    pub run_sheet: Arc<LiveRunSheet>,
    runtime: Option<tokio::runtime::Handle>,
}

impl SheetsServices {
    /// The services over `settings`. With a runtime the resolver's timers
    /// start now and the server can listen; without one (examples, tests)
    /// nothing is fetched or served.
    pub fn new(settings: Arc<dyn Settings>, runtime: Option<tokio::runtime::Handle>) -> Self {
        let registry = Arc::new(RwLock::new(SheetsProjectRegistry::new()));
        let resolver = SheetDataResolver::new(settings.clone(), registry.clone());
        if let Some(runtime) = &runtime {
            let _entered = runtime.enter();
            resolver.start();
        }
        Self {
            run_sheet: Arc::new(LiveRunSheet::new(settings.clone())),
            settings,
            registry,
            resolver,
            server: Arc::new(SheetCacheServer::new()),
            runtime,
        }
    }

    /// Settings in memory and no runtime.
    pub fn in_memory() -> Self {
        Self::new(Arc::new(MemorySettings::new()), None)
    }

    /// What the server answers from.
    pub fn context(&self) -> CacheContext {
        CacheContext {
            settings: self.settings.clone(),
            resolver: self.resolver.clone(),
            packs: Arc::new(InstallerPacks::new(self.settings.clone())),
            run_sheet: Some(self.run_sheet.clone() as Arc<dyn RunSheetPages>),
        }
    }

    /// `SheetCacheServer::start`: listens when the cache, template push or
    /// the live run sheet is switched on. Does nothing when it already runs
    /// or there is no runtime.
    pub fn start_web_server(&self) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let ctx = self.context();
        let server = self.server.clone();
        runtime.spawn(async move {
            let mut attempt = 0;
            loop {
                match server.start(ctx.clone()).await {
                    Ok(()) => return,
                    // A restart's old listener goes when its aborted task is
                    // dropped, which can be a moment after stop().
                    Err(e)
                        if e.kind() == std::io::ErrorKind::AddrInUse && attempt < BIND_ATTEMPTS =>
                    {
                        attempt += 1;
                        tokio::time::sleep(BIND_RETRY).await;
                    }
                    Err(e) => {
                        log::warn!("The sheet cache server could not start: {e}");
                        return;
                    }
                }
            }
        });
    }

    /// Stops the server and starts it again on what the settings say now:
    /// another port or address, or not at all when everything riding on it
    /// was switched off.
    pub fn restart_web_server(&self) {
        self.server.stop();
        self.start_web_server();
    }

    /// The runtime the resolver and server run on, if any.
    pub fn runtime(&self) -> Option<tokio::runtime::Handle> {
        self.runtime.clone()
    }

    /// The port the server listens on, 0 when it does not run.
    pub fn listening_port(&self) -> u16 {
        self.server.listening_port()
    }

    /// Settings > Sheets > Port: SheetsHostCachePort, 3000 when unset.
    pub fn sheet_cache_port(&self) -> i32 {
        i32::from(cache_server::configured_port(&*self.settings))
    }

    /// Where the cached sheets are kept.
    pub fn sheet_cache_directory(&self) -> String {
        cache_server::cache_directory(&*self.settings)
    }

    /// (count, bytes)
    pub fn cached_sheet_count(&self) -> (i32, i64) {
        let (count, bytes) = cache_server::cached_sheet_count(&*self.settings);
        (
            i32::try_from(count).unwrap_or(i32::MAX),
            i64::try_from(bytes).unwrap_or(i64::MAX),
        )
    }

    /// Files removed, or why some would not go.
    pub fn clear_sheet_cache(&self) -> Result<i32, String> {
        cache_server::clear_cache(&*self.settings).map(|n| i32::try_from(n).unwrap_or(i32::MAX))
    }

    /// Rescans the servers' template folders; the Sheets panel sees the
    /// same projects.
    pub fn discover_projects(&self) -> Vec<SheetsProject> {
        let mut registry = self.registry.write().unwrap();
        registry.discover(&*self.settings);
        registry
            .projects()
            .iter()
            .map(|p| SheetsProject {
                name: p.name.clone(),
                folder: p.folder.clone(),
            })
            .collect()
    }

    /// (local, found)
    /// The project's `local` flag.
    pub fn read_local_flag(&self, folder: &str) -> (bool, bool) {
        project::read_local_flag(folder)
    }

    /// Rewrites the project's `local = true/false` in its project.js.
    pub fn write_local_flag(&self, folder: &str, local: bool) -> Result<(), String> {
        self.registry
            .write()
            .unwrap()
            .write_local_flag(folder, local)
    }

    /// The API key in the project's project.js, or empty.
    pub fn read_api_key(&self, folder: &str) -> String {
        project::read_api_key(folder)
    }

    /// Rewrites the API key in the project's project.js.
    pub fn write_api_key(&self, folder: &str, key: &str) -> Result<(), String> {
        self.registry.write().unwrap().write_api_key(folder, key)
    }

    /// Settings > General > Live Run Sheet.
    pub fn live_run_sheet_enabled(&self) -> bool {
        live_run_sheet::is_enabled(&*self.settings)
    }

    /// Switches the live run sheet on or off (the server starts separately).
    pub fn set_live_run_sheet(&self, on: bool) {
        live_run_sheet::set_enabled(&*self.settings, on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_sheets::settings::Device;

    fn memory(values: &[(&str, &str)]) -> Arc<MemorySettings> {
        let settings = MemorySettings::new();
        for (k, v) in values {
            settings.set(k, v);
        }
        Arc::new(settings)
    }

    #[test]
    fn cache_folder_count_and_clear_act_on_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_string_lossy().into_owned();
        let sheets = SheetsServices::new(
            memory(&[
                ("SheetsCacheDirectory", &folder),
                ("SheetsHostCachePort", "3123"),
            ]),
            None,
        );
        assert_eq!(sheets.sheet_cache_directory(), folder);
        assert_eq!(sheets.sheet_cache_port(), 3123);
        assert_eq!(sheets.cached_sheet_count(), (0, 0));

        std::fs::write(dir.path().join("abc_0.json"), b"[1,2]").unwrap();
        std::fs::write(dir.path().join("abc_1.json"), b"[]").unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"keep").unwrap();
        assert_eq!(sheets.cached_sheet_count(), (2, 7));
        assert_eq!(sheets.clear_sheet_cache(), Ok(2));
        assert_eq!(sheets.cached_sheet_count(), (0, 0));
        assert!(dir.path().join("notes.txt").exists());
    }

    #[test]
    fn the_port_falls_back_to_3000() {
        let sheets = SheetsServices::new(memory(&[("SheetsHostCachePort", "0")]), None);
        assert_eq!(sheets.sheet_cache_port(), 3000);
    }

    #[test]
    fn live_run_sheet_is_the_setting() {
        let settings = memory(&[]);
        let sheets = SheetsServices::new(settings.clone(), None);
        assert!(!sheets.live_run_sheet_enabled());
        sheets.set_live_run_sheet(true);
        assert_eq!(settings.get("LiveRunSheet"), "true");
        assert!(sheets.live_run_sheet_enabled());
        assert!(sheets.run_sheet.is_enabled());
        sheets.set_live_run_sheet(false);
        assert_eq!(settings.get("LiveRunSheet"), "false");
    }

    const PROJECT_JS: &str =
        "var spreadsheetId = \"SHEET1\";\nvar apiKey = \"OLDKEY\";\nvar local = false;\n";

    #[test]
    fn projects_keys_and_flags_are_shared_with_the_panel() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("SEVILLE");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(project.join("project.js"), PROJECT_JS).unwrap();
        let settings = memory(&[]);
        settings.set_devices(vec![Device {
            name: "Main".into(),
            template_path: dir.path().to_string_lossy().into_owned(),
        }]);
        let sheets = SheetsServices::new(settings, None);

        let found = sheets.discover_projects();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "SEVILLE");
        let folder = found[0].folder.clone();
        assert_eq!(sheets.read_api_key(&folder), "OLDKEY");
        assert_eq!(sheets.read_local_flag(&folder), (false, true));

        sheets.write_api_key(&folder, "NEWKEY").unwrap();
        sheets.write_local_flag(&folder, true).unwrap();
        let text = std::fs::read_to_string(project.join("project.js")).unwrap();
        assert_eq!(
            text,
            "var spreadsheetId = \"SHEET1\";\nvar apiKey = \"NEWKEY\";\nvar local = true;\n"
        );
        assert_eq!(sheets.read_api_key(&folder), "NEWKEY");
        assert_eq!(sheets.read_local_flag(&folder), (true, true));

        // The resolver (and so the panel) reads the same registry.
        let registry = sheets.resolver.registry();
        let seen = registry.read().unwrap().project_by_name("SEVILLE");
        assert_eq!(seen.api_key, "NEWKEY");
        assert!(seen.uses_local_cache);

        assert!(sheets.write_api_key("/no/such/folder", "K").is_err());
    }

    #[test]
    fn without_a_runtime_the_server_never_listens() {
        let sheets = SheetsServices::new(memory(&[("SheetsHostCache", "true")]), None);
        sheets.start_web_server();
        sheets.restart_web_server();
        assert_eq!(sheets.listening_port(), 0);
    }
}
