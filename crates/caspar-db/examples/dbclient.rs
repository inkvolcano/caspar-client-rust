//! One Rust client's database, driven line by line: the Rust side of
//! `oracle/two_clients_db/dbclient.cpp` (work item 291), which documents the
//! commands. `oracle/two_clients_db/scenario.py` runs it against the C++ one
//! on a single file.
//!
//! ```text
//! cargo run -p caspar-db --example dbclient -- <database file>
//! ```

use std::io::{BufRead, Write};

use caspar_db::models::ConfigurationModel;
use caspar_db::Database;

/// Prints what the crate logs the way the oracle prints qWarning/qCritical.
struct Printer;

impl log::Log for Printer {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let level = if record.level() == log::Level::Error {
            'C'
        } else {
            'W'
        };
        println!("[{level}] {}", record.args());
    }

    fn flush(&self) {}
}

fn main() {
    log::set_logger(&Printer).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    let path = std::env::args()
        .nth(1)
        .expect("usage: dbclient <database file>");
    let database = match Database::open(&path) {
        Ok(database) => database,
        Err(error) => {
            println!("[C] Unable to open database ({error})");
            return;
        }
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(&verb) = words.first() else { continue };
        match verb {
            "open" => {
                if database.initialize().is_err() {
                    println!("(the client stops here)");
                }
            }
            "get" => println!("= {}", database.get_configuration_by_name(words[1]).value),
            "disk" => {
                let value = database
                    .get_all_configurations()
                    .into_iter()
                    .find(|(name, _)| name == words[1])
                    .map(|(_, value)| value)
                    .unwrap_or_default();
                println!("= {value}");
            }
            "set" => database.update_configuration(&ConfigurationModel::new(
                0,
                words[1],
                words[2..].join(" "),
            )),
            "quit" => {
                println!(".");
                return;
            }
            other => println!("(unknown command {other})"),
        }
        for failure in database.take_write_failures() {
            println!("(the window says: {})", failure.message());
        }
        println!(".");
        let _ = out.flush();
    }
}
