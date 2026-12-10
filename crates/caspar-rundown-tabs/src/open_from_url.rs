//! Open Rundown from repository, joined to the tabs.
//!
//! The dialog and the download are `caspar_panel_rundown::open_from_url`.
//! This is the glue `RundownWidget::openRundownFromUrl` and
//! `RundownTreeWidget::openRundownFromUrl` have around them: the dialog is
//! given the `RundownRepository` setting, and each [`Out::OpenUrl`] becomes a
//! download that ends in [`Workspace::finish_open_from_url`] for its tab.
//!
//! The repository device (`RepositoryDevice`, which pushes story changes) is
//! not started here: connect it for
//! `caspar_panel_rundown::open_from_url::repository_host(url)` and subscribe
//! with `subscription(url)` when an [`Out::OpenUrl`] comes out.
//!
//! [`Out::OpenUrl`]: crate::Out::OpenUrl

use std::sync::Arc;

use caspar_db::Database;
use caspar_panel_rundown::open_from_url::{
    download_rundown, rundown_hash, OpenRundownFromUrlDialog, RemoteRundown,
};
use caspar_rundown::RundownCommand;
use caspar_web::client::Client;
use tokio::sync::oneshot;

use crate::tab::TabId;
use crate::workspace::Workspace;

/// The setting the dialog lists rundowns from.
pub const REPOSITORY_SETTING: &str = "RundownRepository";

/// `DatabaseManager::getConfigurationByName("RundownRepository").getValue()`.
pub fn repository_url(database: &Database) -> String {
    database.get_configuration_by_name(REPOSITORY_SETTING).value
}

/// The dialog for an [`Out::ShowOpenFromUrlDialog`](crate::Out), already
/// fetching the listing. When it is accepted, pass its `path()` to
/// [`Workspace::open_from_url_accepted`].
pub fn open_dialog(
    database: &Database,
    runtime: &tokio::runtime::Handle,
) -> OpenRundownFromUrlDialog {
    OpenRundownFromUrlDialog::open(repository_url(database), runtime)
}

/// The rundown downloads under way, one per tab that asked.
pub struct Downloads {
    client: Arc<Client>,
    pending: Vec<(TabId, oneshot::Receiver<RemoteRundown>)>,
}

impl Default for Downloads {
    fn default() -> Self {
        Self::new()
    }
}

impl Downloads {
    /// No downloads pending, with an HTTP client of its own.
    pub fn new() -> Self {
        Self::with_client(Arc::new(Client::new()))
    }

    /// No downloads pending, fetching with `client` (a test server's, or
    /// the window's shared one).
    pub fn with_client(client: Arc<Client>) -> Self {
        Downloads {
            client,
            pending: Vec::new(),
        }
    }

    /// Answers an [`Out::OpenUrl`](crate::Out): the GET for `url`, on
    /// `runtime`.
    pub fn start(&mut self, runtime: &tokio::runtime::Handle, tab: TabId, url: &str) {
        let (tx, rx) = oneshot::channel();
        let client = Arc::clone(&self.client);
        let url = url.to_string();
        runtime.spawn(async move {
            let _ = tx.send(download_rundown(&client, &url).await);
        });
        self.pending.push((tab, rx));
    }

    /// Whether any download is still under way.
    pub fn is_idle(&self) -> bool {
        self.pending.is_empty()
    }

    /// Hands every finished download to its tab
    /// ([`Workspace::finish_open_from_url`]) and returns them, for the
    /// change hash the file layer keeps. Call it once per frame.
    pub fn poll<C: RundownCommand>(
        &mut self,
        workspace: &mut Workspace<C>,
    ) -> Vec<(TabId, RemoteRundown)> {
        let mut finished = Vec::new();
        let mut waiting = Vec::new();
        for (tab, mut rx) in std::mem::take(&mut self.pending) {
            match rx.try_recv() {
                Ok(remote) => finished.push((tab, remote)),
                Err(oneshot::error::TryRecvError::Empty) => waiting.push((tab, rx)),
                // The task died without a reply: Qt would have finished with
                // an error and an empty body.
                Err(oneshot::error::TryRecvError::Closed) => finished.push((
                    tab,
                    RemoteRundown {
                        data: String::new(),
                        hex_hash: rundown_hash(""),
                    },
                )),
            }
        }
        self.pending = waiting;
        for (tab, remote) in &finished {
            workspace.finish_open_from_url(*tab, &remote.data);
        }
        finished
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{fired, label, labels, workspace};
    use crate::workspace::{Out, PaneId};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Serves `body` to every GET, whatever the path.
    async fn serve(body: &'static str) -> std::net::SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut chunk = [0u8; 1024];
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        match socket.read(&mut chunk).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => request.extend_from_slice(&chunk[..n]),
                        }
                    }
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(reply.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        addr
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_repository_rundown_is_downloaded_into_its_tab() {
        let addr = serve("items\nMOVIE first\nMOVIE second\n").await;
        let url = format!("http://{addr}/profile/evening");

        let (mut w, _) = workspace();
        let mut downloads = Downloads::new();
        let runtime = tokio::runtime::Handle::current();

        // The dialog was accepted with this row's URL.
        w.open_from_url_accepted(&url);
        let mut asked = Vec::new();
        for out in w.take_out() {
            if let Out::OpenUrl { tab, url } = out {
                downloads.start(&runtime, tab, &url);
                asked.push(tab);
            }
        }
        let tab = w.pane_tabs(PaneId::Primary)[1];
        assert_eq!(asked, [tab]);
        assert_eq!(w.tab(tab).unwrap().text(), "evening");
        assert!(!downloads.is_idle());

        let mut finished = Vec::new();
        for _ in 0..500 {
            finished = downloads.poll(&mut w);
            if !finished.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(downloads.is_idle());
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].0, tab);
        assert_eq!(finished[0].1.data, "items\nMOVIE first\nMOVIE second\n");
        // md5 of the text, as the original keeps it to notice changes.
        assert_eq!(finished[0].1.hex_hash, rundown_hash(&finished[0].1.data));

        let entry = w.tab(tab).unwrap();
        assert!(entry.is_repository_rundown());
        assert_eq!(labels(&w, tab), ["first", "second"]);
        assert_eq!(label(&w, tab, entry.rundown.current()), "first");
        let out = w.take_out();
        let names = fired(&out);
        assert_eq!(
            names[names.len() - 4..],
            ["saveMenu", "saveAsMenu", "reloadRundownMenu", "statusbar"]
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_download_that_fails_ends_like_an_empty_reply() {
        // Nothing listens here.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);

        let (mut w, _) = workspace();
        let mut downloads = Downloads::new();
        let url = format!("http://{addr}/p/r");
        w.open_from_url_accepted(&url);
        let tab = w.pane_tabs(PaneId::Primary)[1];
        downloads.start(&tokio::runtime::Handle::current(), tab, &url);
        w.take_out();

        let mut finished = Vec::new();
        for _ in 0..500 {
            finished = downloads.poll(&mut w);
            if !finished.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].1.data, "");
        // The tab stays, empty, marked as a repository rundown, and the
        // menus are put back as after any download.
        let entry = w.tab(tab).unwrap();
        assert!(entry.is_empty() && entry.is_repository_rundown());
        assert!(w.menu().reload_rundown_enabled);
    }

    #[test]
    fn the_dialog_lists_the_rundown_repository_setting() {
        let dir = tempfile::tempdir().unwrap();
        let database = Database::open(dir.path().join("Database.s3db")).unwrap();
        database.initialize().unwrap();
        // Whatever the setting holds (empty on a new database) is what the
        // dialog asks for.
        let url = repository_url(&database);
        assert_eq!(
            url,
            database
                .get_configuration_by_name("RundownRepository")
                .value
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let dialog = open_dialog(&database, runtime.handle());
        assert_eq!(dialog.repository_url(), url);
    }
}
