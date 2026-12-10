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
