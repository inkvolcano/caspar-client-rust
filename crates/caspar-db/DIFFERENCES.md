# caspar-db: differences from the C++ client

Schema, change scripts and field-database compatibility are in `COMPATIBILITY.md`.

## Behaviour

- **Long database paths open on Windows.** `Database::open` hands SQLite a
  path of 240 characters or more in its `\\?\` form (`\\?\UNC\...` for a
  share), which SQLite passes to Windows as it is and which has no length
  limit. Qt's SQLite driver passes the path on as it is, so the C++ client
  should not be able to open such a database (not tried against its build). Checked
  by `caspar-client/tests/windows_paths` (item 132). <!-- difference: db/long-database-paths-open-windows -->
- **A failed query while creating or upgrading the database does not end the
  client.** The original calls `qFatal("Failed to execute sql query: %s, Error:
  %s")` there (DatabaseManager.cpp:96, 104, 115, 132, 187, 198) and the process
  aborts. The port writes the same text at error level (`[C]`), rolls the
  failed script back, and `Database::initialize` returns the error, which the
  window shows on its status bar (caspar-core's `open_database`). Kept for now
  so a damaged or locked database cannot take a show off air; open with nick
  (docs/decisions-for-nick.md). <!-- difference: db/failed-setup-query-is-not-fatal -->
- **A new database says `DurationUnit = Milliseconds`, and a database with
  no `DurationUnit` counts durations in milliseconds everywhere.**
  `Schema.sql` has no `DurationUnit` row (change script 232 adds it, and a
  new database runs no scripts), so in the original a new install showed a
  row's Duration, group totals and the Duration column in frames while the
  scheduler played it in milliseconds (known issue 59). nick decided to fix
  both clients (decision Q12): `create_database` writes the row after
  `Schema.sql`, and the row texts, the timing bar and the Inspector's unit
  button take only `Frames` as frames, as the scheduler always did. An
  existing database that never chose a unit now shows milliseconds where it
  showed frames; nothing changes on air. <!-- difference: db/missing-duration-unit-means-milliseconds -->

- **A change the database file refused is shown, and a failed COMMIT is undone.**
  When another client or program holds the file longer than the 5 s busy timeout (or the
  file is read-only, full or damaged), the C++ client logs the failed statement and carries
  on; a COMMIT that times out (another connection still reading) is not even logged, and
  its transaction stays open: the change sits in the cache as if saved, and the open
  transaction keeps SQLite's PENDING lock, so another client can neither write nor read the
  file until this client's next write commits it (or loses it, at quit). The port logs the
  same lines, also logs the failed COMMIT, rolls it back and reads the caches again, and
  hands every such failure to the window (`Database::take_write_failures`), which puts it on
  the status bar. A change script whose COMMIT is undone stops the upgrade there (the
  original's open transaction was committed with the next script's, so its upgrade still
  completed; carrying on here would stamp a later version over the undone script), and the
  next start runs it again; a new database whose schema is undone, and a new device, fail
  the same way (`tests/upgrade_next_to_a_reader.rs`). Shown by `oracle/two_clients_db`
  (work item 291, `COMPATIBILITY.md`).
  <!-- difference: db/failed-commit-rolled-back-shown -->

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). `DatabaseManager`
is `Database`; list getters are plural (`getTween` is `get_tweens`). Members with no Rust
counterpart, and why:

- `DatabaseManager::getInstance`: no global instance. `caspar_core::ClientCore` opens the
  database once and shares it as `Arc<Database>`. <!-- difference: db/databasemanager-getinstance-no-global-instance-caspar -->
- `DatabaseManager::uninitialize`: an empty function in the original. The connection closes
  when the last `Database` is dropped. <!-- difference: db/databasemanager-uninitialize-empty-function-original-connection -->

## Open Recent

- **Reopening a recent rundown logs nothing.** `insertOpenRecent` inserts the
  path and leaves a path already in the list to the table's UNIQUE
  constraint, so every reopen of a recent rundown logs `[C] Failed to execute
  sql query: INSERT INTO OpenRecent ... UNIQUE constraint failed` (C++ known
  issue 40). The port uses `INSERT OR IGNORE`: the list is the same (the path
  keeps its place), without the critical line venues report as a fault. <!-- difference: db/reopening-recent-rundown-logs-nothing -->

## Found by the differential test (item 169)

`tests/differential.rs` runs random call sequences through this crate and through the C++
`DatabaseManager` (`oracle/db_differential/build.sh`). What it found:

- Fixed: Add Device on a database whose Device table is missing said SQLite's "no such table";
  Qt reports "Parameter count mismatch" for any statement with placeholders that does not
  prepare, and the Settings dialog shows that text (`Stage::Bind`). <!-- difference: db/fixed-add-device-database-whose-device -->
- Fixed: a thumbnail whose insert failed was linked to the id of the connection's previous
  insert; Qt's `lastInsertId()` is invalid after a failed exec, so the C++ links thumbnail 0. <!-- difference: db/fixed-thumbnail-whose-insert-failed-linked -->
- Kept: Timecode of a clip without a length. The C++ passes a null `QString` for a clip whose
  listing has no duration and fps, which SQLite stores as NULL; `LibraryModel::timecode` is a
  `String`, so the port stores `''`. Both clients read either back as an empty timecode, and no
  query tests `Timecode IS NULL`, so making the field optional across every crate is not worth it. <!-- difference: db/kept-timecode-clip-without-length-c -->
- Kept: a failing query with no placeholders that the C++ ran through `prepare()` (only the
  library filter queries with no filter and no devices) logs SQLite's message, where Qt logged
  "No query Unable to fetch row". Log text only; the reads return nothing on both sides. <!-- difference: db/kept-failing-query-no-placeholders-c -->
