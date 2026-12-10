//! The three dialogs in a window, over a scripted GitHub and nightly site, so
//! they can be looked at without a network:
//!
//!     cargo run -p caspar-updater --features ui --example updater

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use caspar_updater::bug_report::BugReportEnv;
use caspar_updater::client_update::{ClientUpdater, UpdaterEnv};
use caspar_updater::host::{ClientFacts, DeviceModel, Devices, Settings};
use caspar_updater::http::scripted::ScriptedHttp;
use caspar_updater::process_control::System;
use caspar_updater::server_download::ServerDownload;
use caspar_updater::ui::{Action, BugReportDialog, ServerDownloadDialog, UpdateDialog};
use sha2::Digest;

#[derive(Default)]
struct MapSettings(Mutex<HashMap<String, String>>);
impl Settings for MapSettings {
    fn get(&self, name: &str) -> String {
        self.0
            .lock()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }
    fn set(&self, name: &str, value: &str) {
        self.0.lock().unwrap().insert(name.into(), value.into());
    }
}

struct Mock {
    server_path: Mutex<String>,
}
impl Devices for Mock {
    fn all(&self) -> Vec<DeviceModel> {
        vec![DeviceModel {
            name: "Studio A".into(),
            address: "127.0.0.1".into(),
            port: 5250,
            version: "2.4.3 7a5e4e2 Stable".into(),
            server_path: self.server_path.lock().unwrap().clone(),
            ..DeviceModel::default()
        }]
    }
    fn set_server_path(&self, _: &str, path: &str) {
        *self.server_path.lock().unwrap() = path.into();
    }
    fn connect_if_disconnected(&self, _: &str) {}
}
impl ClientFacts for Mock {
    fn preview_legacy(&self) -> bool {
        false
    }
    fn preview_stills_from_file(&self) -> bool {
        true
    }
    fn preview_movies(&self) -> bool {
        true
    }
    fn preview_templates(&self) -> bool {
        true
    }
    fn preview_audio_meters(&self) -> bool {
        true
    }
    fn preview_autoplay(&self) -> bool {
        false
    }
    fn ograf_enabled(&self) -> bool {
        false
    }
    fn relay_enabled(&self) -> bool {
        false
    }
    fn relay_url(&self) -> String {
        String::new()
    }
    fn relay_source_label(&self) -> String {
        String::new()
    }
    fn relay_pack_filter(&self) -> Vec<String> {
        Vec::new()
    }
    fn relay_last_summary(&self) -> String {
        "never".into()
    }
    fn template_push_enabled(&self) -> bool {
        false
    }
    fn is_master(&self) -> bool {
        false
    }
    fn toolkit_version(&self) -> String {
        "egui 0.38".into()
    }
}

fn scripted() -> ScriptedHttp {
    let http = ScriptedHttp::new();
    let package = b"PK\x03\x04 a pretend client build".to_vec();
    let sums = format!(
        "{}  casparcg-client-v2.3.1-210-windows.zip\n",
        hex::encode(sha2::Sha256::digest(&package))
    );
    let release = |tag: &str, notes: &str| {
        format!(
            r#"{{"tag_name":"{tag}","body":{},"assets":[{{"name":"casparcg-client-{tag}-windows.zip","url":"https://api.github.com/a/{tag}"}},{{"name":"SHA256SUMS.txt","url":"https://api.github.com/s/{tag}"}}]}}"#,
            serde_json::to_string(notes).unwrap()
        )
    };
    http.route(
        "GET",
        "https://api.github.com/repos/inkvolcano/casparcg-builds/releases",
        200,
        format!(
            "[{},{},{}]",
            release("v2.3.1-210", "## What's new\n\n- Server downloads verify their checksum\n- Faster rundown loading"),
            release("v2.3.1-209", "## What's new\n\n- Bug reports include crash dumps"),
            release("v2.3.1-208", "The build running here")
        ),
    );
    http.route("GET", "https://api.github.com/s/v2.3.1-210", 200, sums);
    http.route("GET", "https://api.github.com/a/v2.3.1-210", 200, package);
    http.route(
        "GET",
        "https://api.github.com/repos/CasparCG/server/releases",
        200,
        r#"[{"tag_name":"v2.5.1-stable","name":"CasparCG Server 2.5.1","published_at":"2025-09-01T10:00:00Z","body":"Fixes and improvements.","assets":[{"name":"casparcg-server-v2.5.1-windows.zip","size":312345678,"browser_download_url":"https://example.invalid/2.5.1.zip"}]}]"#,
    );
    http.route(
        "GET",
        "https://casparcg.com/builds/CasparCG%20Server/master/",
        200,
        r#"<a href="casparcg-server-fe19ac0d1-windows.zip">x</a>   2026-10-15 03:12  296M"#,
    );
    http.route(
        "GET",
        "https://casparcg.com/builds/CasparCG%20Server/",
        200,
        r#"<a href="master/">master/</a>"#,
    );
    http
}

struct App {
    _runtime: tokio::runtime::Runtime,
    _dir: tempfile::TempDir,
    tab: usize,
    update: UpdateDialog,
    server: ServerDownloadDialog,
    bug: Option<BugReportDialog>,
    mock: Arc<Mock>,
    dir: std::path::PathBuf,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, 0, UpdateDialog::title());
                ui.selectable_value(&mut self.tab, 1, self.server.title());
                ui.selectable_value(&mut self.tab, 2, "Collect a Bug Report");
            });
            ui.separator();
            let action = match self.tab {
                0 => self.update.ui(ui),
                1 => self.server.ui(ui),
                _ => {
                    let ctx = ui.ctx().clone();
                    let dir = self.dir.clone();
                    let mock = self.mock.clone();
                    self.bug
                        .get_or_insert_with(|| {
                            BugReportDialog::start(
                                BugReportEnv {
                                    data_folder: dir.join("data").to_string_lossy().into(),
                                    desktop: dir.join("Desktop").to_string_lossy().into(),
                                    database: dir
                                        .join("data/Database.s3db")
                                        .to_string_lossy()
                                        .into(),
                                    now: chrono::Local::now().naive_local(),
                                },
                                "CasparCG Client 2.3.1 build 208".into(),
                                mock.clone(),
                                mock,
                                &ctx,
                            )
                        })
                        .ui(ui)
                }
            };
            if action == Action::Close && self.tab == 2 {
                self.bug = None;
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let http = Arc::new(scripted());
    let settings = Arc::new(MapSettings::default());
    let server_folder = dir.path().join("CasparCG Server 2.4.3");
    std::fs::create_dir_all(&server_folder).unwrap();
    std::fs::write(server_folder.join("casparcg.exe"), b"").unwrap();
    std::fs::write(server_folder.join("casparcg.config"), "<configuration/>").unwrap();
    let mock = Arc::new(Mock {
        server_path: Mutex::new(server_folder.to_string_lossy().into()),
    });

    let app_dir = dir.path().join("client").to_string_lossy().to_string();
    std::fs::create_dir_all(&app_dir).unwrap();
    let env = UpdaterEnv {
        app_exe: format!("{app_dir}/casparcg-client.exe"),
        app_dir,
        home: dir.path().to_string_lossy().into(),
        version: (2, 3, 1, 208),
        platform: "windows".into(),
        can_install: false,
    };

    let _guard = runtime.enter();
    let update = UpdateDialog::new(
        ClientUpdater::new(env, settings.clone(), http.clone()),
        runtime.handle().clone(),
    );
    let server = ServerDownloadDialog::new(
        ServerDownload::new("Studio A", settings, mock.clone(), http),
        runtime.handle().clone(),
        Arc::new(System),
    );

    let app = App {
        tab: 0,
        update,
        server,
        bug: None,
        mock,
        dir: dir.path().to_path_buf(),
        _dir: dir,
        _runtime: runtime,
    };
    eframe::run_native(
        "caspar-updater",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([760.0, 640.0]),
            // glow, as the visual parity pictures expect: with wgpu also
            // enabled, eframe would default to wgpu (docs/software-rendering.md).
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(|_| Ok(Box::new(app))),
    )
}
