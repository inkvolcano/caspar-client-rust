//! `rows.golden`, `connection.golden` and `registry.golden`: reading sheets,
//! template declarations and project.js, against the original.

mod support;

use caspar_sheets::connection::parse_connection;
use caspar_sheets::project::{self, SheetsProject, SheetsProjectRegistry};
use caspar_sheets::rows::{rows_from_api_json, rows_from_cache_json, SheetRow};
use caspar_sheets::{Device, MemorySettings};
use support::*;

fn print_rows(rows: &[SheetRow], columns: &[String]) -> String {
    let shown: Vec<String> = columns.iter().map(|c| format!("[{}]", shows(c))).collect();
    let mut out = format!("  columns {}\n", shown.join(" "));
    for row in rows {
        // QMap order: UTF-16.
        let mut keys: Vec<&String> = row.keys().collect();
        keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        let cells: Vec<String> = keys
            .iter()
            .map(|k| format!("[{}]=[{}]", shows(k), shows(&row[*k])))
            .collect();
        out += &format!("  row {}\n", cells.join(" "));
    }
    out
}

#[test]
fn rows_are_read_from_the_cache_and_the_api_as_the_original_reads_them() {
    replay_rows("rows");
}

/// Random cases from `oracle/sheets/gen_cases.py` (item 176).
// difference: sheets/reading-json
#[test]
fn rows_are_read_from_the_cache_and_the_api_as_the_original_reads_them_on_random_cases() {
    replay_rows("random/rows");
}

fn replay_rows(mode: &str) {
    let mut out = String::new();
    for line in cases(mode) {
        let (kind, body) = line.split_once('|').unwrap();
        let body = unescape(body);
        let (rows, columns) = if kind == "cache" {
            rows_from_cache_json(&body)
        } else {
            rows_from_api_json(&body)
        };
        out += &format!("case {}\n", shows(&line));
        out += &print_rows(&rows, &columns);
    }
    assert_golden(mode, &out);
}

#[test]
fn template_declarations_are_read_as_the_original_reads_them() {
    replay_connection("connection");
}

/// Random cases from `oracle/sheets/gen_cases.py` (item 176).
#[test]
fn template_declarations_are_read_as_the_original_reads_them_on_random_cases() {
    replay_connection("random/connection");
}

fn replay_connection(mode: &str) {
    let sandbox = tempfile::tempdir().unwrap();
    let mut out = String::new();
    for (n, line) in cases(mode).iter().enumerate() {
        let file = sandbox.path().join(format!("t{n}.html"));
        std::fs::write(&file, unescape(line)).unwrap();
        let c = parse_connection(file.to_str().unwrap());
        let blocks: Vec<String> = c
            .blocks
            .iter()
            .map(|(f, n)| format!("[{}]={n}", shows(f)))
            .collect();
        out += &format!("case {}\n", shows(line));
        out += &format!(
            "  declared {} valid {} tab [{}] sets [{}] digit {} blocks {}\n",
            c.declared as i32,
            c.is_valid() as i32,
            shows(&c.tab),
            shows(&c.sets_column),
            c.sets_digit as i32,
            blocks.join(" ")
        );
    }
    assert_golden(mode, &out);
}

#[test]
fn projects_are_discovered_and_edited_as_the_original_does() {
    let dir = tempfile::tempdir().unwrap();
    // Resolved, for macOS's /var. Windows would make it a \\?\ path, in which
    // the `/` that Qt's paths are written with is not a separator.
    let sandbox = if cfg!(windows) {
        dir.path().to_string_lossy().replace('\\', "/")
    } else {
        std::fs::canonicalize(dir.path())
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    let at = |rel: &str| {
        if rel.is_empty() {
            sandbox.clone()
        } else {
            format!("{sandbox}/{rel}")
        }
    };
    let settings = MemorySettings::new();
    let mut registry = SheetsProjectRegistry::new();
    let mut out = String::new();

    for line in cases("registry") {
        let a: Vec<&str> = line.split('|').collect();
        out += &format!("case {}\n", shows(&line));
        match a[0] {
            "file" => {
                let path = at(a[1]);
                std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
                std::fs::write(&path, unescape(a[2])).unwrap();
            }
            "mkdir" => std::fs::create_dir_all(at(a[1])).unwrap(),
            "devices" => settings.set_devices(
                a[1].replace("<sandbox>", &sandbox)
                    .split(';')
                    .filter(|e| !e.is_empty())
                    .filter_map(|e| e.split_once('='))
                    .filter(|(n, _)| !n.is_empty())
                    .map(|(n, p)| Device {
                        name: n.into(),
                        template_path: p.into(),
                    })
                    .collect(),
            ),
            "discover" => {
                registry.discover(&settings);
                for p in registry.projects() {
                    out += &format!(
                        "  project [{}] folder [{}] id [{}] key [{}] device [{}] proxy [{}] local {} fingerprint [{}]\n",
                        shows(&p.name),
                        shows(&p.folder.replace(&sandbox, "<sandbox>")),
                        shows(&p.spreadsheet_id),
                        shows(&p.api_key),
                        shows(&p.device_name),
                        shows(&p.proxy_url),
                        p.uses_local_cache as i32,
                        p.key_fingerprint()
                    );
                }
            }
            "readlocal" => {
                let (value, found) = project::read_local_flag(&at(a[1]));
                out += &format!("  {} found {}\n", value as i32, found as i32);
            }
            "writelocal" => {
                let r = registry.write_local_flag(&at(a[1]), a[2] == "1");
                out += &format!(
                    "  {} [{}]\n",
                    r.is_ok() as i32,
                    shows(&r.err().unwrap_or_default().replace(&sandbox, "<sandbox>"))
                );
            }
            "readkey" => out += &format!("  [{}]\n", shows(&project::read_api_key(&at(a[1])))),
            "writekey" => {
                let r = registry.write_api_key(&at(a[1]), a[2]);
                out += &format!(
                    "  {} [{}]\n",
                    r.is_ok() as i32,
                    shows(&r.err().unwrap_or_default().replace(&sandbox, "<sandbox>"))
                );
            }
            "cat" => {
                out += &format!(
                    "  [{}]\n",
                    show(&std::fs::read(at(a[1])).unwrap_or_default())
                )
            }
            "fingerprint" => out += &format!("  [{}]\n", project::key_fingerprint(a[1])),
            "fortemplate" => {
                let p: SheetsProject = registry.project_for_template(a[1]);
                out += &format!("  [{}] valid {}\n", shows(&p.name), p.is_valid() as i32);
            }
            "byid" => {
                out += &format!(
                    "  [{}]\n",
                    shows(&registry.project_by_spreadsheet_id(a[1]).name)
                )
            }
            "byname" => {
                out += &format!(
                    "  [{}]\n",
                    shows(&registry.project_by_name(a[1]).spreadsheet_id)
                )
            }
            "templatepath" => {
                let p = project::template_file_path(&settings, a[1], a[2]);
                out += &format!("  [{}]\n", shows(&p.replace(&sandbox, "<sandbox>")));
            }
            other => panic!("unknown case {other}"),
        }
    }
    assert_golden("registry", &out);
}
