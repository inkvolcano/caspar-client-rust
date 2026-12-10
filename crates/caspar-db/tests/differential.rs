//! Differential test (work item 169): random sequences of the calls the
//! client makes on its database, run through caspar-db and through the C++
//! client's own `DatabaseManager`, compared after every step.
//!
//! The generator below writes each sequence as a script: inserts, updates and
//! deletes across every table the client writes, reads through the settings,
//! device and format caches, preset and library lookups with awkward LIKE
//! filters, and now and then another hand changing the file behind the
//! manager's back (a duplicate setting row, a renamed table), so cache
//! staleness and error paths are compared too. Both sides start from a new
//! database made by `initialize()`.
//!
//! `oracle/db_differential/build.sh <client>` runs the scripts through the C++
//! manager and keeps its transcripts in `tests/differential/<seed>.txt`:
//! for every call, what a read answered and a sha256 of the whole database
//! after a write. This test replays the same scripts in Rust and must print
//! the same, so ordinary CI holds the port to the C++ client without Qt.
//!
//! The same script also runs live: `DB_DIFF_ORACLE=<db_differential binary>
//! DB_DIFF_SEEDS=<n> cargo test -p caspar-db --test differential --
//! --ignored live_random_sequences` tries `n` new seeds against the C++ binary
//! and, on a difference, runs the sequence again printing whole databases, so
//! the failure shows the rows that differ.

use std::path::{Path, PathBuf};
use std::process::Command;

use caspar_db::*;
use sha2::{Digest, Sha256};

mod support;

/// The fixed sequences that the transcripts cover.
const SEEDS: std::ops::Range<u64> = 1..41;
/// Calls per sequence.
const STEPS: usize = 90;

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/differential")
}

// --- random numbers -------------------------------------------------------------
//
// SplitMix64: tiny, and the same sequence on every platform and Rust version,
// which the committed transcripts depend on.

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

// --- the script -----------------------------------------------------------------
//
// One call per line, fields separated by tabs. In a field, \\ \t \n \r stand
// for themselves and a lone ~ is a null QString (oracle/reverse's format,
// with read calls added). oracle/db_differential/db_differential.cpp reads it.

fn esc(field: &str) -> String {
    let mut out = String::new();
    for c in field.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    if out == "~" {
        out = "\\~".into();
    }
    out
}

fn unesc(field: &str) -> Option<String> {
    if field == "~" {
        return None;
    }
    let mut out = String::new();
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    Some(out)
}

#[derive(Default)]
struct Script(String);

impl Script {
    fn op(&mut self, name: &str, fields: &[String]) {
        self.0.push_str(name);
        for f in fields {
            self.0.push('\t');
            self.0.push_str(&esc(f));
        }
        self.0.push('\n');
    }

    /// A library call: `address`, `deletes`, then nine fields per model. Only
    /// the timestamp (the ninth) can be a null QString, as in `LibraryModel`.
    fn library(&mut self, name: &str, fields: &[String]) {
        self.0.push_str(name);
        for (i, f) in fields.iter().enumerate() {
            self.0.push('\t');
            if i >= 2 && (i - 2) % 9 == 8 && f == "~" {
                self.0.push('~');
            } else {
                self.0.push_str(&esc(f));
            }
        }
        self.0.push('\n');
    }
}

fn s(v: &str) -> String {
    v.to_string()
}

// Small pools, so calls collide: the same names in different case, LIKE's
// own characters, quotes, separators, non-ASCII text and empty strings.
const NAMES: &[&str] = &[
    "AMB",
    "amb",
    "Amb",
    "Bühne/intro",
    "BÜHNE/INTRO",
    "it's 100% live",
    "logo",
    "CG1080i50",
    "lower/third",
    "a_b",
    "axb",
    "a%b",
    "back\\slash",
    "",
    " spaced ",
    "演播室",
    "🎬 clip",
    // Right to left, emoji sequences, combining marks (item 276): stored and
    // read back unit for unit, sorted and filtered as SQLite does.
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd}/\u{5e2}\u{5d5}\u{5dc}\u{5dd}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} 12",
    "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} \u{1f1f3}\u{1f1f1}",
    "caf\u{e9}",
    "cafe\u{301}",
    "CAFE\u{301}",
    "tab\tname",
    "line\nbreak",
    "~",
    "\"dq\"",
];
const CONFIG_NAMES: &[&str] = &[
    "DatabaseVersion",
    "FontSize",
    "fontsize",
    "Theme",
    "StoreThumbnailsInDatabase",
    "ShowLastAction",
    "RundownRepository",
    "New",
    "Quote'Name",
    "",
    "Ü",
    "~",
];
const CONFIG_VALUES: &[&str] = &[
    "true",
    "false",
    "",
    "12",
    "~",
    "x\ny",
    "Bühne — 演播室 🎬",
    "\u{202e}\u{5d0}\u{5d1} \u{1f44d}\u{1f3fd}\u{200d} e\u{301}\u{302}",
    "it's \"q\"",
    "C:\\Users\\Öffentlich\\cache",
    " ",
];
const ADDRESSES: &[&str] = &[
    "10.1.0.1",
    "10.1.0.2",
    "truck.local",
    "TRUCK.local",
    "",
    "10.1.0.1 ",
    "::1",
];
const DEVICE_NAMES: &[&str] = &["Main", "main", "Backup", "Ü-Wagen", "Main 'A'", "", "~"];
const TYPES: &[&str] = &[
    "MOVIE", "STILL", "AUDIO", "TEMPLATE", "DATA", "COLOR", "", "movie",
];
const FILTERS: &[&str] = &[
    "", "a", "A", "%", "_", "a_b", "a%", "\\", "ü", "Ü", "intro", "'", "AMB", "*", " ",
];
const SCOPES: &[&str] = &["panel", "simple", "Panel", ""];
const LAYOUT_NAMES: &[&str] = &["Morning", "morning", "Tmp", "Ü", "ü", "", "it's"];
const LAYOUT_DATA: &[&str] = &["{}", "{\"Library\":\"1\"}", "", "x\ty"];
const TIMESTAMPS: &[&str] = &["~", "", "20250101120000", "20261210061500", "garbage"];
const FORMATS: &[&str] = &["1080i5000", "720p5000", "PAL", "", "1080I5000", "nope"];
const VERSIONS: &[&str] = &["", "2.4.0 a5e0f4c Stable", "2.3.3", "~"];
const SHADOWS: &[&str] = &["No", "Yes", ""];
const PATHS: &[&str] = &[
    "/shows/a.xml",
    "/shows/b.xml",
    "C:\\Shows\\Bühne.xml",
    "/shows/it's.xml",
    "",
    "/SHOWS/A.XML",
];
const OSC_NAMES: &[&str] = &["Lights", "lights", "Audio", "", "Ü"];
const PRESET_VALUES: &[&str] = &[
    "<items/>",
    "<?xml version=\"1.0\"?>\n<items>\n  <item/>\n</items>\n",
    "",
    "x",
];
const THUMB_DATA: &[&str] = &["iVBORw0KGgo=", "iVBORw0KGgp=", "", "~"];
const SIZES: &[&str] = &["64x36", "128x72", ""];

// Changes another hand might make to the same file. Each succeeds or fails
// the same way on both sides; the transcript only says which.
const SQL: &[&str] = &[
    "UPDATE Configuration SET Value = 'external' WHERE Name = 'FontSize'",
    "INSERT INTO Configuration (Name, Value) VALUES ('FontSize', 'duplicate')",
    "INSERT INTO Configuration (Name, Value) VALUES ('Theme', NULL)",
    "DELETE FROM Configuration WHERE Name = 'Theme'",
    "UPDATE Device SET Name = 'Main' WHERE Id = 1",
    "UPDATE Device SET Address = NULL WHERE Id = 2",
    "INSERT INTO Library (Name, DeviceId, TypeId, ThumbnailId, Timecode, Size, Timestamp) VALUES ('raw', 1, 1, NULL, NULL, NULL, NULL)",
    "INSERT INTO Library (Name, DeviceId, TypeId, ThumbnailId, Timecode, Size, Timestamp) VALUES ('raw tpl', 2, 5, 0, '', '12', 7)",
    "UPDATE Library SET ThumbnailId = 999 WHERE Id = 1",
    "DELETE FROM Thumbnail WHERE Id = 1",
    "INSERT INTO Preset (Name, Value) VALUES (NULL, NULL)",
    "UPDATE Format SET Width = 1 WHERE Name = 'PAL'",
    "INSERT INTO OpenRecent (Value) VALUES ('/shows/raw.xml')",
];
// A table renamed away and back: every call on it fails meanwhile.
const RENAMABLE: &[&str] = &["Preset", "Device", "Library", "Thumbnail", "LayoutPreset"];

fn id(rng: &mut Rng) -> String {
    rng.int(-1, 14).to_string()
}

fn device_fields(rng: &mut Rng) -> Vec<String> {
    vec![
        id(rng),
        s(rng.pick(DEVICE_NAMES)),
        s(rng.pick(ADDRESSES)),
        rng.pick(&["5250", "5251", "0", "-1", "65536"]).into(),
        s(rng.pick(&["", "admin"])),
        s(rng.pick(&["", "s3cr;et\t"])),
        s(rng.pick(&["", "Studio 1", "OB\nvan"])),
        s(rng.pick(VERSIONS)),
        s(rng.pick(SHADOWS)),
        rng.int(0, 4).to_string(),
        s(rng.pick(FORMATS)),
        rng.int(0, 3).to_string(),
        rng.int(0, 3).to_string(),
        s(rng.pick(&["", "C:/server/template"])),
        s(rng.pick(&["", "C:/server/media"])),
        s(rng.pick(&["", "C:\\server\\casparcg.exe"])),
    ]
}

fn library_fields(rng: &mut Rng) -> Vec<String> {
    vec![
        id(rng),
        s(rng.pick(NAMES)),
        s(rng.pick(NAMES)),
        s(rng.pick(DEVICE_NAMES)),
        s(rng.pick(TYPES)),
        rng.int(-1, 3).to_string(),
        // Never a null timecode: see DIFFERENCES.md, "Timecode of a clip
        // without a length".
        s(rng.pick(&["", "00:00:10:00"])),
        rng.pick(&["-1", "0", "6445960", "9223372036854775807"])
            .into(),
        s(rng.pick(TIMESTAMPS)),
    ]
}

/// One random sequence of calls.
fn script(seed: u64, steps: usize) -> String {
    let mut rng = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x169);
    let mut out = Script::default();
    out.0.push_str(&format!(
        "# caspar-db differential sequence, seed {seed} (crates/caspar-db/tests/differential.rs)\n"
    ));
    let mut renamed: Option<&str> = None;

    // A start every sequence shares, so later calls find rows to hit.
    for _ in 0..3 {
        let mut d = device_fields(&mut rng);
        d[2] = s(ADDRESSES[rng.below(3)]);
        out.op("device-insert", &d);
    }

    for _ in 0..steps {
        let op = rng.below(100);
        match op {
            // Settings and the cache in front of them.
            0..=7 => out.op(
                "config",
                &[s(rng.pick(CONFIG_NAMES)), s(rng.pick(CONFIG_VALUES))],
            ),
            8..=13 => out.op("get-config", &[s(rng.pick(CONFIG_NAMES))]),
            14 => out.op("all-config", &[]),
            15 => out.op("get-format", &[s(rng.pick(FORMATS))]),
            // Devices.
            16..=18 => out.op("device-insert", &device_fields(&mut rng)),
            19 => out.op("device-update", &device_fields(&mut rng)),
            20 => out.op("device-version", &device_fields(&mut rng)),
            21 => out.op("device-channels", &device_fields(&mut rng)),
            22 => out.op("device-channel-formats", &device_fields(&mut rng)),
            23 => out.op("device-delete", &[id(&mut rng)]),
            24 => out.op("devices", &[]),
            25 => out.op("device-id", &[id(&mut rng)]),
            26 | 27 => out.op("device-name", &[s(rng.pick(DEVICE_NAMES))]),
            28 => out.op("device-address", &[s(rng.pick(ADDRESSES))]),
            // Library refreshes and lookups.
            29..=36 => {
                let kind = rng.pick(&[
                    "library-media",
                    "library-media",
                    "library-template",
                    "library-data",
                    "library-details",
                ]);
                let deletes = if kind == "library-details" {
                    0
                } else {
                    rng.below(3)
                };
                let inserts = rng.below(5);
                let mut fields = vec![s(rng.pick(ADDRESSES)), deletes.to_string()];
                for _ in 0..deletes + inserts {
                    fields.extend(library_fields(&mut rng));
                }
                out.library(kind, &fields);
            }
            37 => out.op("library-delete", &[id(&mut rng)]),
            38 => out.op(rng.pick(&["lib-media", "lib-template", "lib-data"]), &[]),
            39..=41 => {
                let mut fields = vec![s(rng.pick(FILTERS))];
                for _ in 0..rng.below(4) {
                    fields.push(s(rng.pick(ADDRESSES)));
                }
                out.op(
                    rng.pick(&["lib-media-filter", "lib-template-filter", "lib-data-filter"]),
                    &fields,
                );
            }
            42 => out.op("lib-device", &[id(&mut rng)]),
            43 => out.op("lib-device-filter", &[id(&mut rng), s(rng.pick(FILTERS))]),
            44 => out.op(
                rng.pick(&[
                    "lib-media-address",
                    "lib-template-address",
                    "lib-data-address",
                ]),
                &[s(rng.pick(ADDRESSES))],
            ),
            45 => out.op("lib-name-device", &[s(rng.pick(NAMES)), id(&mut rng)]),
            46 => out.op("type-by-value", &[s(rng.pick(TYPES))]),
            // Thumbnails.
            // ThumbnailModel fields are never null in the client: a literal ~.
            47..=50 => out.op(
                "thumbnail",
                &[
                    id(&mut rng),
                    s(rng.pick(THUMB_DATA)),
                    s(rng.pick(TIMESTAMPS)),
                    s(rng.pick(SIZES)),
                    s(rng.pick(NAMES)),
                    s(rng.pick(ADDRESSES)),
                ],
            ),
            51 => out.op("thumbnails-delete", &[]),
            52 => out.op("thumbs-address", &[s(rng.pick(ADDRESSES))]),
            53 => out.op(
                "thumb-name-device",
                &[s(rng.pick(NAMES)), s(rng.pick(DEVICE_NAMES))],
            ),
            // Presets.
            54..=57 => out.op(
                "preset-insert",
                &[s(rng.pick(NAMES)), s(rng.pick(PRESET_VALUES))],
            ),
            58 => out.op("preset-delete", &[id(&mut rng)]),
            59 => out.op("presets", &[]),
            60 => out.op("preset", &[s(rng.pick(NAMES))]),
            61 | 62 => out.op("preset-filter", &[s(rng.pick(FILTERS))]),
            // Layout presets.
            63..=65 => out.op(
                "layout-save",
                &[
                    s(rng.pick(LAYOUT_NAMES)),
                    s(rng.pick(SCOPES)),
                    s(rng.pick(LAYOUT_DATA)),
                ],
            ),
            66 => out.op("layout-rename", &[id(&mut rng), s(rng.pick(LAYOUT_NAMES))]),
            67 => out.op("layout-delete", &[id(&mut rng)]),
            68 => out.op("layouts", &[s(rng.pick(SCOPES))]),
            // Open Recent.
            69..=72 => {
                let path = if rng.chance(50) {
                    format!("/shows/rundown-{}.xml", rng.below(14))
                } else {
                    s(rng.pick(PATHS))
                };
                out.op("recent-insert", &[path]);
            }
            73 => out.op("recent-clear", &[]),
            74 | 75 => out.op("recent", &[]),
            // OSC outputs.
            76..=78 => {
                let name = if op == 76 { "osc-insert" } else { "osc-update" };
                out.op(
                    name,
                    &[
                        id(&mut rng),
                        s(rng.pick(OSC_NAMES)),
                        s(rng.pick(ADDRESSES)),
                        rng.pick(&["8000", "9000", "0", "-5"]).into(),
                        s(rng.pick(&["", "grandMA", "Ü"])),
                    ],
                );
            }
            79 => out.op("osc-delete", &[id(&mut rng)]),
            80 => out.op("osc", &[]),
            81 => {
                let pool = if rng.chance(50) { OSC_NAMES } else { ADDRESSES };
                out.op(rng.pick(&["osc-name", "osc-address"]), &[s(rng.pick(pool))]);
            }
            // GPI and GPO.
            82 | 83 => {
                let action = PlayoutType::ALL[rng.below(PlayoutType::ALL.len())];
                out.op(
                    "gpi",
                    &[
                        rng.int(-1, 9).to_string(),
                        rng.below(2).to_string(),
                        s(action.as_str()),
                    ],
                );
            }
            84 => out.op(
                "gpo",
                &[
                    rng.int(-1, 9).to_string(),
                    rng.below(2).to_string(),
                    rng.pick(&["0", "250", "1000", "-1"]).into(),
                ],
            ),
            85 => out.op(rng.pick(&["gpi-ports", "gpo-ports"]), &[]),
            // Another hand on the file.
            86..=89 => out.op("sql", &[s(rng.pick(SQL))]),
            90 => match renamed.take() {
                Some(table) => out.op(
                    "sql",
                    &[format!("ALTER TABLE {table}Gone RENAME TO {table}")],
                ),
                None if rng.chance(50) => {
                    let table = rng.pick(RENAMABLE);
                    renamed = Some(table);
                    out.op(
                        "sql",
                        &[format!("ALTER TABLE {table} RENAME TO {table}Gone")],
                    );
                }
                None => out.op("all-config", &[]),
            },
            // Reads of everything, as at start.
            _ => out.op(
                rng.pick(&["get-config", "device-name", "preset", "layouts"]),
                &[s(rng.pick(&["FontSize", "Main", "AMB", "panel"]))],
            ),
        }
    }
    out.0
}

// --- running it through caspar-db -------------------------------------------------

fn int(field: &str) -> i32 {
    // QString::toInt: 0 for anything that is not a whole number in range.
    field.parse().unwrap_or(0)
}

fn long(field: &str) -> i64 {
    field.parse().unwrap_or(0)
}

fn device_from(f: &[Option<String>]) -> DeviceModel {
    let t = |i: usize| f[i].clone().unwrap_or_default();
    DeviceModel::new(
        int(&t(0)),
        t(1),
        t(2),
        int(&t(3)),
        t(4),
        t(5),
        t(6),
        t(7),
        t(8),
        int(&t(9)),
        t(10),
        int(&t(11)),
        int(&t(12)),
    )
    .with_paths(t(13), t(14), t(15))
}

fn library_from(f: &[Option<String>]) -> LibraryModel {
    let t = |i: usize| f[i].clone().unwrap_or_default();
    LibraryModel::new(int(&t(0)), t(1), t(2), t(3), t(4), int(&t(5)), t(6))
        .with_details(long(&t(7)), f[8].clone())
}

/// One transcript line, escaped as the C++ side escapes it.
fn esc_line(line: &str) -> String {
    line.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The dump both sides take: the same SQL, through each side's engine.
fn dump_lines(db: &Database) -> Vec<String> {
    db.with_connection(|conn| {
        let mut lines = Vec::new();
        let mut tables = Vec::new();
        let mut objects = conn
            .prepare(
                "SELECT type, name, tbl_name, quote(sql) FROM sqlite_master ORDER BY type, name",
            )
            .unwrap();
        let rows = objects
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .unwrap();
        for row in rows {
            let (kind, name, table, sql) = row.unwrap();
            lines.push(format!("{kind} {name} on {table}: {sql}"));
            if kind == "table" {
                tables.push(name);
            }
        }
        for table in tables {
            lines.push(format!("[{table}]"));
            let mut info = conn
                .prepare(&format!("PRAGMA table_info({})", quote_ident(&table)))
                .unwrap();
            let mut cols = vec!["quote(rowid)".to_string()];
            let names = info.query_map([], |r| r.get::<_, String>(1)).unwrap();
            for name in names {
                cols.push(format!("quote({})", quote_ident(&name.unwrap())));
            }
            let mut rows = conn
                .prepare(&format!(
                    "SELECT {} FROM {} ORDER BY rowid",
                    cols.join(", "),
                    quote_ident(&table)
                ))
                .unwrap();
            let n = cols.len();
            let mut rows = rows.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let values: Vec<String> =
                    (0..n).map(|i| row.get::<_, String>(i).unwrap()).collect();
                lines.push(values.join(" | "));
            }
        }
        lines
    })
}

struct Transcript {
    text: String,
    full: bool,
}

impl Transcript {
    fn raw(&mut self, line: &str) {
        self.text.push_str(line);
        self.text.push('\n');
    }

    fn emit(&mut self, line: &str) {
        self.raw(&esc_line(line));
    }

    fn list<T>(&mut self, label: &str, models: &[T], show: impl Fn(&T) -> String) {
        self.emit(&format!("{label} -> {}", models.len()));
        for m in models {
            self.emit(&format!("  {}", show(m)));
        }
    }

    fn dump(&mut self, db: &Database) {
        let lines = dump_lines(db);
        if self.full {
            for l in &lines {
                self.emit(&format!("  {l}"));
            }
            return;
        }
        let mut all = String::new();
        for l in &lines {
            all.push_str(&esc_line(l));
            all.push('\n');
        }
        let hash = Sha256::digest(all.as_bytes());
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        self.emit(&format!("db {hex}"));
    }
}

/// The transcript caspar-db gives for `script`, as db_differential prints it.
fn run_rust(script: &str) -> String {
    use support::*;

    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(dir.path().join("run.db")).unwrap();
    db.initialize().unwrap();
    let mut t = Transcript {
        text: String::new(),
        full: false,
    };
    t.raw("initialize");
    t.dump(&db);

    let mut n = 0;
    for line in script.split('\n') {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "!full" {
            t.full = true;
            continue;
        }
        let mut parts = line.split('\t');
        let op = parts.next().unwrap();
        let f: Vec<Option<String>> = parts.map(unesc).collect();
        let a = |i: usize| f[i].clone().unwrap_or_default();
        n += 1;
        t.raw(&format!("[{n}] {op}"));
        let mut writes = true;
        match op {
            "config" => db.update_configuration(&ConfigurationModel::new(0, a(0), a(1))),
            "device-insert" => {
                let error = db.insert_device(&device_from(&f)).err().unwrap_or_default();
                t.emit(&format!("insertDevice -> {error}"));
            }
            "device-update" => db.update_device(&device_from(&f)),
            "device-version" => db.update_device_version(&device_from(&f)),
            "device-channels" => db.update_device_channels(&device_from(&f)),
            "device-channel-formats" => db.update_device_channel_formats(&device_from(&f)),
            "device-delete" => db.delete_device(int(&a(0))),
            "library-media" | "library-template" | "library-data" | "library-details" => {
                let address = a(0);
                let deletes = int(&a(1)).max(0) as usize;
                let models: Vec<LibraryModel> = f[2..]
                    .chunks(9)
                    .filter(|c| c.len() == 9)
                    .map(library_from)
                    .collect();
                let (delete, insert) = models.split_at(deletes.min(models.len()));
                match op {
                    "library-media" => db.update_library_media(&address, delete, insert),
                    "library-template" => db.update_library_template(&address, delete, insert),
                    "library-data" => db.update_library_data(&address, delete, insert),
                    _ => db.update_library_media_details(&address, insert),
                }
            }
            "library-delete" => db.delete_library(int(&a(0))),
            "thumbnail" => db.update_thumbnail(&ThumbnailModel::new(
                int(&a(0)),
                a(1),
                a(2),
                a(3),
                a(4),
                a(5),
            )),
            "thumbnails-delete" => db.delete_thumbnails(),
            "preset-insert" => db.insert_preset(&PresetModel::new(0, a(0), a(1))),
            "preset-delete" => db.delete_preset(int(&a(0))),
            "layout-save" => db.save_layout_preset(&a(0), &a(1), &a(2)),
            "layout-rename" => db.rename_layout_preset(int(&a(0)), &a(1)),
            "layout-delete" => db.delete_layout_preset(int(&a(0))),
            "recent-insert" => db.insert_open_recent(&a(0)),
            "recent-clear" => db.delete_open_recent(),
            "osc-insert" => {
                db.insert_osc_output(&OscOutputModel::new(0, a(1), a(2), int(&a(3)), a(4)))
            }
            "osc-update" => db.update_osc_output(&OscOutputModel::new(
                int(&a(0)),
                a(1),
                a(2),
                int(&a(3)),
                a(4),
            )),
            "osc-delete" => db.delete_osc_output(int(&a(0))),
            "gpi" => db.update_gpi_port(&GpiPortModel::new(
                int(&a(0)),
                a(1) == "1",
                PlayoutType::from_name(&a(2)).unwrap(),
            )),
            "gpo" => db.update_gpo_port(&GpoPortModel::new(int(&a(0)), a(1) == "1", int(&a(2)))),
            "sql" => {
                let ok = db.with_connection(|c| c.execute_batch(&a(0)).is_ok());
                t.emit(if ok { "sql -> ok" } else { "sql -> failed" });
            }
            _ => {
                writes = false;
                match op {
                    "get-config" => t.emit(&configuration(&db.get_configuration_by_name(&a(0)))),
                    "all-config" => {
                        let all = db.get_all_configurations();
                        t.emit(&format!("getAllConfigurations -> {}", all.len()));
                        for (k, v) in &all {
                            t.emit(&format!("  {k}={v}"));
                        }
                    }
                    "get-format" => t.emit(&format_model(&db.get_format(&a(0)))),
                    "layouts" => t.list(
                        "getLayoutPresets",
                        &db.get_layout_presets(&a(0)),
                        layout_preset,
                    ),
                    "recent" => t.list("getOpenRecent", &db.get_open_recent(), |s| s.clone()),
                    "presets" => t.list("getPreset", &db.get_presets(), preset),
                    "preset" => t.emit(&preset(&db.get_preset(&a(0)))),
                    "preset-filter" => {
                        t.list("getPresetByFilter", &db.get_preset_by_filter(&a(0)), preset)
                    }
                    "osc" => t.list("getOscOutput", &db.get_osc_outputs(), osc_output),
                    "osc-name" => t.emit(&osc_output(&db.get_osc_output_by_name(&a(0)))),
                    "osc-address" => t.emit(&osc_output(&db.get_osc_output_by_address(&a(0)))),
                    "gpi-ports" => t.list("getGpiPorts", &db.get_gpi_ports(), gpi_port),
                    "gpo-ports" => t.list("getGpoPorts", &db.get_gpo_ports(), gpo_port),
                    "type-by-value" => t.emit(&type_model(&db.get_type_by_value(&a(0)))),
                    "devices" => t.list("getDevice", &db.get_devices(), device),
                    "device-id" => t.emit(&device(&db.get_device_by_id(int(&a(0))))),
                    "device-name" => t.emit(&device(&db.get_device_by_name(&a(0)))),
                    "device-address" => t.emit(&device(&db.get_device_by_address(&a(0)))),
                    "lib-media" => t.list("getLibraryMedia", &db.get_library_media(), library),
                    "lib-template" => {
                        t.list("getLibraryTemplate", &db.get_library_template(), library)
                    }
                    "lib-data" => t.list("getLibraryData", &db.get_library_data(), library),
                    "lib-media-filter" | "lib-template-filter" | "lib-data-filter" => {
                        let devices: Vec<String> = (1..f.len()).map(a).collect();
                        let (label, rows) = match op {
                            "lib-media-filter" => (
                                "getLibraryMediaByFilter",
                                db.get_library_media_by_filter(&a(0), &devices),
                            ),
                            "lib-template-filter" => (
                                "getLibraryTemplateByFilter",
                                db.get_library_template_by_filter(&a(0), &devices),
                            ),
                            _ => (
                                "getLibraryDataByFilter",
                                db.get_library_data_by_filter(&a(0), &devices),
                            ),
                        };
                        t.list(label, &rows, library);
                    }
                    "lib-device" => t.list(
                        "getLibraryByDeviceId",
                        &db.get_library_by_device_id(int(&a(0))),
                        library,
                    ),
                    "lib-device-filter" => t.list(
                        "getLibraryByDeviceIdAndFilter",
                        &db.get_library_by_device_id_and_filter(int(&a(0)), &a(1)),
                        library,
                    ),
                    "lib-media-address" => t.list(
                        "getLibraryMediaByDeviceAddress",
                        &db.get_library_media_by_device_address(&a(0)),
                        library,
                    ),
                    "lib-template-address" => t.list(
                        "getLibraryTemplateByDeviceAddress",
                        &db.get_library_template_by_device_address(&a(0)),
                        library,
                    ),
                    "lib-data-address" => t.list(
                        "getLibraryDataByDeviceAddress",
                        &db.get_library_data_by_device_address(&a(0)),
                        library,
                    ),
                    "lib-name-device" => t.list(
                        "getLibraryByNameAndDeviceId",
                        &db.get_library_by_name_and_device_id(&a(0), int(&a(1))),
                        library,
                    ),
                    "thumbs-address" => t.list(
                        "getThumbnailByDeviceAddress",
                        &db.get_thumbnail_by_device_address(&a(0)),
                        thumbnail,
                    ),
                    "thumb-name-device" => t.emit(&thumbnail(
                        &db.get_thumbnail_by_name_and_device_name(&a(0), &a(1)),
                    )),
                    other => panic!("unknown op {other}"),
                }
            }
        }
        if writes {
            t.dump(&db);
        }
    }
    t.text
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The first line where two transcripts part, with the call it belongs to.
fn first_difference(ours: &str, theirs: &str) -> Option<String> {
    let mut call = "initialize";
    let (a, b): (Vec<&str>, Vec<&str>) = (ours.lines().collect(), theirs.lines().collect());
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied(), b.get(i).copied());
        if x != y {
            return Some(format!(
                "line {} (in call `{call}`):\n  Rust: {}\n  C++:  {}",
                i + 1,
                x.unwrap_or("<end>"),
                y.unwrap_or("<end>")
            ));
        }
        if let Some(l) = x.filter(|l| l.starts_with('[')) {
            call = l;
        }
    }
    None
}

fn script_line(script: &str, call: usize) -> &str {
    script
        .split('\n')
        .filter(|l| !l.is_empty() && !l.starts_with('#') && *l != "!full")
        .nth(call - 1)
        .unwrap_or("")
}

#[test]
#[cfg_attr(
    windows,
    ignore = "a new database on Windows also gets a Localhost device"
)]
// difference: db/kept-failing-query-no-placeholders-c
fn random_sequences_match_the_cpp_database_manager() {
    let mut checked = 0;
    for seed in SEEDS {
        let path = golden_dir().join(format!("{seed:03}.txt"));
        let golden = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "{}: {e} (run oracle/db_differential/build.sh)",
                path.display()
            )
        });
        let (header, theirs) = golden.split_once('\n').unwrap();
        let script = script(seed, STEPS);
        assert_eq!(
            header,
            format!("# script sha256 {}", sha256_hex(&script)),
            "seed {seed}: the generator changed; run oracle/db_differential/build.sh"
        );
        let ours = run_rust(&script);
        if let Some(diff) = first_difference(&ours, theirs) {
            let call = diff
                .split("call `[")
                .nth(1)
                .and_then(|r| r.split(']').next())
                .and_then(|n| n.parse::<usize>().ok());
            panic!(
                "seed {seed} differs from the C++ client at {diff}\n  script line: {}",
                call.map(|c| script_line(&script, c)).unwrap_or("")
            );
        }
        checked += theirs.lines().filter(|l| l.starts_with('[')).count();
    }
    assert!(checked >= SEEDS.count() * STEPS);
}

#[test]
fn the_generator_covers_every_call() {
    let mut all = String::new();
    for seed in SEEDS {
        all.push_str(&script(seed, STEPS));
    }
    let ops: std::collections::BTreeSet<&str> = all
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split('\t').next())
        .collect();
    for op in [
        "config",
        "get-config",
        "all-config",
        "get-format",
        "device-insert",
        "device-update",
        "device-version",
        "device-channels",
        "device-channel-formats",
        "device-delete",
        "devices",
        "device-id",
        "device-name",
        "device-address",
        "library-media",
        "library-template",
        "library-data",
        "library-details",
        "library-delete",
        "lib-media",
        "lib-template",
        "lib-data",
        "lib-media-filter",
        "lib-template-filter",
        "lib-data-filter",
        "lib-device",
        "lib-device-filter",
        "lib-media-address",
        "lib-template-address",
        "lib-data-address",
        "lib-name-device",
        "type-by-value",
        "thumbnail",
        "thumbnails-delete",
        "thumbs-address",
        "thumb-name-device",
        "preset-insert",
        "preset-delete",
        "presets",
        "preset",
        "preset-filter",
        "layout-save",
        "layout-rename",
        "layout-delete",
        "layouts",
        "recent-insert",
        "recent-clear",
        "recent",
        "osc-insert",
        "osc-update",
        "osc-delete",
        "osc",
        "osc-name",
        "osc-address",
        "gpi",
        "gpo",
        "gpi-ports",
        "gpo-ports",
        "sql",
    ] {
        assert!(ops.contains(op), "no sequence calls {op}");
    }
    for table in RENAMABLE {
        assert!(
            all.contains(&format!("ALTER TABLE {table} RENAME TO")),
            "no sequence renames {table}"
        );
    }
}

/// Writes the fixed scripts for the oracle (`DB_DIFF_WRITE_SCRIPTS=<dir>`).
#[test]
#[ignore = "run by oracle/db_differential/build.sh"]
fn write_the_scripts() {
    let dir = PathBuf::from(std::env::var("DB_DIFF_WRITE_SCRIPTS").expect("DB_DIFF_WRITE_SCRIPTS"));
    std::fs::create_dir_all(&dir).unwrap();
    for seed in SEEDS {
        std::fs::write(dir.join(format!("{seed:03}.txt")), script(seed, STEPS)).unwrap();
    }
}

fn run_cpp(oracle: &str, script: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let script_path = dir.path().join("script.txt");
    std::fs::write(&script_path, script).unwrap();
    let output = Command::new(oracle)
        .arg(dir.path().join("run.db"))
        .arg(&script_path)
        .env("QT_QPA_PLATFORM", "offscreen")
        .output()
        .unwrap_or_else(|e| panic!("{oracle}: {e}"));
    String::from_utf8(output.stdout).unwrap()
}

/// New random sequences against the C++ binary (`DB_DIFF_ORACLE`, `DB_DIFF_SEEDS`).
#[test]
#[ignore = "needs the C++ oracle: oracle/db_differential/build.sh <client> <n>"]
fn live_random_sequences() {
    let oracle = std::env::var("DB_DIFF_ORACLE").expect("DB_DIFF_ORACLE");
    let count: u64 = std::env::var("DB_DIFF_SEEDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(200);
    let start = std::env::var("DB_DIFF_FIRST_SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    let steps: usize = std::env::var("DB_DIFF_STEPS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(STEPS * 2);
    println!("live: seeds {start}..+{count}, {steps} calls each");
    for seed in start..start + count {
        let script = script(seed, steps);
        let ours = run_rust(&script);
        let theirs = run_cpp(&oracle, &script);
        if let Some(diff) = first_difference(&ours, &theirs) {
            let full = format!("!full\n{script}");
            let (ours, theirs) = (run_rust(&full), run_cpp(&oracle, &full));
            let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/db-differential");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("script.txt"), &script).unwrap();
            std::fs::write(out.join("rust.txt"), &ours).unwrap();
            std::fs::write(out.join("cpp.txt"), &theirs).unwrap();
            panic!(
                "seed {seed} differs: {diff}\nfull dumps: {}\n{}",
                out.display(),
                first_difference(&ours, &theirs).unwrap_or_default()
            );
        }
    }
}

// --- differences the random sequences found ---------------------------------------

// difference: db/fixed-add-device-database-whose-device
/// Seed 25: Add Device on a database whose Device table is gone. Qt's
/// `prepare()` fails and `exec()` reports only "Parameter count mismatch",
/// which is what the C++ Settings dialog shows ("Failed to add device to
/// database."). The port said SQLite's "no such table" instead.
#[test]
fn add_device_without_a_device_table_fails_as_qt_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(dir.path().join("t.db")).unwrap();
    db.initialize().unwrap();
    db.with_connection(|c| c.execute_batch("ALTER TABLE Device RENAME TO DeviceGone"))
        .unwrap();
    let error = db
        .insert_device(&DeviceModel::new(
            0, "Main", "10.1.0.1", 5250, "", "", "", "", "No", 0, "", 0, 0,
        ))
        .unwrap_err();
    assert_eq!(error, "Parameter count mismatch");
}

// difference: db/fixed-thumbnail-whose-insert-failed-linked
/// A live seed: a thumbnail for a row that has none, while the Thumbnail
/// table is gone. The insert fails, Qt's `lastInsertId()` is then invalid, and
/// the C++ client links the row to thumbnail 0. The port linked it to the id
/// of the connection's previous insert, a row of some other table.
#[test]
fn a_failed_thumbnail_insert_links_no_thumbnail() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(dir.path().join("t.db")).unwrap();
    db.initialize().unwrap();
    db.insert_device(&DeviceModel::new(
        0, "Main", "10.1.0.1", 5250, "", "", "", "", "No", 0, "", 0, 0,
    ))
    .unwrap();
    db.update_library_media(
        "10.1.0.1",
        &[],
        &[LibraryModel::new(0, "AMB", "AMB", "Main", "MOVIE", 0, "")],
    );
    db.insert_preset(&PresetModel::new(0, "p", "x"));
    db.with_connection(|c| c.execute_batch("ALTER TABLE Thumbnail RENAME TO ThumbnailGone"))
        .unwrap();
    db.update_thumbnail(&ThumbnailModel::new(0, "d", "t", "s", "AMB", "10.1.0.1"));
    assert_eq!(db.get_library_media()[0].thumbnail_id, 0);
}
