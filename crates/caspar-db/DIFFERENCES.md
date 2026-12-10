# caspar-db: differences from the C++ client

Schema, change scripts and field-database compatibility are in `COMPATIBILITY.md`.

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). `DatabaseManager`
is `Database`; list getters are plural (`getTween` is `get_tweens`). Members with no Rust
counterpart, and why:

- `DatabaseManager::getInstance`: no global instance. `caspar_core::ClientCore` opens the
  database once and shares it as `Arc<Database>`.
- `DatabaseManager::uninitialize`: an empty function in the original. The connection closes
  when the last `Database` is dropped.

## Found by the differential test (item 169)

`tests/differential.rs` runs random call sequences through this crate and through the C++
`DatabaseManager` (`oracle/db_differential/build.sh`). What it found:

- Fixed: Add Device on a database whose Device table is missing said SQLite's "no such table";
  Qt reports "Parameter count mismatch" for any statement with placeholders that does not
  prepare, and the Settings dialog shows that text (`Stage::Bind`).
- Fixed: a thumbnail whose insert failed was linked to the id of the connection's previous
  insert; Qt's `lastInsertId()` is invalid after a failed exec, so the C++ links thumbnail 0.
- Kept: Timecode of a clip without a length. The C++ passes a null `QString` for a clip whose
  listing has no duration and fps, which SQLite stores as NULL; `LibraryModel::timecode` is a
  `String`, so the port stores `''`. Both clients read either back as an empty timecode, and no
  query tests `Timecode IS NULL`, so making the field optional across every crate is not worth it.
- Kept: a failing query with no placeholders that the C++ ran through `prepare()` (only the
  library filter queries with no filter and no devices) logs SQLite's message, where Qt logged
  "No query Unable to fetch row". Log text only; the reads return nothing on both sides.
