//! The Inspector panel (`src/Widgets/Inspector`): every section of the
//! per-item property editor, the panel that shows the ones the selected item
//! uses, Simple Mode's inspector, `InspectorUndo`, `KeyValueDialog` and
//! `DialogPosition`.
//!
//! The panel never reaches into the rest of the client: it reads and writes
//! item properties and asks for lists through [`host::InspectorHost`], and it
//! sends what happened as [`host::InspectorEvent`]s. `mock::MockHost` (feature `mock`) is an
//! in-memory host for the example and the tests.
//!
//! ```text
//! cargo run -p caspar-panel-inspector --example inspector
//! ```
//!
//! Deliberate differences from the original are in `DIFFERENCES.md`.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod command_props;
pub mod dialog_position;
pub mod form;
pub mod host;
pub mod invoke;
pub mod key_value_dialog;
#[cfg(any(test, feature = "mock"))]
pub mod mock;
pub mod output;
pub mod panel;
pub mod section;
pub mod sections;
pub mod simple_inspector;
pub mod template;
pub mod template_logic;
pub mod transform_section;
pub mod undo;
pub mod widget_values;
