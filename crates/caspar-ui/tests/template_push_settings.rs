//! Settings > Templates on the real crates (work item 114): what the dialog
//! saves is what caspar-ops' template installer and caspar-updater's repo
//! publisher read, and Push my changes... reaches GitHub (caspar-updater's
//! mock of it) through the shell's services.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

#[path = "../../caspar-updater/tests/common/mock_github.rs"]
mod mock_github;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_core::client::{open_database, DatabaseSource};
use caspar_core::EventManager;
use caspar_db::{ConfigurationModel, Database, DeviceModel};
use caspar_panel_settings::host::{ServiceEvent, SettingsBackend, SettingsServices};
use caspar_panel_settings::rules::{CommonLayoutRules, CommonPanels};
use caspar_panel_settings::session::PackItem;
use caspar_panel_settings::settings_dialog::{Env, Outcome, SettingsDialog};
use caspar_ui::settings_host::{CoreServices, DbBackend};
use caspar_ui::settings_services::templates::TemplateServices;
use mock_github::{MockGitHub, WRITE_TOKEN};

fn database() -> Arc<Database> {
    Arc::new(open_database(&DatabaseSource::Memory).unwrap())
}

fn services(database: &Arc<Database>, github: &MockGitHub) -> CoreServices {
    let mut services = CoreServices::new(Arc::new(EventManager::new()), None);
    services.templates =
        TemplateServices::with_http(database.clone(), None, Arc::new(github.clone()));
    services
}

/// Opens Settings on Templates, lets `edit` change the fields, presses OK.
fn edit_templates(
    backend: &mut DbBackend,
    services: &mut CoreServices,
    edit: impl FnOnce(&mut SettingsDialog),
) {
    let mut env = Env {
        backend,
        services,
        rules: &CommonLayoutRules,
        panels: &CommonPanels,
    };
    let mut dialog = SettingsDialog::open(&mut env, "Templates");
    edit(&mut dialog);
    assert!(matches!(dialog.accept(&mut env), Outcome::Accepted { .. }));
}

fn set(database: &Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
}

/// What the services report until `done` says so, or ten seconds.
fn wait_for(
    services: &mut CoreServices,
    done: impl Fn(&ServiceEvent) -> bool,
) -> Vec<ServiceEvent> {
    let start = Instant::now();
    let mut seen = Vec::new();
    while start.elapsed() < Duration::from_secs(10) {
        for event in services.poll() {
            let last = done(&event);
            seen.push(event);
            if last {
                return seen;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no answer from the publisher; heard {seen:?}");
}

#[test]
fn accept_template_pushes_reaches_the_template_installer() {
    let database = database();
    let github = MockGitHub::default();
    let mut backend = DbBackend::new(database.clone());
    let mut services = services(&database, &github);

    assert!(!services.template_push_enabled(), "off until switched on");
    assert_eq!(services.template_push_token(), "");

    // Nothing configured: the first server with a template path.
    backend.insert_device(&DeviceModel {
        name: "A".into(),
        address: "10.0.0.1".into(),
        port: 5250,
        shadow: "No".into(),
        ..Default::default()
    });
    backend.insert_device(&DeviceModel {
        name: "B".into(),
        address: "10.0.0.2".into(),
        port: 5250,
        shadow: "No".into(),
        template_path: " /srv/b/templates ".into(),
        ..Default::default()
    });
    assert_eq!(services.templates_root(), "/srv/b/templates");

    edit_templates(&mut backend, &mut services, |dialog| {
        dialog.ok_fields.check.insert("TemplatePushEnabled", true);
        dialog
            .ok_fields
            .text
            .insert("TemplatePushToken", "  push-secret  ".into());
        dialog
            .ok_fields
            .text
            .insert("TemplatePushPath", "/srv/packs".into());
    });

    assert!(services.template_push_enabled());
    assert_eq!(
        services.template_push_token(),
        "push-secret",
        "the installer compares the trimmed token"
    );
    assert_eq!(services.templates_root(), "/srv/packs");

    // Reopened, the dialog shows what the installer now reads.
    let mut env = Env {
        backend: &mut backend,
        services: &mut services,
        rules: &CommonLayoutRules,
        panels: &CommonPanels,
    };
    let dialog = SettingsDialog::open(&mut env, "Templates");
    assert!(dialog.ok_fields.check["TemplatePushEnabled"]);
    assert_eq!(dialog.ok_fields.text["TemplatePushToken"], "push-secret");

    edit_templates(&mut backend, &mut services, |dialog| {
        dialog.ok_fields.check.insert("TemplatePushEnabled", false);
    });
    assert!(!services.template_push_enabled());
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
}

#[test]
fn push_my_changes_sends_a_masters_edits_to_github() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("templates");
    let github = MockGitHub::default();
    github.write("SEVILLE/calendar.html", b"<h1>one</h1>");
    github.write("MARSEILLE/incidents.html", b"<h1>not ours</h1>");
    write(&root, "SEVILLE/calendar.html", "<h1>one</h1>");
    write(&root, "MARSEILLE/incidents.html", "<h1>not ours</h1>");

    let database = database();
    let mut backend = DbBackend::new(database.clone());
    let mut services = services(&database, &github);
    set(&database, "RelayUrl", "github:mock/templates");

    // Not a master yet: refused before anything is asked of GitHub.
    assert!(!services.repo_is_master());
    services.repo_prepare();
    let heard = wait_for(&mut services, |e| {
        matches!(e, ServiceEvent::PublishPlanned { .. })
    });
    assert!(
        matches!(heard.last(), Some(ServiceEvent::PublishPlanned { problem, .. }) if problem.contains("not a master")),
        "{heard:?}"
    );
    assert!(github.state.lock().unwrap().requests.is_empty());

    edit_templates(&mut backend, &mut services, |dialog| {
        dialog.ok_fields.check.insert("RelayMaster", true);
        // OK writes the whole tab, the source included.
        dialog
            .ok_fields
            .text
            .insert("RelayUrl", "github:mock/templates".into());
        dialog.ok_fields.relay_packs = vec![
            PackItem {
                name: "SEVILLE".into(),
                text: "SEVILLE".into(),
                ticked: true,
            },
            PackItem {
                name: "MARSEILLE".into(),
                text: "MARSEILLE".into(),
                ticked: false,
            },
        ];
        dialog
            .ok_fields
            .text
            .insert("RelayPushToken", format!(" {WRITE_TOKEN} "));
        dialog
            .ok_fields
            .text
            .insert("TemplatePushPath", root.to_string_lossy().to_string());
    });
    assert!(services.repo_is_master());
    assert_eq!(services.repo_push_token(), WRITE_TOKEN);

    write(
        &root,
        "SEVILLE/calendar.html",
        "<h1>edited at the venue</h1>",
    );
    write(
        &root,
        "MARSEILLE/incidents.html",
        "<h1>changed, not followed</h1>",
    );

    services.repo_prepare();
    let heard = wait_for(&mut services, |e| {
        matches!(e, ServiceEvent::PublishPlanned { .. })
    });
    assert_eq!(
        heard.first(),
        Some(&ServiceEvent::PublishProgress(
            "GitHub: reading the repository".into()
        ))
    );
    match heard.last() {
        Some(ServiceEvent::PublishPlanned { files, problem }) => {
            assert_eq!(problem, "");
            assert_eq!(files, &vec!["SEVILLE/calendar.html".to_string()]);
        }
        other => panic!("{other:?}"),
    }

    services.repo_push("Edited at the venue");
    let heard = wait_for(&mut services, |e| matches!(e, ServiceEvent::Pushed { .. }));
    match heard.last() {
        Some(ServiceEvent::Pushed { ok, summary }) => {
            assert!(ok, "{summary}");
            assert!(summary.contains("1 file(s) pushed"), "{summary}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        github.read("SEVILLE/calendar.html").unwrap(),
        b"<h1>edited at the venue</h1>"
    );
    assert_eq!(
        github.read("MARSEILLE/incidents.html").unwrap(),
        b"<h1>not ours</h1>",
        "only the packs this client follows"
    );
    let commit = github.state.lock().unwrap().last_commit.clone().unwrap();
    assert_eq!(commit["message"], "Edited at the venue");

    // Nothing left to send.
    services.repo_prepare();
    let heard = wait_for(&mut services, |e| {
        matches!(e, ServiceEvent::PublishPlanned { .. })
    });
    assert!(
        matches!(heard.last(), Some(ServiceEvent::PublishPlanned { files, problem }) if files.is_empty() && problem.is_empty()),
        "{heard:?}"
    );
}

#[test]
fn on_the_core_runtime_the_answer_still_comes_back() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let database = database();
    let github = MockGitHub::default();
    let mut services = CoreServices::new(
        Arc::new(EventManager::new()),
        Some(runtime.handle().clone()),
    );
    services.templates = TemplateServices::with_http(
        database.clone(),
        Some(runtime.handle().clone()),
        Arc::new(github),
    );
    set(&database, "RelayMaster", "true");
    services.repo_prepare();
    let heard = wait_for(&mut services, |e| {
        matches!(e, ServiceEvent::PublishPlanned { .. })
    });
    assert!(
        matches!(heard.last(), Some(ServiceEvent::PublishPlanned { problem, .. }) if problem.contains("relay")),
        "{heard:?}"
    );
}
