//! Settings > General's Keep Awake and reference source, the stream presets,
//! a Sheets project's `local` flag, tokens and the GPI tab without a box,
//! driven through the real dialog over the real database.

use std::sync::{Arc, RwLock};

use caspar_core::client::{open_database, DatabaseSource};
use caspar_core::EventManager;
use caspar_panel_settings::host::{PlayoutType, SettingsBackend, SettingsServices};
use caspar_panel_settings::rules::{CommonLayoutRules, CommonPanels};
use caspar_panel_settings::settings_dialog::{Env, SettingsDialog};
use caspar_ui::settings_host::{CoreServices, DbBackend};
use caspar_ui::settings_services::misc::{MiscServices, REFERENCE_SETTING};

struct Rig {
    database: Arc<caspar_db::Database>,
    backend: DbBackend,
    services: CoreServices,
}

impl Rig {
    fn new() -> Self {
        let database = Arc::new(open_database(&DatabaseSource::Memory).unwrap());
        let mut services = CoreServices::new(Arc::new(EventManager::new()), None);
        services.misc = MiscServices::for_database(database.clone());
        Rig {
            backend: DbBackend::new(database.clone()),
            database,
            services,
        }
    }

    /// Opens Settings and runs `f` with the dialog and its environment.
    fn dialog<R>(&mut self, f: impl FnOnce(&mut SettingsDialog, &mut Env) -> R) -> R {
        let mut env = Env {
            backend: &mut self.backend,
            services: &mut self.services,
            rules: &CommonLayoutRules,
            panels: &CommonPanels,
        };
        let mut dialog = SettingsDialog::open(&mut env, "");
        f(&mut dialog, &mut env)
    }

    fn config(&self, key: &str) -> String {
        self.database.get_configuration_by_name(key).value
    }
}

#[test]
fn keep_awake_is_on_by_default_and_the_checkbox_stores_it() {
    let mut rig = Rig::new();
    assert!(rig.services.keep_awake_enabled());
    rig.dialog(|_, env| env.services.set_keep_awake(false));
    assert_eq!(rig.config("KeepAwake"), "false");
    assert!(!caspar_ops::keep_awake::is_enabled(&rig.database));
    assert!(!rig.services.keep_awake_enabled());
    rig.services.set_keep_awake(true);
    assert_eq!(rig.config("KeepAwake"), "true");
    assert!(caspar_ops::keep_awake::is_enabled(&rig.database));
}

#[test]
fn the_reference_source_reaches_what_reference_capture_reads() {
    use caspar_common::reference_capture_rules::{setting_from, Setting};
    let mut rig = Rig::new();
    assert_eq!(rig.services.reference_source(), "auto");
    rig.dialog(|dialog, env| dialog.write(env, REFERENCE_SETTING, "ndi"));
    assert_eq!(setting_from(&rig.config(REFERENCE_SETTING)), Setting::Ndi);
    assert_eq!(rig.services.reference_source(), "ndi");
    rig.dialog(|dialog, env| dialog.write(env, REFERENCE_SETTING, "server"));
    assert_eq!(rig.services.reference_source(), "server");
    // settingFrom reads anything else as Automatic, and stores it so.
    rig.services.set_reference_source("nonsense");
    assert_eq!(rig.config(REFERENCE_SETTING), "auto");
}

#[test]
fn stream_presets_are_the_stream_commands() {
    let rig = Rig::new();
    let presets = rig.services.stream_presets();
    let expected = caspar_common::stream_command::presets();
    assert_eq!(presets.len(), expected.len());
    assert!(presets.len() > 1);
    for ((name, parameters, note), want) in presets.iter().zip(&expected) {
        assert_eq!(name, want.name);
        assert_eq!(parameters, want.parameters);
        assert_eq!(note, want.note);
    }
    assert_eq!(presets[0].0, "Default");
    assert_eq!(presets[0].1, "");
}

#[test]
fn this_machines_addresses_are_ipv4_without_loopback() {
    let rig = Rig::new();
    for address in rig.services.local_ipv4_addresses() {
        let ip: std::net::Ipv4Addr = address.parse().expect("IPv4");
        assert!(!ip.is_loopback(), "{address}");
    }
}

#[test]
fn the_local_flag_is_rewritten_in_project_js_only() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("project.js");
    let original = "// mine\nvar spreadsheetId = \"abc\";\nvar local = false; // keep\n";
    std::fs::write(&path, original).unwrap();
    let folder = folder.path().display().to_string();

    let mut rig = Rig::new();
    let shared = Arc::new(RwLock::new(
        caspar_sheets::project::SheetsProjectRegistry::new(),
    ));
    rig.services.misc.projects = shared.clone();
    assert_eq!(rig.services.read_local_flag(&folder), (false, true));
    rig.services.write_local_flag(&folder, true).unwrap();
    assert_eq!(rig.services.read_local_flag(&folder), (true, true));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        original.replace("local = false", "local = true")
    );

    let missing = tempfile::tempdir().unwrap();
    let missing = missing.path().display().to_string();
    assert_eq!(rig.services.read_local_flag(&missing), (false, false));
    assert!(rig.services.write_local_flag(&missing, true).is_err());
}

#[test]
fn a_new_token_is_a_fresh_uuid_without_braces() {
    let mut rig = Rig::new();
    let a = rig.services.new_token();
    let b = rig.services.new_token();
    assert_ne!(a, b);
    assert_eq!(a.len(), 36);
    assert!(!a.starts_with('{'));
    assert_eq!(uuid::Uuid::parse_str(&a).unwrap().get_version_num(), 4);
}

#[test]
fn the_application_dir_is_the_executables_folder() {
    let rig = Rig::new();
    let exe = std::env::current_exe().unwrap();
    assert_eq!(
        rig.services.application_dir(),
        exe.parent().unwrap().display().to_string()
    );
}

#[test]
fn template_rendering_follows_the_preview_panel() {
    let mut rig = Rig::new();
    rig.services.misc.template_rendering = false;
    assert!(!rig.services.template_rendering_available());
    rig.services.misc.template_rendering = true;
    assert!(rig.services.template_rendering_available());
}

#[test]
fn the_gpi_tab_without_a_box_writes_the_ports_and_nothing_else() {
    let mut rig = Rig::new();
    rig.dialog(|dialog, env| {
        dialog.set_gpi(env, 0, false, PlayoutType::Next);
        dialog.set_gpo(env, 1, true, 120);
    });
    assert_eq!(rig.backend.gpi_ports()[0].action, PlayoutType::Next);
    assert!(!rig.backend.gpi_ports()[0].rising_edge);
    assert_eq!(rig.backend.gpo_ports()[1].pulse_length_millis, 120);
    // No box: no bindings queued for one, and reinitialising does nothing.
    assert!(rig.services.gpi_bindings.is_empty());
    rig.services.reinitialize_gpi();
    assert!(rig.services.gpi.is_none());
    assert!(rig.services.gpi_bindings.is_empty());
}
