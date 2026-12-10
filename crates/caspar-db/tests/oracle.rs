//! caspar-db against the original C++ DatabaseManager.
//!
//! The golden files under tests/golden were written by oracle/db_oracle.sh,
//! which compiles the C++ client's src/Core/DatabaseManager.cpp and
//! src/Core/Models against Qt 6's SQLite driver and runs it. Each test here does
//! what the oracle did, with the Rust port, and compares.

use std::path::{Path, PathBuf};

use caspar_db::dump::dump;
use caspar_db::*;
use rusqlite::Connection;
use sha2::{Digest, Sha256};

fn golden(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn temp_db(dir: &tempfile::TempDir, name: &str) -> PathBuf {
    dir.path().join(name)
}

/// Compares line by line, so a failure names the first line that differs.
fn assert_same_text(actual: &str, expected: &str, what: &str) {
    for (n, (a, e)) in actual.lines().zip(expected.lines()).enumerate() {
        assert_eq!(a, e, "{what}: line {} differs", n + 1);
    }
    assert_eq!(
        actual.lines().count(),
        expected.lines().count(),
        "{what}: line count differs"
    );
}

/// What `db_oracle seed` does: Schema.sql, then the version it should claim.
fn seed(path: &Path, version: i32) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch("BEGIN").unwrap();
    for query in caspar_db::scripts::statements(caspar_db::scripts::SCHEMA) {
        conn.execute(query, []).unwrap();
    }
    conn.execute(
        "UPDATE Configuration SET Value = ?1 WHERE Name = 'DatabaseVersion'",
        [version.to_string()],
    )
    .unwrap();
    conn.execute_batch("COMMIT").unwrap();
}

/// What `db_oracle init` printed: `OK`, or the qFatal message.
fn init_output(db: &Database) -> String {
    match db.initialize() {
        Ok(()) => "OK\n".to_string(),
        Err(error) => format!("FATAL: {error}\n"),
    }
}

fn dump_file(path: &Path) -> String {
    dump(&Connection::open(path).unwrap()).unwrap()
}

#[test]
#[cfg_attr(
    windows,
    ignore = "a new database on Windows also gets a Localhost device"
)]
fn a_new_database_is_the_one_the_cpp_client_creates() {
    let dir = tempfile::tempdir().unwrap();
    let path = temp_db(&dir, "new.db");
    let db = Database::open(&path).unwrap();
    assert_eq!(init_output(&db), golden("init-new.txt"));
    drop(db);
    assert_same_text(&dump_file(&path), &golden("init-new.dump"), "new database");
}

#[test]
fn every_change_script_upgrades_as_the_cpp_client_does() {
    let dir = tempfile::tempdir().unwrap();
    let table = golden("upgrade.txt");
    let mut versions = 0;

    for line in table.lines() {
        let mut fields = line.splitn(3, '\t');
        let version: i32 = fields.next().unwrap().parse().unwrap();
        let expected_sum = fields.next().unwrap();
        let expected_output = fields.next().unwrap().replace("\\n", "\n");

        let path = temp_db(&dir, &format!("from-{version}.db"));
        seed(&path, version);
        let db = Database::open(&path).unwrap();
        let output = init_output(&db);
        drop(db);
        assert_eq!(output, expected_output, "starting at version {version}");

        let dumped = dump_file(&path);
        let dump_golden = format!("upgrade-{version}.dump");
        if Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(&dump_golden)
            .exists()
        {
            assert_same_text(&dumped, &golden(&dump_golden), &dump_golden);
        }
        let sum = format!("{:x}", Sha256::digest(dumped.as_bytes()));
        assert_eq!(
            sum, expected_sum,
            "starting at version {version}: the database differs from the C++ client's"
        );
        versions += 1;
    }

    assert_eq!(versions, 262 - 207 + 1);
}

#[test]
fn a_database_written_by_the_cpp_client_opens_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = temp_db(&dir, "cpp.db");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/written-by-cpp.db"),
        &path,
    )
    .unwrap();

    let db = Database::open(&path).unwrap();
    db.initialize().unwrap();
    assert_eq!(
        db.get_configuration_by_name("DatabaseVersion").value,
        DATABASE_VERSION.to_string()
    );
    assert_eq!(
        db.get_configuration_by_name("BrandNewSetting").value,
        "changed"
    );
    let devices = db.get_devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Server A1");
    assert_eq!(devices[0].server_path, "/srv");
    assert_eq!(
        db.get_layout_presets("panel")
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["Afternoon", "Morning"]
    );
    drop(db);

    // Opening and initialising wrote nothing.
    assert_same_text(
        &dump_file(&path),
        &golden("api.dump"),
        "C++ database after open",
    );
}

// --- The call script: the same calls as db_oracle.cpp's api(), printed alike.

fn device(m: &DeviceModel) -> String {
    format!(
        "Device{{{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}}}",
        m.id,
        m.name,
        m.address,
        m.port,
        m.username,
        m.password,
        m.description,
        m.version,
        m.shadow,
        m.channels,
        m.channel_formats,
        m.preview_channel,
        m.locked_channel,
        m.template_path,
        m.media_path,
        m.server_path
    )
}

fn library(m: &LibraryModel) -> String {
    format!(
        "Library{{{}|{}|{}|{}|{}|{}|{}|{}|{}}}",
        m.id,
        m.label,
        m.name,
        m.device_name,
        m.r#type,
        m.thumbnail_id,
        m.timecode,
        m.size,
        m.timestamp.as_deref().unwrap_or("")
    )
}

fn thumbnail(m: &ThumbnailModel) -> String {
    format!(
        "Thumbnail{{{}|{}|{}|{}|{}|{}}}",
        m.id, m.data, m.timestamp, m.size, m.name, m.address
    )
}

fn format_model(m: &FormatModel) -> String {
    format!(
        "Format{{{}|{}|{}|{}|{}}}",
        m.id, m.name, m.width, m.height, m.frames_per_second
    )
}

fn preset(m: &PresetModel) -> String {
    format!("Preset{{{}|{}|{}}}", m.id, m.name, m.value)
}

fn layout_preset(m: &LayoutPresetModel) -> String {
    format!("LayoutPreset{{{}|{}|{}|{}}}", m.id, m.name, m.scope, m.data)
}

fn osc_output(m: &OscOutputModel) -> String {
    format!(
        "OscOutput{{{}|{}|{}|{}|{}}}",
        m.id, m.name, m.address, m.port, m.description
    )
}

fn configuration(m: &ConfigurationModel) -> String {
    format!("Configuration{{{}|{}|{}}}", m.id, m.name, m.value)
}

fn gpi_port(m: &GpiPortModel) -> String {
    format!(
        "GpiPort{{{}|{}|{}}}",
        m.port,
        if m.rising_edge { "1" } else { "0" },
        m.action
    )
}

fn gpo_port(m: &GpoPortModel) -> String {
    format!(
        "GpoPort{{{}|{}|{}}}",
        m.port,
        if m.rising_edge { "1" } else { "0" },
        m.pulse_length_millis
    )
}

fn type_model(m: &TypeModel) -> String {
    format!("Type{{{}|{}}}", m.id, m.name)
}

struct Out(String);

impl Out {
    fn line(&mut self, line: impl AsRef<str>) {
        self.0.push_str(line.as_ref());
        self.0.push('\n');
    }

    fn list<T>(&mut self, label: &str, models: &[T], show: impl Fn(&T) -> String) {
        self.line(format!("{label} -> {}", models.len()));
        for m in models {
            self.line(format!("  {}", show(m)));
        }
    }

    fn id_values(&mut self, name: &str, label: &str, models: &[(i32, String)]) {
        self.line(format!("{label} -> {}", models.len()));
        for (id, value) in models {
            self.line(format!("  {name}{{{id}|{value}}}"));
        }
    }
}

fn lib(name: &str, r#type: &str) -> LibraryModel {
    LibraryModel::new(0, name, name, "", r#type, 0, "00:00:01:00")
}

fn lib_with(name: &str, r#type: &str, size: i64, timestamp: Option<&str>) -> LibraryModel {
    lib(name, r#type).with_details(size, timestamp.map(str::to_string))
}

fn addresses(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn api(db: &Database) -> String {
    let mut out = Out(String::new());

    // Configuration
    out.line(format!(
        "config DatabaseVersion = {}",
        configuration(&db.get_configuration_by_name("DatabaseVersion"))
    ));
    out.line(format!(
        "config NoSuchSetting = {}",
        configuration(&db.get_configuration_by_name("NoSuchSetting"))
    ));
    db.update_configuration(&ConfigurationModel::new(0, "AutoSaveMinutes", "5"));
    db.update_configuration(&ConfigurationModel::new(0, "BrandNewSetting", "fresh"));
    out.line(format!(
        "config AutoSaveMinutes = {}",
        configuration(&db.get_configuration_by_name("AutoSaveMinutes"))
    ));
    out.line(format!(
        "config BrandNewSetting = {}",
        configuration(&db.get_configuration_by_name("BrandNewSetting"))
    ));
    db.update_configuration(&ConfigurationModel::new(0, "BrandNewSetting", "changed"));
    out.line(format!(
        "config BrandNewSetting = {}",
        configuration(&db.get_configuration_by_name("BrandNewSetting"))
    ));
    {
        let all = db.get_all_configurations();
        out.line(format!("getAllConfigurations -> {}", all.len()));
        for (k, v) in &all {
            out.line(format!("  {k}={v}"));
        }
    }

    // Formats
    out.list("getFormat()", &db.get_formats(), format_model);
    out.line(format!(
        "getFormat(1080i5000) = {}",
        format_model(&db.get_format("1080i5000"))
    ));
    out.line(format!(
        "getFormat(nope) = {}",
        format_model(&db.get_format("nope"))
    ));
    out.line(format!(
        "getFormat(nope) = {}",
        format_model(&db.get_format("nope"))
    ));

    // Layout presets
    db.save_layout_preset("Morning", "panel", "{\"a\":1}");
    db.save_layout_preset("evening", "panel", "{\"b\":2}");
    db.save_layout_preset("MORNING", "panel", "{\"a\":3}");
    db.save_layout_preset("Morning", "simple", "{\"s\":1}");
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
    db.rename_layout_preset(2, "Afternoon");
    db.delete_layout_preset(3);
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

    // Open recent
    for i in 1..=12 {
        db.insert_open_recent(&format!("C:/Rundowns/show-{i}.xml"));
    }
    db.insert_open_recent("C:/Rundowns/show-12.xml");
    out.list("getOpenRecent()", &db.get_open_recent(), |s| s.clone());
    db.delete_open_recent();
    out.list("getOpenRecent()", &db.get_open_recent(), |s| s.clone());

    // Presets
    db.insert_preset(&PresetModel::new(0, "Lower third", "<items/>"));
    db.insert_preset(&PresetModel::new(0, "Bug", "<bug/>"));
    db.insert_preset(&PresetModel::new(0, "lower 100%_x", "<x/>"));
    out.list("getPreset()", &db.get_presets(), preset);
    out.line(format!(
        "getPreset(Bug) = {}",
        preset(&db.get_preset("Bug"))
    ));
    out.line(format!(
        "getPreset(none) = {}",
        preset(&db.get_preset("none"))
    ));
    out.list(
        "getPresetByFilter(lower)",
        &db.get_preset_by_filter("lower"),
        preset,
    );
    out.list(
        "getPresetByFilter(%)",
        &db.get_preset_by_filter("%"),
        preset,
    );
    out.list("getPresetByFilter()", &db.get_preset_by_filter(""), preset);
    db.delete_preset(2);
    out.list("getPreset()", &db.get_presets(), preset);

    // Lookup tables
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
    out.line(format!(
        "getTypeByValue(MOVIE) = {}",
        type_model(&db.get_type_by_value("MOVIE"))
    ));

    // OSC outputs
    db.insert_osc_output(&OscOutputModel::new(
        0,
        "Desk",
        "10.0.0.9",
        6250,
        "Lighting desk",
    ));
    out.line(format!(
        "getOscOutputByName(Desk) = {}",
        osc_output(&db.get_osc_output_by_name("Desk"))
    ));
    out.line(format!(
        "getOscOutputByAddress(10.0.0.9) = {}",
        osc_output(&db.get_osc_output_by_address("10.0.0.9"))
    ));
    out.line(format!(
        "getOscOutputByName(none) = {}",
        osc_output(&db.get_osc_output_by_name("none"))
    ));
    {
        let desk = db.get_osc_output_by_name("Desk");
        db.update_osc_output(&OscOutputModel::new(
            desk.id,
            "Desk 2",
            "10.0.0.10",
            7250,
            "",
        ));
    }
    out.list("getOscOutput()", &db.get_osc_outputs(), osc_output);
    db.delete_osc_output(db.get_osc_output_by_name("Desk 2").id);
    out.list("getOscOutput()", &db.get_osc_outputs(), osc_output);

    // GPI / GPO
    out.list("getGpiPorts()", &db.get_gpi_ports(), gpi_port);
    out.list("getGpoPorts()", &db.get_gpo_ports(), gpo_port);
    db.update_gpi_port(&GpiPortModel::new(0, false, PlayoutType::ClearChannel));
    db.update_gpo_port(&GpoPortModel::new(1, true, 250));
    out.list("getGpiPorts()", &db.get_gpi_ports(), gpi_port);
    out.list("getGpoPorts()", &db.get_gpo_ports(), gpo_port);

    // Devices
    let inserted = |r: Result<(), String>| r.err().unwrap_or_default();
    out.line(format!(
        "insertDevice(A) = [{}]",
        inserted(
            db.insert_device(
                &DeviceModel::new(
                    0,
                    "Server A",
                    "10.0.0.1",
                    5250,
                    "",
                    "",
                    "Main",
                    "2.3.0",
                    "No",
                    2,
                    "1080i5000,1080i5000",
                    1,
                    0
                )
                .with_paths("/tpl", "/media", "")
            )
        )
    ));
    out.line(format!(
        "insertDevice(B) = [{}]",
        inserted(db.insert_device(&DeviceModel::new(
            0, "Server B", "10.0.0.2", 5251, "u", "p", "", "", "Yes", 0, "", 0, 0
        )))
    ));
    out.list("getDevice()", &db.get_devices(), device);
    out.line(format!(
        "getDeviceByName(Server A) = {}",
        device(&db.get_device_by_name("Server A"))
    ));
    out.line(format!(
        "getDeviceByName(none) = {}",
        device(&db.get_device_by_name("none"))
    ));
    let id_a = db.get_device_by_name("Server A").id;
    let id_b = db.get_device_by_name("Server B").id;
    out.line(format!(
        "getDeviceById(B) = {}",
        device(&db.get_device_by_id(id_b))
    ));
    out.line(format!(
        "getDeviceByAddress(10.0.0.2) = {}",
        device(&db.get_device_by_address("10.0.0.2"))
    ));
    {
        let a = db.get_device_by_id(id_a);
        db.update_device_version(&DeviceModel::new(
            0, "", "10.0.0.1", 0, "", "", "", "2.4.0", "", 0, "", 0, 0,
        ));
        db.update_device_channels(&DeviceModel::new(
            0, "", "10.0.0.1", 0, "", "", "", "", "", 3, "", 0, 0,
        ));
        db.update_device_channel_formats(&DeviceModel::new(
            0,
            "",
            "10.0.0.1",
            0,
            "",
            "",
            "",
            "",
            "",
            0,
            "PAL,NTSC,1080p5000",
            0,
            0,
        ));
        out.line(format!(
            "getDeviceByName(Server A) = {}",
            device(&db.get_device_by_name("Server A"))
        ));
        db.update_device(
            &DeviceModel::new(
                a.id,
                "Server A1",
                a.address.clone(),
                5252,
                "x",
                "y",
                "Renamed",
                "2.4.0",
                "No",
                3,
                "PAL",
                2,
                1,
            )
            .with_paths("/t2", "/m2", "/srv"),
        );
        out.line(format!(
            "getDeviceByName(Server A) = {}",
            device(&db.get_device_by_name("Server A"))
        ));
        out.line(format!(
            "getDeviceByName(Server A1) = {}",
            device(&db.get_device_by_name("Server A1"))
        ));
    }

    // Library
    db.update_library_media(
        "10.0.0.1",
        &[],
        &[
            lib_with("AMB", "MOVIE", 1234567, Some("20260910120000")),
            lib("logo", "STILL"),
            lib_with("music/bed", "AUDIO", 99, None),
            lib("odd", "SOMETHING"),
            lib_with("CG1080i50", "MOVIE", 0, Some("")),
        ],
    );
    db.update_library_media(
        "10.0.0.2",
        &[],
        &[lib("amb", "MOVIE"), lib("Logo_2", "STILL")],
    );
    db.update_library_template(
        "10.0.0.1",
        &[],
        &[lib("lower/third", "TEMPLATE"), lib("bug", "TEMPLATE")],
    );
    db.update_library_data(
        "10.0.0.1",
        &[],
        &[lib("dataset1", "DATA"), lib("dataset2", "NOTDATA")],
    );
    out.list("getLibraryMedia()", &db.get_library_media(), library);
    out.list("getLibraryTemplate()", &db.get_library_template(), library);
    out.list("getLibraryData()", &db.get_library_data(), library);
    out.list(
        "getLibraryMediaByFilter(amb, [])",
        &db.get_library_media_by_filter("amb", &[]),
        library,
    );
    out.list(
        "getLibraryMediaByFilter(o, [10.0.0.2])",
        &db.get_library_media_by_filter("o", &addresses(&["10.0.0.2"])),
        library,
    );
    out.list(
        "getLibraryMediaByFilter(, [10.0.0.1, 10.0.0.2])",
        &db.get_library_media_by_filter("", &addresses(&["10.0.0.1", "10.0.0.2"])),
        library,
    );
    out.list(
        "getLibraryMediaByFilter(, [])",
        &db.get_library_media_by_filter("", &[]),
        library,
    );
    out.list(
        "getLibraryMediaByFilter(_, [])",
        &db.get_library_media_by_filter("_", &[]),
        library,
    );
    out.list(
        "getLibraryTemplateByFilter(third, [])",
        &db.get_library_template_by_filter("third", &[]),
        library,
    );
    out.list(
        "getLibraryTemplateByFilter(b, [10.0.0.1])",
        &db.get_library_template_by_filter("b", &addresses(&["10.0.0.1"])),
        library,
    );
    out.list(
        "getLibraryTemplateByFilter(, [10.0.0.2])",
        &db.get_library_template_by_filter("", &addresses(&["10.0.0.2"])),
        library,
    );
    out.list(
        "getLibraryDataByFilter(set, [])",
        &db.get_library_data_by_filter("set", &[]),
        library,
    );
    out.list(
        "getLibraryDataByFilter(2, [10.0.0.1])",
        &db.get_library_data_by_filter("2", &addresses(&["10.0.0.1"])),
        library,
    );
    out.list(
        "getLibraryDataByFilter(, [10.0.0.1])",
        &db.get_library_data_by_filter("", &addresses(&["10.0.0.1"])),
        library,
    );
    out.list(
        "getLibraryByDeviceId(A)",
        &db.get_library_by_device_id(id_a),
        library,
    );
    out.list(
        "getLibraryByDeviceIdAndFilter(A, )",
        &db.get_library_by_device_id_and_filter(id_a, ""),
        library,
    );
    out.list(
        "getLibraryByDeviceIdAndFilter(A, L)",
        &db.get_library_by_device_id_and_filter(id_a, "L"),
        library,
    );
    out.list(
        "getLibraryMediaByDeviceAddress(10.0.0.2)",
        &db.get_library_media_by_device_address("10.0.0.2"),
        library,
    );
    out.list(
        "getLibraryTemplateByDeviceAddress(10.0.0.1)",
        &db.get_library_template_by_device_address("10.0.0.1"),
        library,
    );
    out.list(
        "getLibraryDataByDeviceAddress(10.0.0.1)",
        &db.get_library_data_by_device_address("10.0.0.1"),
        library,
    );
    out.list(
        "getLibraryByNameAndDeviceId(logo, A)",
        &db.get_library_by_name_and_device_id("logo", id_a),
        library,
    );
    db.update_library_media_details(
        "10.0.0.1",
        &[
            lib_with("logo", "STILL", 4096, Some("20261201080000")),
            lib_with("absent", "STILL", 1, Some("x")),
        ],
    );
    db.update_library_media_details("10.0.0.1", &[]);
    out.list(
        "getLibraryByNameAndDeviceId(logo, A)",
        &db.get_library_by_name_and_device_id("logo", id_a),
        library,
    );

    // Thumbnails
    db.update_thumbnail(&ThumbnailModel::new(
        0,
        "iVBORw0KGgo=",
        "20261201",
        "256x144",
        "AMB",
        "10.0.0.1",
    ));
    db.update_thumbnail(&ThumbnailModel::new(
        0,
        "iVBORw0KGgoAAA=",
        "20261202",
        "256x144",
        "AMB",
        "10.0.0.1",
    ));
    db.update_thumbnail(&ThumbnailModel::new(
        0,
        "data-logo",
        "20261203",
        "64x64",
        "logo",
        "10.0.0.1",
    ));
    db.update_thumbnail(&ThumbnailModel::new(
        0,
        "data-none",
        "20261203",
        "64x64",
        "missing",
        "10.0.0.1",
    ));
    out.list(
        "getThumbnailByDeviceAddress(10.0.0.1)",
        &db.get_thumbnail_by_device_address("10.0.0.1"),
        thumbnail,
    );
    out.line(format!(
        "getThumbnailByNameAndDeviceName(AMB, Server A1) = {}",
        thumbnail(&db.get_thumbnail_by_name_and_device_name("AMB", "Server A1"))
    ));
    out.line(format!(
        "getThumbnailByNameAndDeviceName(AMB, none) = {}",
        thumbnail(&db.get_thumbnail_by_name_and_device_name("AMB", "none"))
    ));
    out.list("getLibraryMedia()", &db.get_library_media(), library);

    // Data rows take their thumbnail with them
    db.update_thumbnail(&ThumbnailModel::new(
        0,
        "data-thumb",
        "1",
        "1x1",
        "dataset1",
        "10.0.0.1",
    ));
    {
        let data = db.get_library_data_by_device_address("10.0.0.1");
        db.update_library_data("10.0.0.1", &data[..1], &[]);
    }
    out.list("getLibraryData()", &db.get_library_data(), library);
    out.list(
        "getThumbnailByDeviceAddress(10.0.0.1)",
        &db.get_thumbnail_by_device_address("10.0.0.1"),
        thumbnail,
    );

    db.delete_thumbnails();
    out.list(
        "getThumbnailByDeviceAddress(10.0.0.1)",
        &db.get_thumbnail_by_device_address("10.0.0.1"),
        thumbnail,
    );
    out.list("getLibraryMedia()", &db.get_library_media(), library);

    // Refresh: delete some, insert others
    {
        let media = db.get_library_media_by_device_address("10.0.0.1");
        db.update_library_media(
            "10.0.0.1",
            &[media[0].clone(), media[1].clone()],
            &[lib_with("NEWCLIP", "MOVIE", 5, Some("20261210"))],
        );
        let templates = db.get_library_template_by_device_address("10.0.0.1");
        db.update_library_template("10.0.0.1", &[templates[1].clone()], &[]);
    }
    out.list(
        "getLibraryByDeviceId(A)",
        &db.get_library_by_device_id(id_a),
        library,
    );

    // Removing a device
    db.update_thumbnail(&ThumbnailModel::new(
        0, "b-thumb", "1", "1x1", "amb", "10.0.0.2",
    ));
    db.delete_library(id_a);
    out.list(
        "getLibraryByDeviceId(A)",
        &db.get_library_by_device_id(id_a),
        library,
    );
    db.delete_device(id_b);
    out.list("getDevice()", &db.get_devices(), device);
    out.list("getLibraryMedia()", &db.get_library_media(), library);
    out.line(format!(
        "getDeviceByName(Server B) = {}",
        device(&db.get_device_by_name("Server B"))
    ));

    out.0
}

#[test]
#[cfg_attr(
    windows,
    ignore = "a new database on Windows also gets a Localhost device"
)]
fn every_call_answers_and_writes_as_the_cpp_client_does() {
    let dir = tempfile::tempdir().unwrap();
    let path = temp_db(&dir, "api.db");
    let db = Database::open(&path).unwrap();

    let mut output = init_output(&db);
    output.push_str(&api(&db));
    drop(db);

    assert_same_text(&output, &golden("api.txt"), "call script");
    assert_same_text(
        &dump_file(&path),
        &golden("api.dump"),
        "database after the call script",
    );
}
