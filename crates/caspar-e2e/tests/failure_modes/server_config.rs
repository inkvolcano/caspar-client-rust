//! A server's casparcg.config that cannot be read: cut short, not XML, or
//! empty (which is also what a file that will not open reads as). The
//! original's Server Config window (`ServerConfigDialog::load`) says why in
//! its result line, in red, with Qt's XML error and line; the port's window
//! is the same dialog over the shell's own file host.

use std::sync::Arc;

use caspar_panel_settings::rules::CommonServerConfig;
use caspar_panel_settings::server_config::ServerConfigDialog;
use caspar_ui::host::server_config::ShellServerHost;
use caspar_updater::process_control::Processes;

use crate::{fixture, golden};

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
        std::path::Path::new(path).is_file()
    }
    fn start_detached(&self, _: &str) -> bool {
        false
    }
    fn supported(&self) -> bool {
        false
    }
}

fn opened_as_original(name: &str) {
    let case = format!("server-config {name}");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_string_lossy().replace('\\', "/");
    std::fs::write(dir.path().join("casparcg.exe"), b"").unwrap();
    std::fs::copy(fixture(name), dir.path().join("casparcg.config")).unwrap();

    let host = ShellServerHost::new(Arc::new(NoProcesses), runtime.handle().clone());
    let dialog = ServerConfigDialog::open(&CommonServerConfig, &host, "Studio A", &folder, "2.4.0");

    assert!(!dialog.document.ok, "{case}");
    assert!(!dialog.dirty, "{case}");
    assert_eq!(
        dialog.result,
        (golden::line(&case, "say: ").to_string(), true),
        "{case}"
    );
}

#[test]
fn a_config_cut_short_is_refused_as_the_original() {
    opened_as_original("config-truncated.config");
}

#[test]
fn a_config_that_is_not_xml_is_refused_as_the_original() {
    opened_as_original("config-garbage.config");
}

#[test]
fn an_empty_config_is_refused_as_the_original() {
    opened_as_original("config-empty.config");
}
