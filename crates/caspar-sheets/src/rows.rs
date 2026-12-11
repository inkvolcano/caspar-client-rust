//! Rows of a sheet, and the two shapes they arrive in.
//!
//! The cache holds rows already shaped as objects; the Sheets API hands back a
//! values grid. Both are normalised here (`SheetDataResolver::rowsFromCacheJson`,
//! `rowsFromApiJson`) so nothing downstream can tell them apart.

use caspar_common::qt_json::{self, Json, JsonObject, JsonValue};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// One row of a sheet, keyed by the header names above it. A sorted map, as the
/// original's `QMap` is; `columns` carries the sheet's own order.
pub type SheetRow = BTreeMap<String, String>;

/// Where a set of rows came from (`SheetRowsOrigin::Source`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Held in this client's memory.
    Memory,
    /// From the sheet cache service.
    Cache,
    #[default]
    /// From Google Sheets.
    Sheet,
    /// Through the proxy.
    Proxy,
}

/// `SheetRowsOrigin`: where the rows came from and when that copy was made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetRowsOrigin {
    /// Where they came from.
    pub source: Source,
    /// When the copy was made, in milliseconds since the epoch; `None` when the
    /// source could not say.
    pub cached_at_ms: Option<i64>,
    /// The columns in the order the sheet has them.
    pub columns: Vec<String>,
}

impl SheetRowsOrigin {
    /// Whether the rows are a held copy rather than a fresh read.
    pub fn is_cached(&self) -> bool {
        matches!(self.source, Source::Memory | Source::Cache)
    }

    /// How the status line names the source: cache, proxy or live.
    pub fn describe(&self) -> &'static str {
        match self.source {
            Source::Memory | Source::Cache => "cache",
            Source::Proxy => "proxy",
            Source::Sheet => "live",
        }
    }
}

/// Rows from the cache: an array of header-keyed objects. The column order is read
/// off the text of the first object, because a parsed object sorts its keys.
pub fn rows_from_cache_json(body: &[u8]) -> (Vec<SheetRow>, Vec<String>) {
    let mut rows = Vec::new();
    let mut columns = Vec::new();

    let Some(Json::Array(items)) = qt_json::document(body) else {
        return (rows, columns);
    };

    if let Some(open) = body.iter().position(|&b| b == b'{') {
        if let Some(close) = body[open..]
            .iter()
            .position(|&b| b == b'}')
            .map(|c| c + open)
        {
            if close > open {
                static KEY: OnceLock<Regex> = OnceLock::new();
                let key = KEY.get_or_init(|| Regex::new(r#""([^"]+)"(?-u:\s)*:"#).unwrap());
                let text = String::from_utf8_lossy(&body[open..close]);
                for m in key.captures_iter(&text) {
                    columns.push(m[1].to_string());
                }
            }
        }
    }

    for item in items {
        if let Json::Object(object) = item {
            rows.push(row_of(&object));
        }
    }
    (rows, columns)
}

fn row_of(object: &JsonObject) -> SheetRow {
    object
        .iter()
        .map(|(k, v)| (k.to_string(), qt_json::variant_string(v)))
        .collect()
}

/// Rows from the Sheets API: `{"values": [[headers], [cells], ...]}`. Headers that
/// are empty are skipped; a short row reads its missing cells as empty.
pub fn rows_from_api_json(body: &[u8]) -> (Vec<SheetRow>, Vec<String>) {
    let mut rows = Vec::new();
    let mut columns = Vec::new();

    let document = qt_json::parse_object(body);
    let values = document.get("values").items();
    if values.len() < 2 {
        return (rows, columns);
    }

    let headers: Vec<String> = values
        .first()
        .items()
        .iter()
        .map(qt_json::variant_string)
        .collect();
    columns.extend(headers.iter().filter(|h| !h.is_empty()).cloned());

    for line in &values[1..] {
        let cells = line.items();
        let mut row = SheetRow::new();
        for (column, header) in headers.iter().enumerate() {
            if header.is_empty() {
                continue;
            }
            let cell = cells
                .get(column)
                .map(qt_json::variant_string)
                .unwrap_or_default();
            row.insert(header.clone(), cell);
        }
        rows.push(row);
    }
    (rows, columns)
}

/// Rows written back in the shape the templates expect: an array of row objects
/// keyed by the header names, compact.
pub fn rows_to_cache_json(rows: &[SheetRow]) -> String {
    let array: Vec<Json> = rows
        .iter()
        .map(|row| {
            Json::Object(
                row.iter()
                    .map(|(k, v)| (k.clone(), Json::String(v.clone())))
                    .collect(),
            )
        })
        .collect();
    qt_json::to_compact(&Json::Array(array))
}
