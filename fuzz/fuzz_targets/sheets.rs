//! Google Sheets data as caspar-sheets takes it in: the cache service's rows
//! (`rowsFromCacheJson`), the Sheets API's values grid (`rowsFromApiJson`),
//! a template's `window.sheetConnection` declaration, and a request to the
//! client-hosted sheet cache.
//!
//! Besides "no panic": rows written for the templates read back as the same
//! rows, with the same columns.
#![no_main]

use caspar_sheets::{cache_server, connection, rows};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for (found, _) in [
        rows::rows_from_cache_json(data),
        rows::rows_from_api_json(data),
    ] {
        let written = rows::rows_to_cache_json(&found);
        let (again, _) = rows::rows_from_cache_json(written.as_bytes());
        assert_eq!(
            again, found,
            "rows do not survive rows_to_cache_json:\n{written}"
        );
    }

    let text = String::from_utf8_lossy(data);
    let declared = connection::parse_connection_text(&text);
    let _ = declared.fields();

    let _ = cache_server::parse_request(data);
});
