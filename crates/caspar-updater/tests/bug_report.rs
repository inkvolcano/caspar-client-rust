//! tools/test-bugreport.cpp, and a whole collection into a temporary desktop.

use chrono::{Duration, NaiveDate, NaiveDateTime};

use caspar_common::bug_report_rules as rules;
use caspar_updater::bug_report::{self, BugReportEnv};
use caspar_updater::host::{ClientFacts, DeviceModel, Devices};

fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
}

#[test]
fn what_is_a_secret() {
    for name in [
        "RelayToken",
        "RelayPushToken",
        "UpdateToken",
        "SheetsApiKey",
        "SmtpPassword",
        "WebhookSecret",
    ] {
        assert!(rules::is_secret_setting(name), "{name} is a secret");
    }
    for name in ["HotkeyPreview", "RelayUrl", "UpdateSource", "Keyer"] {
        assert!(!rules::is_secret_setting(name), "{name} is not");
    }
    let sql = rules::redaction_statements();
    assert_eq!(sql.len(), 2, "two statements: settings and devices");
    assert!(
        sql[0].contains("Configuration") && sql[0].contains("<redacted>"),
        "settings are overwritten, not deleted"
    );
    for word in ["Token", "ApiKey", "Password", "Secret"] {
        assert!(
            sql[0].contains(word),
            "the SQL matches {word}, the same as the rule"
        );
    }
    assert!(
        sql[1].contains("Device") && sql[1].contains("Password"),
        "device passwords are cleared"
    );
}

#[test]
fn names_and_folders() {
    assert_eq!(
        rules::log_file_names(NaiveDate::from_ymd_opt(2026, 9, 15).unwrap()),
        ["Client_2026-09-15.log", "Client_2026-09-14.log"],
        "today's log and yesterday's"
    );
    assert_eq!(
        rules::log_file_names(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap())[1],
        "Client_2025-12-31.log",
        "yesterday crosses the year"
    );
    assert_eq!(
        rules::report_folder_name(at(2026, 9, 15, 9, 5)),
        "casparcg-bugreport-20260915-0905",
        "the folder is named by the minute"
    );
    assert!(
        rules::is_client_crash_folder("AppCrash_casparcg-client._61fc5d42"),
        "the client's WER folder is recognised"
    );
    assert!(
        !rules::is_client_crash_folder("AppCrash_casparcg.exe_1234"),
        "the server's is not"
    );
    assert!(
        !rules::is_client_crash_folder("Kernel_0_cab_1"),
        "nor anything else"
    );
    assert!(
        rules::is_client_event("Faulting application name: casparcg-client.exe"),
        "a client fault is ours"
    );
    assert!(
        !rules::is_client_event("Faulting application name: chrome.exe"),
        "another program's is not"
    );
    assert!(
        rules::is_client_dump("casparcg-client.exe.14952.dmp"),
        "the client's dump, as Windows names it"
    );
    assert!(
        !rules::is_client_dump("casparcg.exe.1234.dmp")
            && !rules::is_client_dump("casparcg-client.exe.14952.txt"),
        "not the server's, not another file"
    );
}

#[test]
fn which_dumps_go() {
    let now = at(2026, 11, 16, 12, 0);
    let dump = |name: &str, megabytes: i64, when: NaiveDateTime| rules::DumpFile {
        name: name.into(),
        size: megabytes * 1024 * 1024,
        modified: Some(when),
    };
    let dumps = vec![
        dump("casparcg-client.exe.1.dmp", 40, now - Duration::days(1)),
        dump(
            "casparcg-client.exe.2.dmp",
            40,
            now - Duration::seconds(3600),
        ),
        dump(
            "casparcg-client.exe.3.dmp",
            900,
            now - Duration::seconds(60),
        ),
        dump("casparcg-client.exe.4.dmp", 40, now - Duration::days(2)),
        dump("casparcg-client.exe.5.dmp", 40, now - Duration::days(3)),
        dump("casparcg-client.exe.6.dmp", 40, now - Duration::days(30)),
        dump("chrome.exe.7.dmp", 1, now),
    ];
    let mut skipped = Vec::new();
    let chosen: Vec<String> = rules::choose_dumps(dumps, now, Some(&mut skipped))
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(
        chosen,
        vec![
            "casparcg-client.exe.2.dmp",
            "casparcg-client.exe.1.dmp",
            "casparcg-client.exe.4.dmp"
        ],
        "the newest three that are small enough, newest first"
    );
    assert!(
        skipped.len() == 2 && skipped[0].starts_with("casparcg-client.exe.3.dmp (900 MB"),
        "a dump too big to send is named, not taken: {}",
        skipped.join(" | ")
    );
    assert!(
        !chosen.iter().any(|n| n.contains(".6.")) && !skipped.join(" ").contains(".6."),
        "a dump older than two weeks is left out"
    );
}

struct OneServer;
impl Devices for OneServer {
    fn all(&self) -> Vec<DeviceModel> {
        vec![DeviceModel {
            name: "Studio".into(),
            address: "127.0.0.1".into(),
            port: 5250,
            template_path: std::env::var("BUGREPORT_TEMPLATES").unwrap_or_default(),
            media_path: "D:/media".into(),
            ..DeviceModel::default()
        }]
    }
    fn set_server_path(&self, _: &str, _: &str) {}
    fn connect_if_disconnected(&self, _: &str) {}
}

struct Facts;
impl ClientFacts for Facts {
    fn preview_legacy(&self) -> bool {
        false
    }
    fn preview_stills_from_file(&self) -> bool {
        true
    }
    fn preview_movies(&self) -> bool {
        false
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
        true
    }
    fn relay_url(&self) -> String {
        "github:inkvolcano/templates".into()
    }
    fn relay_source_label(&self) -> String {
        "GitHub inkvolcano/templates".into()
    }
    fn relay_pack_filter(&self) -> Vec<String> {
        vec!["SEVILLE".into(), "MARSEILLE".into()]
    }
    fn relay_last_summary(&self) -> String {
        "already up to date".into()
    }
    fn template_push_enabled(&self) -> bool {
        false
    }
    fn is_master(&self) -> bool {
        true
    }
    fn toolkit_version(&self) -> String {
        "egui 0.33".into()
    }
}

// difference: updater/about-txt-names-ui-toolkit-version
#[test]
fn a_collection_holds_what_it_should_and_no_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(data.join("Logs")).unwrap();
    let now = at(2026, 12, 10, 6, 5);
    std::fs::write(data.join("Logs/Client_2026-12-10.log"), "today").unwrap();
    std::fs::write(data.join("Logs/Client_2026-12-09.log"), "yesterday").unwrap();
    std::fs::write(data.join("Logs/Client_2026-12-01.log"), "old").unwrap();

    let database = data.join("Database.s3db");
    {
        let db = rusqlite::Connection::open(&database).unwrap();
        db.execute_batch(
            "CREATE TABLE Configuration (Id INTEGER PRIMARY KEY, Name TEXT, Value TEXT);
             CREATE TABLE Device (Id INTEGER PRIMARY KEY, Name TEXT, Username TEXT, Password TEXT);
             INSERT INTO Configuration (Name, Value) VALUES ('RelayPushToken', 'ghp_secret'), ('SheetsApiKey', 'AIza'), ('HotkeyPreview', 'F1');
             INSERT INTO Device (Name, Username, Password) VALUES ('Studio', 'admin', 'hunter2');",
        )
        .unwrap();
    }

    let templates = dir.path().join("templates");
    std::fs::create_dir_all(templates.join("SEVILLE")).unwrap();
    std::fs::write(
        templates.join("SEVILLE/big.html"),
        vec![b'x'; 3 * 1024 * 1024],
    )
    .unwrap();
    std::fs::write(templates.join("small.html"), "x").unwrap();
    std::fs::write(templates.join("not-a-template.js"), "x").unwrap();
    std::env::set_var(
        "BUGREPORT_TEMPLATES",
        templates.to_string_lossy().to_string(),
    );

    let env = BugReportEnv {
        data_folder: data.to_string_lossy().replace('\\', "/"),
        desktop: dir
            .path()
            .join("Desktop")
            .to_string_lossy()
            .replace('\\', "/"),
        database: database.to_string_lossy().to_string(),
        now,
    };
    let collected =
        bug_report::collect(&env, "CasparCG Client 2.3.1 build 208", &OneServer, &Facts);
    assert!(collected.error.is_empty());
    let folder = format!("{}/casparcg-bugreport-20261210-0605", env.desktop);
    if !cfg!(windows) {
        assert_eq!(
            collected.result, folder,
            "off Windows the folder is the result"
        );
    }

    assert_eq!(
        std::fs::read_to_string(format!("{folder}/Client_2026-12-10.log")).unwrap(),
        "today"
    );
    assert!(std::path::Path::new(&format!("{folder}/Client_2026-12-09.log")).exists());
    assert!(!std::path::Path::new(&format!("{folder}/Client_2026-12-01.log")).exists());
    assert_eq!(collected.notes[0], "2 log file(s)");
    assert_eq!(
        collected.notes[1],
        "database copy, tokens and keys redacted"
    );

    let copy = rusqlite::Connection::open(format!("{folder}/Database.s3db")).unwrap();
    let value = |name: &str| -> String {
        copy.query_row(
            "SELECT Value FROM Configuration WHERE Name = ?1",
            [name],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(value("RelayPushToken"), "<redacted>");
    assert_eq!(value("SheetsApiKey"), "<redacted>");
    assert_eq!(value("HotkeyPreview"), "F1", "a shortcut is not a secret");
    let (user, pass): (String, String) = copy
        .query_row("SELECT Username, Password FROM Device", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((user.as_str(), pass.as_str()), ("", ""));
    let live: String = rusqlite::Connection::open(&database)
        .unwrap()
        .query_row(
            "SELECT Value FROM Configuration WHERE Name = 'RelayPushToken'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(live, "ghp_secret", "the live database is untouched");

    let about = std::fs::read_to_string(format!("{folder}/about.txt"))
        .unwrap()
        .replace("\r\n", "\n");
    let lines: Vec<&str> = about.lines().collect();
    assert_eq!(lines[0], "CasparCG Client 2.3.1 build 208");
    assert_eq!(lines[1], "egui 0.33 at run time");
    assert_eq!(lines[4], "Collected: 2026-12-10T06:05:00");
    assert!(about.contains(&format!(
        "Servers\n  Studio  127.0.0.1:5250  templates: {}  media: D:/media\n",
        templates.to_string_lossy()
    )));
    assert!(about.contains("Preview\n  legacy: no\n  stills from file: on, movies: off, templates: on, audio meters: on, autoplay: off\n  OGraf: off\n"));
    assert!(about.contains("Templates\n  pull: on  source: GitHub inkvolcano/templates\n  packs: SEVILLE, MARSEILLE\n  master: yes\n  last poll: already up to date\n  push endpoint: off\n"));
    assert!(about.contains("Largest templates\n  3.0 MB  "), "{about}");
    assert!(
        about.ends_with("  (2 templates in all)\n"),
        "only .html files count"
    );

    let shown = bug_report::shown(&collected);
    assert!(!shown.warning);
    assert!(shown.informative.starts_with("Send that file with a line on what you were doing when it happened.\n\nTokens, API keys and passwords were removed from the database copy.\n\n2 log file(s)\n"));
}

#[test]
fn a_database_that_cannot_be_redacted_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    // A database with no Device table: the second statement fails.
    let database = data.join("Database.s3db");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("CREATE TABLE Configuration (Name TEXT, Value TEXT); INSERT INTO Configuration VALUES ('UpdateToken','t');")
        .unwrap();
    let env = BugReportEnv {
        data_folder: data.to_string_lossy().replace('\\', "/"),
        desktop: dir
            .path()
            .join("Desktop")
            .to_string_lossy()
            .replace('\\', "/"),
        database: database.to_string_lossy().to_string(),
        now: at(2026, 12, 10, 6, 5),
    };
    let collected = bug_report::collect(&env, "v", &OneServer, &Facts);
    assert_eq!(
        collected.notes[1],
        "database: left out, because its secrets could not be redacted"
    );
    assert!(
        !std::path::Path::new(&format!(
            "{}/casparcg-bugreport-20261210-0605/Database.s3db",
            env.desktop
        ))
        .exists(),
        "better no database than one with the tokens in it"
    );
}

#[test]
fn crash_records_are_only_ours() {
    let all = "Event[0]:\n  Faulting application name: chrome.exe\n\nEvent[1]:\n  Faulting application name: casparcg-client.exe\n\nEvent[2]:\n  Application: CasparCG-Client.exe\n";
    let ours = bug_report::client_events(all);
    assert_eq!(ours.len(), 2);
    assert!(ours[0].starts_with("Event[1]:"));
}

#[test]
fn dumps_are_copied_with_a_note_each() {
    let dir = tempfile::tempdir().unwrap();
    let dumps = dir.path().join("CrashDumps");
    std::fs::create_dir_all(&dumps).unwrap();
    std::fs::write(dumps.join("casparcg-client.exe.1.dmp"), b"dump").unwrap();
    std::fs::write(dumps.join("other.exe.2.dmp"), b"dump").unwrap();
    let into = dir.path().join("report");
    std::fs::create_dir_all(&into).unwrap();
    let mut notes = Vec::new();
    let now = chrono::Local::now().naive_local();
    assert!(bug_report::collect_dumps(
        &dumps.to_string_lossy().replace('\\', "/"),
        &into.to_string_lossy().replace('\\', "/"),
        now,
        &mut notes
    ));
    assert!(into.join("dumps/casparcg-client.exe.1.dmp").exists());
    assert!(!into.join("dumps/other.exe.2.dmp").exists());
    assert!(
        notes[0].starts_with("Crash dump casparcg-client.exe.1.dmp (1 MB, "),
        "under a megabyte reads as 1 MB"
    );
}
