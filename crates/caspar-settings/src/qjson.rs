//! JSON as Qt reads and writes it, through `caspar_common::qt_json` (a port of
//! Qt 6.4's `qjsonparser.cpp` / `qjsonwriter.cpp`), so the tree has one Qt JSON.

pub use caspar_common::qt_json::{parse, to_compact, Json, JsonObject, JsonValue};
