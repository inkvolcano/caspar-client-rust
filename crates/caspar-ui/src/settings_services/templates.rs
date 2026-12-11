//! Settings > Templates: Accept Template Pushes and Push From This Client.
//!
//! The dialog's `TemplateInstaller` calls (`template_push_enabled`,
//! `template_push_token`, `templates_root`) read the database the way
//! caspar-ops' `template_installer` does, and the `RepoPublisher` calls
//! (`repo_is_master`, `repo_push_token`, `repo_prepare`, `repo_push`) drive
//! caspar-updater's real [`RepoPublisher`] against the GitHub source that
//! caspar-sheets' relay settings describe.
//!
//! The original's publisher answers through Qt signals (`progress`,
//! `planned`, `pushed`); here it runs on the core's runtime and its answers
//! are queued as [`ServiceEvent`]s for [`TemplateServices::poll`].

use std::sync::{Arc, Mutex};

use caspar_db::Database;
use caspar_ops::host::ConfigStore;
use caspar_ops::template_installer;
use caspar_panel_settings::host::ServiceEvent;
use caspar_sheets::relay;
use caspar_updater::host::{Settings, TemplateSource};
use caspar_updater::http::{Http, ReqwestHttp};
use caspar_updater::repo_publisher::{self, Planned, Pushed, RepoPublisher};

use crate::host::help::DbSettings;

/// caspar-ops reads its settings through `ConfigStore`.
struct DbConfig<'a>(&'a Database);

impl ConfigStore for DbConfig<'_> {
    fn get(&self, name: &str) -> String {
        self.0.get_configuration_by_name(name).value
    }
    fn set(&mut self, name: &str, value: &str) {
        self.0
            .update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
    }
}

/// `TemplateInstaller::templatesRoot()`: the configured path, or the template
/// path of the first server that has one.
fn templates_root_of(database: &Database) -> String {
    template_installer::templates_root(&DbConfig(database), &database.get_devices())
}

/// The template source as `RelayClient` describes it, read from the database
/// on every call so the publisher acts on what Settings saved last.
pub struct DbTemplateSource(pub Arc<Database>);

impl TemplateSource for DbTemplateSource {
    fn is_github(&self) -> bool {
        relay::is_github(self.0.as_ref())
    }
    fn github_branch(&self) -> String {
        relay::github_branch(self.0.as_ref())
    }
    fn github_api(&self) -> String {
        relay::github_api(self.0.as_ref())
    }
    fn github_owner_repo(&self) -> String {
        relay::github_owner_repo(self.0.as_ref())
    }
    fn pack_filter(&self) -> Vec<String> {
        relay::pack_filter(self.0.as_ref())
    }
    fn templates_root(&self) -> String {
        templates_root_of(&self.0)
    }
}

/// Where the publisher's work runs.
enum Runner {
    Runtime(tokio::runtime::Handle),
    /// No core runtime (tests, a client without servers): a thread with its
    /// own runtime per press.
    Thread,
}

impl Runner {
    #[allow(
        clippy::disallowed_methods,
        reason = "block_on runs on the thread spawned just above, not the UI thread"
    )]
    fn run(&self, work: impl std::future::Future<Output = ()> + Send + 'static) {
        match self {
            Runner::Runtime(handle) => {
                handle.spawn(work);
            }
            Runner::Thread => {
                std::thread::spawn(move || {
                    if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        runtime.block_on(work);
                    }
                });
            }
        }
    }
}

/// The Templates tab's services on the real crates.
pub struct TemplateServices {
    database: Arc<Database>,
    settings: Arc<dyn Settings>,
    publisher: Arc<tokio::sync::Mutex<RepoPublisher>>,
    events: Arc<Mutex<Vec<ServiceEvent>>>,
    runner: Runner,
}

impl TemplateServices {
    /// Over the client's database, sending to GitHub with reqwest.
    pub fn new(database: Arc<Database>, runtime: Option<tokio::runtime::Handle>) -> Self {
        Self::with_http(database, runtime, Arc::new(ReqwestHttp::new()))
    }

    /// Without a client (tests): an empty database held in memory and no
    /// runtime, so template push reads as off and nothing is published.
    ///
    /// The window makes one before its client is wired in, so this one says
    /// nothing in the log: the original's log has one "Using SQLite ..."
    /// line, for the client's own database.
    pub fn detached() -> Self {
        // SQLite's own name for a database held in memory.
        let database = Database::open(":memory:").expect("an in-memory database opens");
        database
            .initialize()
            .expect("an in-memory database initializes");
        Self::new(Arc::new(database), None)
    }

    /// With another HTTP client (a mock GitHub in tests).
    pub fn with_http(
        database: Arc<Database>,
        runtime: Option<tokio::runtime::Handle>,
        http: Arc<dyn Http>,
    ) -> Self {
        let settings: Arc<dyn Settings> = Arc::new(DbSettings(database.clone()));
        let events: Arc<Mutex<Vec<ServiceEvent>>> = Arc::default();
        let progress = events.clone();
        let publisher = RepoPublisher::new(
            settings.clone(),
            Arc::new(DbTemplateSource(database.clone())),
            http,
            move |line| {
                progress
                    .lock()
                    .unwrap()
                    .push(ServiceEvent::PublishProgress(line.to_string()));
            },
        );
        Self {
            database,
            settings,
            publisher: Arc::new(tokio::sync::Mutex::new(publisher)),
            events,
            runner: runtime.map_or(Runner::Thread, Runner::Runtime),
        }
    }

    /// What the publisher said since the last call, in order.
    pub fn poll(&self) -> Vec<ServiceEvent> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    fn queue(&self, event: ServiceEvent) {
        self.events.lock().unwrap().push(event);
    }

    /// `TemplateInstaller::isEnabled()`: Accept Template Pushes is ticked.
    pub fn template_push_enabled(&self) -> bool {
        template_installer::is_enabled(&DbConfig(&self.database))
    }

    /// `TemplateInstaller::token()`, trimmed.
    pub fn template_push_token(&self) -> String {
        template_installer::token(&DbConfig(&self.database))
    }

    /// `TemplateInstaller::templatesRoot()`.
    pub fn templates_root(&self) -> String {
        templates_root_of(&self.database)
    }

    /// `RepoPublisher::isMaster()`.
    pub fn repo_is_master(&self) -> bool {
        repo_publisher::is_master(self.settings.as_ref())
    }

    /// `RepoPublisher`'s write token, trimmed.
    pub fn repo_push_token(&self) -> String {
        repo_publisher::push_token(self.settings.as_ref())
    }

    /// Push my changes...: read the repository and say what would go.
    pub fn repo_prepare(&mut self) {
        let Ok(mut publisher) = self.publisher.clone().try_lock_owned() else {
            // The publisher is mid-step: what its own guard answers.
            return self.queue(planned_event(Planned {
                files: Vec::new(),
                problem: "a push is already in progress".into(),
            }));
        };
        let events = self.events.clone();
        self.runner.run(async move {
            let planned = publisher.prepare().await;
            events.lock().unwrap().push(planned_event(planned));
        });
    }

    /// The commit message was given: send what prepare listed.
    pub fn repo_push(&mut self, message: &str) {
        let Ok(mut publisher) = self.publisher.clone().try_lock_owned() else {
            return self.queue(pushed_event(Pushed {
                ok: false,
                summary: "a push is already in progress".into(),
            }));
        };
        let events = self.events.clone();
        let message = message.to_string();
        self.runner.run(async move {
            let pushed = publisher.push(&message).await;
            events.lock().unwrap().push(pushed_event(pushed));
        });
    }
}

fn planned_event(planned: Planned) -> ServiceEvent {
    ServiceEvent::PublishPlanned {
        files: planned.files,
        problem: planned.problem,
    }
}

fn pushed_event(pushed: Pushed) -> ServiceEvent {
    ServiceEvent::Pushed {
        ok: pushed.ok,
        summary: pushed.summary,
    }
}
