//! Work item 31: the databases venues have, at every schema version from 208
//! to 262, opened by the Rust port exactly as the current C++ client opens them.
//!
//! oracle/db/build.sh rebuilt each database the way the original client left
//! it (a new database of each past release, and one that started on 209 and
//! took every version since), put data in every table, and ran the current
//! C++ DatabaseManager on it: `initialize()`, then every list the client reads.
//! tests/compat/golden.tsv holds, per database, a hash of the seed, a hash of
//! what the C++ printed, and a hash of the database it left behind. This test
//! restores each seed, checks it is the same database, does the same with the
//! Rust port and compares all three.
//!
//! On a mismatch the Rust output is written next to the target directory
//! (target/compat-<seed>.txt and .dump); open/<seed>.txt and .dump are the
//! C++'s for a few seeds, and oracle/db/build.sh regenerates the rest.

use std::path::{Path, PathBuf};

use caspar_db::dump::dump;
use caspar_db::*;
use rusqlite::Connection;
use sha2::{Digest, Sha256};

mod support;
use support::*;

fn compat_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat")
}

fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Golden {
    name: String,
    seed: String,
    output: String,
    after: String,
    first_line: String,
}

fn goldens() -> Vec<Golden> {
    let text = std::fs::read_to_string(compat_dir().join("golden.tsv")).unwrap();
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let f: Vec<&str> = line.splitn(5, '\t').collect();
            Golden {
                name: f[0].into(),
                seed: f[1].into(),
                output: f[2].into(),
                after: f[3].into(),
                first_line: f[4].into(),
            }
        })
        .collect()
}

/// What compat_oracle's `open` does and prints.
fn open(db: &Database) -> String {
    let mut out = Out(String::new());
    match db.initialize() {
        Ok(()) => out.line("OK"),
        Err(error) => {
            out.line(format!("FATAL: {error}"));
            return out.0;
        }
    }

    out.line(format!(
        "DatabaseVersion = {}",
        configuration(&db.get_configuration_by_name("DatabaseVersion"))
    ));
    for name in [
        "TwiceStored",
        "EmptySetting",
        "PreviewLegacyMode",
        "MeterPeakHold",
        "NetworkCache",
    ] {
        out.line(format!(
            "{name} = {}",
            configuration(&db.get_configuration_by_name(name))
        ));
    }
    let all = db.get_all_configurations();
    out.line(format!("getAllConfigurations -> {}", all.len()));
    for (k, v) in &all {
        out.line(format!("  {k}={v}"));
    }
    out.list("getDevice()", &db.get_devices(), device);
    out.list("getFormat()", &db.get_formats(), format_model);
    out.list("getPreset()", &db.get_presets(), preset);
    out.list(
        "getLayoutPresets(panel)",
        &db.get_layout_presets("panel"),
        layout_preset,
    );
    out.list(
        "getLayoutPresets(simple)",
        &db.get_layout_presets("simple"),
        layout_preset,
    );
    out.list("getOpenRecent()", &db.get_open_recent(), |s| s.clone());
    let pairs = |v: Vec<(i32, String)>| v;
    out.id_values(
        "BlendMode",
        "getBlendMode()",
        &pairs(
            db.get_blend_modes()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.id_values(
        "Chroma",
        "getChroma()",
        &pairs(
            db.get_chromas()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.id_values(
        "Direction",
        "getDirection()",
        &pairs(
            db.get_directions()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.id_values(
        "Transition",
        "getTransition()",
        &pairs(
            db.get_transitions()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.id_values(
        "Tween",
        "getTween()",
        &pairs(
            db.get_tweens()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.list("getType()", &db.get_types(), type_model);
    out.list("getOscOutput()", &db.get_osc_outputs(), osc_output);
    out.list("getGpiPorts()", &db.get_gpi_ports(), gpi_port);
    out.list("getGpoPorts()", &db.get_gpo_ports(), gpo_port);
    out.list("getLibraryMedia()", &db.get_library_media(), library);
    out.list("getLibraryTemplate()", &db.get_library_template(), library);
    out.list("getLibraryData()", &db.get_library_data(), library);
    for d in db.get_devices() {
        out.list(
            &format!("getLibraryByDeviceId({})", d.name),
            &db.get_library_by_device_id(d.id),
            library,
        );
        out.list(
            &format!("getThumbnailByDeviceAddress({})", d.address),
            &db.get_thumbnail_by_device_address(&d.address),
            thumbnail,
        );
    }
    out.0
}

fn restore(path: &Path, name: &str) {
    let sql =
        std::fs::read_to_string(compat_dir().join("seeds").join(format!("{name}.sql"))).unwrap();
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(&sql).unwrap();
}

fn save(name: &str, kind: &str, text: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("compat-{name}.{kind}"));
    let _ = std::fs::write(&path, text);
    path
}

#[test]
fn every_database_version_opens_as_the_cpp_client_opens_it() {
    let goldens = goldens();
    // 17 new databases of past releases and 52 versions of an upgraded one.
    assert!(goldens.len() >= 69, "only {} seeds", goldens.len());

    let dir = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for g in &goldens {
        let path = dir.path().join(format!("{}.db", g.name));
        restore(&path, &g.name);
        let seed = dump(&Connection::open(&path).unwrap()).unwrap();
        assert_eq!(sha(&seed), g.seed, "{}: the seed did not restore", g.name);

        let db = Database::open(&path).unwrap();
        let output = open(&db);
        drop(db);
        let after = dump(&Connection::open(&path).unwrap()).unwrap();

        let first = output.lines().next().unwrap_or("");
        if !g.first_line.starts_with(first) && first != g.first_line {
            failures.push(format!(
                "{}: C++ said {:?}, Rust said {first:?}",
                g.name, g.first_line
            ));
        }
        if sha(&output) != g.output {
            let file = save(&g.name, "txt", &output);
            failures.push(format!(
                "{}: what was read differs (Rust's in {})",
                g.name,
                file.display()
            ));
        }
        if sha(&after) != g.after {
            let file = save(&g.name, "dump", &after);
            failures.push(format!(
                "{}: the database left behind differs (Rust's in {})",
                g.name,
                file.display()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The full C++ output for a few seeds, compared line by line, so a reader
/// can see what is being compared and a failure names the line.
#[test]
fn the_kept_transcripts_match_line_by_line() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "fresh-209",
        "fresh-217",
        "fresh-240",
        "fresh-262",
        "upgraded-239",
        "upgraded-261",
    ] {
        let path = dir.path().join(format!("{name}.db"));
        restore(&path, name);
        let db = Database::open(&path).unwrap();
        let output = open(&db);
        drop(db);
        let expected =
            std::fs::read_to_string(compat_dir().join("open").join(format!("{name}.txt"))).unwrap();
        for (n, (a, e)) in output.lines().zip(expected.lines()).enumerate() {
            assert_eq!(a, e, "{name}: line {} differs", n + 1);
        }
        assert_eq!(output.lines().count(), expected.lines().count(), "{name}");

        let after = dump(&Connection::open(&path).unwrap()).unwrap();
        let expected =
            std::fs::read_to_string(compat_dir().join("open").join(format!("{name}.dump")))
                .unwrap();
        for (n, (a, e)) in after.lines().zip(expected.lines()).enumerate() {
            assert_eq!(a, e, "{name} database: line {} differs", n + 1);
        }
        assert_eq!(after.lines().count(), expected.lines().count(), "{name}");
    }
}

/// A new database runs Schema.sql, which says it is version 239, and is then
/// stamped 262 without running change scripts 240 to 262. Schema.sql has
/// caught up with most of what those scripts do, but not all of it, so a new
/// database differs from one that was upgraded to 262. The C++ client does
/// exactly this (tests/oracle.rs compares a new database with the C++'s), and
/// the port keeps it so the two clients share databases; this pins down what
/// the difference is. See COMPATIBILITY.md.
#[test]
#[cfg_attr(
    windows,
    ignore = "a new database on Windows also gets a Localhost device"
)]
fn a_new_database_skips_change_scripts_240_to_262() {
    let dir = tempfile::tempdir().unwrap();

    let new = dir.path().join("new.db");
    let db = Database::open(&new).unwrap();
    db.initialize().unwrap();
    assert_eq!(db.get_configuration_by_name("DatabaseVersion").value, "262");
    drop(db);

    // The same Schema.sql, left at the 239 it declares, then upgraded.
    let upgraded = dir.path().join("upgraded.db");
    {
        let conn = Connection::open(&upgraded).unwrap();
        for query in caspar_db::scripts::statements(caspar_db::scripts::SCHEMA) {
            conn.execute(query, []).unwrap();
        }
    }
    let db = Database::open(&upgraded).unwrap();
    db.initialize().unwrap();
    assert_eq!(db.get_configuration_by_name("DatabaseVersion").value, "262");
    drop(db);

    let indexes = |path: &Path| -> Vec<String> {
        let conn = Connection::open(path).unwrap();
        let mut q = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND sql IS NOT NULL ORDER BY name")
            .unwrap();
        q.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let settings = |path: &Path| -> Vec<(String, String)> {
        let conn = Connection::open(path).unwrap();
        let mut q = conn
            .prepare("SELECT Name, ifnull(Value, '') FROM Configuration WHERE Name != 'DatabaseVersion' ORDER BY Name, Id")
            .unwrap();
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };

    // Change script 260's three indexes are only in an upgraded database.
    let missing: Vec<String> = indexes(&upgraded)
        .into_iter()
        .filter(|i| !indexes(&new).contains(i))
        .collect();
    assert_eq!(
        missing,
        [
            "IX_Configuration_Name",
            "IX_Library_DeviceId_Name",
            "IX_Library_Name"
        ]
    );

    let new_settings = settings(&new);
    let up_settings = settings(&upgraded);
    let value = |list: &[(String, String)], name: &str| -> Vec<String> {
        list.iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
            .collect()
    };

    // Settings scripts 255, 257, 258, 259 and 254 add that Schema.sql lacks.
    for name in [
        "MeterPeakHold",
        "MeterClipIndicator",
        "RelayCheckInHeartbeat",
        "UpdateSource",
        "UpdateToken",
        "PreviewShowStills",
        "PreviewShowMovies",
        "ShowLegacyPanels",
    ] {
        assert_eq!(value(&new_settings, name), Vec::<String>::new(), "{name}");
        assert_eq!(value(&up_settings, name).len(), 1, "{name}");
    }

    // Script 259 turned the new preview off by default; a new database still
    // has it on.
    for (name, new_value, upgraded_value) in [
        ("PreviewLegacyMode", "false", "true"),
        ("PreviewTemplates", "true", "false"),
        ("PreviewAudioMeters", "true", "false"),
    ] {
        assert_eq!(value(&new_settings, name), [new_value], "{name}");
        // Twice: see below.
        assert_eq!(
            value(&up_settings, name),
            [upgraded_value, upgraded_value],
            "{name}"
        );
    }

    // Configuration.Name has no unique index, so INSERT OR IGNORE never
    // ignores: scripts 241-255 add a second row for every setting Schema.sql
    // already has. The same happens to every database stamped 240 to 254 by
    // a new install of those releases when it is upgraded.
    let mut twice: Vec<&str> = up_settings
        .iter()
        .map(|(n, _)| n.as_str())
        .filter(|n| value(&up_settings, n).len() > 1)
        .collect();
    twice.dedup();
    assert_eq!(
        twice,
        [
            "AllowShellCommands",
            "AutoSaveEnabled",
            "AutoSaveMinutes",
            "NdiRestoreOutputs",
            "OgrafEnabled",
            "PreviewAudioMeters",
            "PreviewAutoPlayVideo",
            "PreviewLegacyMode",
            "PreviewTemplates",
            "RelayCheckInToken",
            "RelayCheckInUrl",
            "RelayEnabled",
            "RelayGitHubApi",
            "RelayPacks",
            "RelayPacksLocal",
            "RelayPollMinutes",
            "RelayToken",
            "RelayUrl",
            "StreamParameters",
            "TemplatePushEnabled",
            "TemplatePushPath",
            "TemplatePushToken",
            "WarnMissingMedia",
        ]
    );
    assert!(new_settings
        .iter()
        .all(|(n, _)| value(&new_settings, n).len() == 1));

    // Apart from those, the two hold the same settings with the same values.
    let distinct = |list: &[(String, String)]| {
        let mut l = list.to_vec();
        l.dedup();
        l
    };
    let only_upgraded: Vec<String> = distinct(&up_settings)
        .into_iter()
        .filter(|r| !new_settings.contains(r))
        .map(|(n, v)| format!("{n}={v}"))
        .collect();
    assert_eq!(
        only_upgraded,
        [
            "MeterClipIndicator=true",
            "MeterPeakHold=true",
            "PreviewAudioMeters=false",
            "PreviewLegacyMode=true",
            "PreviewShowMovies=false",
            "PreviewShowStills=false",
            "PreviewTemplates=false",
            "RelayCheckInHeartbeat=720",
            "ShowLegacyPanels=false",
            "UpdateSource=",
            "UpdateToken=",
        ]
    );
    let only_new: Vec<&(String, String)> = new_settings
        .iter()
        .filter(|r| !up_settings.contains(r))
        .collect();
    assert_eq!(only_new.len(), 3, "{only_new:?}");
}
