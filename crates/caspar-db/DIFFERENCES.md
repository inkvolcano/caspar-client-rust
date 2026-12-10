# caspar-db: differences from the C++ client

Schema, change scripts and field-database compatibility are in `COMPATIBILITY.md`.

## Behaviour

- **Long database paths open on Windows.** `Database::open` hands SQLite a
  path of 240 characters or more in its `\\?\` form (`\\?\UNC\...` for a
  share), which SQLite passes to Windows as it is and which has no length
  limit. Qt's SQLite driver passes the path on as it is, so the C++ client
  should not be able to open such a database (not tried against its build). Checked
  by `caspar-client/tests/windows_paths` (item 132).

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). `DatabaseManager`
is `Database`; list getters are plural (`getTween` is `get_tweens`). Members with no Rust
counterpart, and why:

- `DatabaseManager::getInstance`: no global instance. `caspar_core::ClientCore` opens the
  database once and shares it as `Arc<Database>`.
- `DatabaseManager::uninitialize`: an empty function in the original. The connection closes
  when the last `Database` is dropped.

## Open Recent

- **Reopening a recent rundown logs nothing.** `insertOpenRecent` inserts the
  path and leaves a path already in the list to the table's UNIQUE
  constraint, so every reopen of a recent rundown logs `[C] Failed to execute
  sql query: INSERT INTO OpenRecent ... UNIQUE constraint failed` (C++ known
  issue 37). The port uses `INSERT OR IGNORE`: the list is the same (the path
  keeps its place), without the critical line venues report as a fault.
