//! Server Status's Server Config... window: caspar-panel-settings'
//! `ServerConfigDialog` editing a server's casparcg.config.
//!
//! The file is read and written through caspar-common's `ServerConfigXml`
//! and checked against `ServerConfigSchema` ([`CommonServerConfig`]); the
//! files and the server process are [`ShellServerHost`], which does what the
//! original does with `QFile`, `QSaveFile` and `ServerProcessControl`.
//!
//! As `ServerConfigDialog::openFor`: one window at a time. Asking again while
//! it is open brings it to the front, whichever server it was asked for.
//!
//! Source: src/Widgets/ServerConfigDialog.cpp (openFor, load, save, restart).

use caspar_common::os_window::OsWindow;
use std::io::Write as _;
use std::sync::{Arc, Mutex};

use caspar_panel_settings::rules::CommonServerConfig;
use caspar_panel_settings::server_config::{Request, ServerConfigDialog, ServerHost};
use caspar_updater::host::Devices;
use caspar_updater::platform;
use caspar_updater::process_control::{self as pc, Processes};
use eframe::egui;

/// The files and the server process, as the original reaches them.
pub struct ShellServerHost {
    processes: Arc<dyn Processes>,
    handle: tokio::runtime::Handle,
    ctx: Option<egui::Context>,
    /// A restart's answer, once `stop_then_start` is done ("" when fine).
    finished: Arc<Mutex<Option<String>>>,
}

impl ShellServerHost {
    /// A host that runs process work on this runtime.
    pub fn new(processes: Arc<dyn Processes>, handle: tokio::runtime::Handle) -> Self {
        ShellServerHost {
            processes,
            handle,
            ctx: None,
            finished: Arc::new(Mutex::new(None)),
        }
    }

    /// The answer of a restart that has finished since the last look.
    pub fn take_finished(&self) -> Option<String> {
        self.finished
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}

/// `QFileDevice::errorString` is the system's text without Rust's
/// " (os error N)".
fn error_text(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.find(" (os error ") {
        Some(at) => text[..at].to_string(),
        None => text,
    }
}

/// `QSaveFile`: the text goes to a file beside the target, which then
/// replaces it, so a failed write leaves the old file as it was.
fn save_file(path: &str, text: &str) -> std::io::Result<()> {
    let target = std::path::Path::new(path);
    let folder = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = folder.join(format!(".{name}.{}.tmp", std::process::id()));
    let written = (|| {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

impl ServerHost for ShellServerHost {
    fn server_executable_for(&self, server_path: &str) -> String {
        pc::server_executable_for(server_path)
    }
    fn folder_of(&self, path: &str) -> String {
        platform::absolute_dir(path)
    }
    fn join(&self, folder: &str, name: &str) -> String {
        platform::file_path(folder, name)
    }
    fn is_file(&self, path: &str) -> bool {
        platform::is_file(path)
    }
    fn read(&self, path: &str) -> Option<String> {
        // QFile::readAll + QString::fromUtf8; a file that will not open
        // reads as empty.
        std::fs::read(path)
            .ok()
            .map(|bytes| qtcompat::utf8::from_utf8(&bytes))
    }
    fn backup_name(&self, folder: &str) -> String {
        let now = chrono::Local::now().naive_local();
        caspar_common::server_releases::config_backup_name_at(now, |name| {
            platform::exists(&platform::file_path(folder, name))
        })
    }
    fn copy(&mut self, from: &str, to: &str) -> bool {
        // QFile::copy never overwrites.
        !platform::exists(to) && std::fs::copy(from, to).is_ok()
    }
    fn write(&mut self, path: &str, text: &str) -> Result<(), String> {
        save_file(path, text).map_err(|e| error_text(&e))
    }
    fn native(&self, path: &str) -> String {
        platform::to_native_separators(path)
    }
    fn process_control_supported(&self) -> bool {
        self.processes.supported()
    }
    fn same_path(&self, a: &str, b: &str) -> bool {
        pc::same_path(a, b)
    }
    fn scanner_path_for(&self, executable: &str) -> String {
        pc::scanner_path_for(executable)
    }
    fn is_running(&self, executable: &str) -> bool {
        !self.processes.running_from(executable).is_empty()
    }
    fn stop_then_start(&mut self, stop: Vec<String>, start: Vec<String>) {
        let processes = self.processes.clone();
        let finished = self.finished.clone();
        let ctx = self.ctx.clone();
        self.handle.spawn(async move {
            let problem = pc::stop_then_start(processes.as_ref(), &stop, &start).await;
            *finished
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(problem);
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
    }
    fn windows(&self) -> bool {
        cfg!(windows)
    }
}

/// What the host does with a picked file or folder; the native dialogs are
/// behind this so tests can answer them. A dialog that is still up answers
/// [`Poll::Pending`](std::task::Poll::Pending) and is asked again on a
/// later frame ([`crate::picker`]).
pub trait Pickers {
    /// `QFileDialog::getOpenFileName`.
    fn open_file(
        &mut self,
        start_folder: &str,
        title: &str,
        filter: &str,
    ) -> std::task::Poll<Option<String>>;
    /// `QFileDialog::getExistingDirectory`.
    fn folder(&mut self, start: &str, title: &str) -> std::task::Poll<Option<String>>;
    /// `QDesktopServices::openUrl(QUrl::fromLocalFile(folder))`.
    fn open_folder(&mut self, folder: &str);
}

/// The native dialogs (rfd) and the system's file browser.
pub struct NativePickers;

/// The (name, extensions) pairs of a Qt filter such as
/// "CasparCG config (*.config);;All files (*)".
pub fn qt_filters(filter: &str) -> Vec<(String, Vec<String>)> {
    filter
        .split(";;")
        .filter_map(|part| {
            let open = part.find('(')?;
            let close = part.rfind(')')?;
            let name = part[..open].trim().to_string();
            let extensions = part[open + 1..close]
                .split_whitespace()
                .map(|p| p.trim_start_matches("*.").to_string())
                .collect();
            Some((name, extensions))
        })
        .collect()
}

impl Pickers for NativePickers {
    fn open_file(
        &mut self,
        start_folder: &str,
        title: &str,
        filter: &str,
    ) -> std::task::Poll<Option<String>> {
        let request = crate::picker::Request {
            filters: qt_filters(filter),
            ..crate::picker::Request::open_file(title).directory(start_folder)
        };
        crate::picker::ask(&request).map(|p| p.map(|p| p.display().to_string()))
    }
    fn folder(&mut self, start: &str, title: &str) -> std::task::Poll<Option<String>> {
        let request = crate::picker::Request::folder(title).directory(start);
        crate::picker::ask(&request).map(|p| p.map(|p| p.display().to_string()))
    }
    fn open_folder(&mut self, folder: &str) {
        platform::open_folder(folder);
    }
}

/// The open window.
pub struct ServerConfigWindow {
    /// The dialog.
    pub dialog: ServerConfigDialog<CommonServerConfig>,
    /// What the dialog reaches on this machine.
    pub host: ShellServerHost,
    /// Set when asked to open while already open: the next frame raises it.
    raise: bool,
    /// A request whose file or folder dialog is up, asked again each frame.
    picking: Option<Box<Request>>,
}

impl ServerConfigWindow {
    /// `ServerConfigDialog(deviceName)`: the server's path and the version
    /// it reported come from the device table.
    pub fn open(server: &str, devices: &dyn Devices, host: ShellServerHost) -> Self {
        let (server_path, version) = devices
            .by_name(server)
            .map(|d| (d.server_path, d.version))
            .unwrap_or_default();
        let dialog =
            ServerConfigDialog::open(&CommonServerConfig, &host, server, &server_path, &version);
        ServerConfigWindow {
            dialog,
            host,
            raise: false,
            picking: None,
        }
    }

    /// `openFor` while one is open: show, raise, activate.
    pub fn raise(&mut self) {
        self.raise = true;
    }

    /// Carries out what the dialog asked for. Returns whether it closed. A
    /// request whose dialog is still up is kept and carried out once it
    /// was answered ([`Self::handle_picking`]).
    pub fn handle(&mut self, request: Request, pickers: &mut dyn Pickers) -> bool {
        let api = CommonServerConfig;
        let asked = request.clone();
        match request {
            Request::None => {}
            Request::Close => return true,
            Request::OpenFile {
                start_folder,
                title,
                filter,
            } => match pickers.open_file(&start_folder, title, filter) {
                std::task::Poll::Pending => self.picking = Some(Box::new(asked)),
                std::task::Poll::Ready(Some(path)) => self.dialog.load(&api, &self.host, &path),
                std::task::Poll::Ready(None) => {}
            },
            Request::ChooseFolder {
                start,
                owner_path,
                title,
            } => {
                // QDir(config folder).filePath(text, or "." when empty).
                let text = if start.is_empty() {
                    "."
                } else {
                    start.as_str()
                };
                let start = if platform::is_absolute(text) {
                    text.to_string()
                } else {
                    platform::file_path(&platform::absolute_dir(&self.dialog.config_path), text)
                };
                match pickers.folder(&start, title) {
                    std::task::Poll::Pending => self.picking = Some(Box::new(asked)),
                    std::task::Poll::Ready(Some(folder)) if !folder.is_empty() => {
                        let folder = platform::from_native_separators(&folder);
                        self.dialog.folder_chosen(&api, &owner_path, &folder);
                    }
                    std::task::Poll::Ready(_) => {}
                }
            }
            Request::OpenFolder(folder) => pickers.open_folder(&folder),
        }
        false
    }

    /// A finished restart: reconnect the device, as the original does once
    /// the server is back, and say how it went.
    pub fn poll(&mut self, devices: &dyn Devices) {
        if let Some(problem) = self.host.take_finished() {
            devices.connect_if_disconnected(&self.dialog.device_name);
            self.dialog.restart_finished(&problem);
        }
    }

    /// Draws the window. Returns whether it closed.
    pub fn ui(&mut self, ctx: &egui::Context, devices: &dyn Devices) -> bool {
        self.host.ctx = Some(ctx.clone());
        self.poll(devices);
        let id = egui::Id::unique("server-config-window");
        if std::mem::take(&mut self.raise) {
            ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
            ctx.send_viewport_cmd_to(
                caspar_common::os_window::viewport_id(id),
                egui::ViewportCommand::Focus,
            );
        }
        let mut open = true;
        let mut request = Request::None;
        let r = OsWindow::new(self.dialog.window_title())
            .id(id)
            .behaviour(&caspar_common::dialog_behaviour::SERVER_CONFIG)
            .keep_on_close(true)
            .esc_rejects(true)
            .show(ctx, |ui| {
                request = self.dialog.ui(ui, &CommonServerConfig, &mut self.host);
            });
        open &= !r.close_requested;
        if !open && request == Request::None {
            // The title bar's close is the dialog's reject.
            request = self.dialog.press_close();
        }
        if request == Request::None {
            if let Some(picking) = self.picking.take() {
                request = *picking;
            }
        }
        self.handle(request, &mut NativePickers)
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "tests may wait for threads, servers and clocks"
)]
mod tests {
    use super::*;
    use caspar_updater::host::DeviceModel;

    struct NoProcesses;
    impl Processes for NoProcesses {
        fn running_from(&self, _: &str) -> Vec<u32> {
            Vec::new()
        }
        fn is_running(&self, _: u32) -> bool {
            false
        }
        fn terminate(&self, _: u32) -> bool {
            false
        }
        fn is_file(&self, path: &str) -> bool {
            platform::is_file(path)
        }
        fn start_detached(&self, _: &str) -> bool {
            true
        }
        fn supported(&self) -> bool {
            false
        }
    }

    struct OneServer(String);
    impl Devices for OneServer {
        fn all(&self) -> Vec<DeviceModel> {
            vec![DeviceModel {
                name: "Studio A".into(),
                address: "127.0.0.1".into(),
                port: 5250,
                version: "2.4.0".into(),
                template_path: String::new(),
                media_path: String::new(),
                server_path: self.0.clone(),
                ..DeviceModel::default()
            }]
        }
        fn set_server_path(&self, _: &str, _: &str) {}
        fn connect_if_disconnected(&self, _: &str) {}
    }

    #[derive(Default)]
    struct Answers {
        file: Option<String>,
        folder: Option<String>,
        asked: Vec<String>,
        /// The dialog is up and not answered yet.
        up: bool,
    }
    impl Pickers for Answers {
        fn open_file(
            &mut self,
            start: &str,
            title: &str,
            filter: &str,
        ) -> std::task::Poll<Option<String>> {
            self.asked.push(format!("file {start} {title} {filter}"));
            if self.up {
                return std::task::Poll::Pending;
            }
            std::task::Poll::Ready(self.file.clone())
        }
        fn folder(&mut self, start: &str, title: &str) -> std::task::Poll<Option<String>> {
            self.asked.push(format!("folder {start} {title}"));
            if self.up {
                return std::task::Poll::Pending;
            }
            std::task::Poll::Ready(self.folder.clone())
        }
        fn open_folder(&mut self, folder: &str) {
            self.asked.push(format!("open {folder}"));
        }
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    fn server_folder() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("casparcg.exe");
        std::fs::write(&exe, b"").unwrap();
        let folder = platform::from_native_separators(&dir.path().display().to_string());
        (dir, folder)
    }

    const CONFIG: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<configuration>\n  <paths>\n    <media-path>media/</media-path>\n  </paths>\n  <channels>\n    <channel>\n      <video-mode>1080i5000</video-mode>\n    </channel>\n  </channels>\n</configuration>\n";

    #[test]
    fn opens_the_config_beside_the_servers_executable() {
        let rt = runtime();
        let (_dir, folder) = server_folder();
        let path = platform::file_path(&folder, "casparcg.config");
        std::fs::write(&path, CONFIG).unwrap();
        let host = ShellServerHost::new(Arc::new(NoProcesses), rt.handle().clone());
        let window = ServerConfigWindow::open("Studio A", &OneServer(folder.clone()), host);
        assert_eq!(window.dialog.config_path, path);
        assert!(window.dialog.document.ok);
        assert!(!window.dialog.dirty);
        assert_eq!(window.dialog.reported_version, "2.4.0");
        assert_eq!(window.dialog.window_title(), "Server Config - Studio A");
        assert_eq!(
            window.dialog.file_label,
            platform::to_native_separators(&path)
        );
    }

    #[test]
    fn a_folder_with_no_config_starts_from_one_that_works_and_save_writes_it() {
        use caspar_panel_settings::server_config::ServerConfigApi;
        let rt = runtime();
        let (_dir, folder) = server_folder();
        let path = platform::file_path(&folder, "casparcg.config");
        let host = ShellServerHost::new(Arc::new(NoProcesses), rt.handle().clone());
        let mut window = ServerConfigWindow::open("Studio A", &OneServer(folder.clone()), host);
        assert!(window.dialog.dirty);
        assert!(window.dialog.file_label.ends_with(" (not there yet)"));
        assert!(window.dialog.save(&CommonServerConfig, &mut window.host));
        let written = std::fs::read_to_string(&path).unwrap();
        assert_eq!(written, CommonServerConfig.write(&window.dialog.document));
        assert_eq!(
            window.dialog.result.0,
            "Saved. The server reads it when it next starts."
        );
        // No backup: there was nothing to keep.
        let entries = std::fs::read_dir(&folder).unwrap().count();
        assert_eq!(entries, 2);
    }

    #[test]
    fn saving_over_a_config_keeps_a_dated_backup() {
        use caspar_panel_settings::server_config::ServerConfigApi;
        let rt = runtime();
        let (_dir, folder) = server_folder();
        let path = platform::file_path(&folder, "casparcg.config");
        std::fs::write(&path, CONFIG).unwrap();
        let host = ShellServerHost::new(Arc::new(NoProcesses), rt.handle().clone());
        let mut window = ServerConfigWindow::open("Studio A", &OneServer(folder.clone()), host);
        let api = CommonServerConfig;
        let root = window.dialog.document.root.clone().unwrap();
        api.set_value(&root, "paths/media-path", "D:/media/", false);
        window.dialog.changed();
        assert!(window.dialog.save(&api, &mut window.host));
        let backup = format!(
            "casparcg.config.{}.bak",
            chrono::Local::now().format("%Y-%m-%d")
        );
        assert_eq!(
            std::fs::read_to_string(platform::file_path(&folder, &backup)).unwrap(),
            CONFIG
        );
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("<media-path>D:/media/</media-path>"));
        assert_eq!(
            window.dialog.result.0,
            format!(
                "Saved; the previous file is {backup}. The server reads it when it next starts."
            )
        );
        // A second save the same day takes the time too.
        window.dialog.changed();
        assert!(window.dialog.save(&api, &mut window.host));
        let backups = std::fs::read_dir(&folder)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".bak")
            })
            .count();
        assert_eq!(backups, 2);
    }

    #[test]
    fn a_failed_write_says_why_and_keeps_the_dialog_dirty() {
        let rt = runtime();
        let mut host = ShellServerHost::new(Arc::new(NoProcesses), rt.handle().clone());
        let missing = "/no/such/folder/casparcg.config";
        let error = host.write(missing, "x").unwrap_err();
        assert!(!error.contains("os error"), "{error}");
        assert!(!error.is_empty());
    }

    #[test]
    fn requests_go_to_the_pickers() {
        let rt = runtime();
        let (_dir, folder) = server_folder();
        let other = platform::file_path(&folder, "other.config");
        std::fs::write(&other, CONFIG).unwrap();
        let host = ShellServerHost::new(Arc::new(NoProcesses), rt.handle().clone());
        let mut window = ServerConfigWindow::open("Studio A", &OneServer(folder.clone()), host);
        let mut answers = Answers {
            file: Some(other.clone()),
            ..Default::default()
        };
        let closed = window.handle(
            Request::OpenFile {
                start_folder: folder.clone(),
                title: "Open casparcg.config",
                filter: "CasparCG config (*.config);;All files (*)",
            },
            &mut answers,
        );
        assert!(!closed);
        assert_eq!(window.dialog.config_path, other);
        assert!(window.dialog.document.ok);

        window.handle(
            Request::ChooseFolder {
                start: String::new(),
                owner_path: "paths/media-path".into(),
                title: "Choose Folder",
            },
            &mut answers,
        );
        window.handle(Request::OpenFolder(folder.clone()), &mut answers);
        assert_eq!(
            answers.asked,
            vec![
                format!(
                    "file {folder} Open casparcg.config CasparCG config (*.config);;All files (*)"
                ),
                format!("folder {} Choose Folder", platform::file_path(&folder, ".")),
                format!("open {folder}"),
            ]
        );
        assert!(window.handle(Request::Close, &mut answers));
    }

    #[test]
    fn a_file_dialog_that_is_up_is_asked_again_until_answered() {
        let rt = runtime();
        let (_dir, folder) = server_folder();
        let other = platform::file_path(&folder, "other.config");
        std::fs::write(&other, CONFIG).unwrap();
        let host = ShellServerHost::new(Arc::new(NoProcesses), rt.handle().clone());
        let mut window = ServerConfigWindow::open("Studio A", &OneServer(folder.clone()), host);
        let mut answers = Answers {
            file: Some(other.clone()),
            up: true,
            ..Default::default()
        };
        let open = Request::OpenFile {
            start_folder: folder.clone(),
            title: "Open casparcg.config",
            filter: "CasparCG config (*.config);;All files (*)",
        };
        assert!(!window.handle(open.clone(), &mut answers));
        assert_ne!(window.dialog.config_path, other);
        let kept = window.picking.take().expect("kept while the dialog is up");
        assert_eq!(*kept, open);
        answers.up = false;
        window.handle(*kept, &mut answers);
        assert_eq!(window.dialog.config_path, other);
        assert!(window.picking.is_none());
    }

    // difference: ui/file-folder-pickers-platform-s
    #[test]
    fn qt_filters_become_name_and_extensions() {
        assert_eq!(
            qt_filters("CasparCG config (*.config);;All files (*)"),
            vec![
                ("CasparCG config".to_string(), vec!["config".to_string()]),
                ("All files".to_string(), vec!["*".to_string()]),
            ]
        );
    }

    #[test]
    fn a_restart_answer_reaches_the_dialog() {
        let rt = runtime();
        let (_dir, folder) = server_folder();
        let mut host = ShellServerHost::new(Arc::new(NoProcesses), rt.handle().clone());
        host.stop_then_start(Vec::new(), Vec::new());
        rt.block_on(async {
            for _ in 0..100 {
                if host
                    .finished
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .is_some()
                {
                    break;
                }
                tokio::task::yield_now().await;
            }
        });
        let mut window = ServerConfigWindow::open("Studio A", &OneServer(folder), host);
        window.dialog.busy = true;
        window.poll(&OneServer(String::new()));
        assert!(!window.dialog.busy);
        assert!(window
            .dialog
            .result
            .0
            .starts_with("Saved, and the server started"));
    }
}
