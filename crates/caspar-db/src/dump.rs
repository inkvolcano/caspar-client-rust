//! A plain-text picture of a whole database, for comparing two of them.
//!
//! Every schema object with its SQL, then every row of every table in rowid
//! order, each value tagged with its storage class so `5` and `'5'` differ.

use std::fmt::Write;

use rusqlite::types::ValueRef;
use rusqlite::Connection;

/// Dumps `conn`. Deterministic: the same database gives the same text.
pub fn dump(conn: &Connection) -> rusqlite::Result<String> {
    let mut out = String::new();

    let mut objects =
        conn.prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name")?;
    let objects: Vec<(String, String, String, Option<String>)> = objects
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;

    for (kind, name, table, sql) in &objects {
        let _ = writeln!(
            out,
            "{kind} {name} on {table}: {}",
            sql.as_deref().unwrap_or("NULL")
        );
    }

    for (kind, name, _, _) in &objects {
        if kind != "table" {
            continue;
        }
        let _ = writeln!(out, "\n[{name}]");
        let quoted = name.replace('"', "\"\"");
        let mut rows =
            conn.prepare(&format!("SELECT rowid, * FROM \"{quoted}\" ORDER BY rowid"))?;
        let columns = rows.column_count();
        let mut rows = rows.raw_query();
        while let Some(row) = rows.next()? {
            let mut line = String::new();
            for i in 0..columns {
                if i > 0 {
                    line.push_str(" | ");
                }
                match row.get_ref(i)? {
                    ValueRef::Null => line.push_str("NULL"),
                    ValueRef::Integer(v) => {
                        let _ = write!(line, "{v}");
                    }
                    ValueRef::Real(v) => {
                        let _ = write!(line, "r{v:?}");
                    }
                    ValueRef::Text(t) => {
                        let _ = write!(line, "{:?}", String::from_utf8_lossy(t));
                    }
                    ValueRef::Blob(b) => {
                        line.push_str("x'");
                        for byte in b {
                            let _ = write!(line, "{byte:02x}");
                        }
                        line.push('\'');
                    }
                }
            }
            let _ = writeln!(out, "{line}");
        }
    }
    Ok(out)
}
