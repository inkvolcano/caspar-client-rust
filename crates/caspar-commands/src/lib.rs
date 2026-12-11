//! The rundown item commands of the C++ client: `src/Core/Commands`, the
//! clone-group and trigger-bank registries, and the rundown file format they
//! are saved in.
//!
//! A command is the data behind one row of the rundown: its channel, layer,
//! delay and the properties of its type. It reads itself from, and writes
//! itself to, the rundown XML exactly as the C++ client does, so a rundown
//! saved by either client opens in the other and saves back byte for byte.
//! The XML is read with the same parser semantics as the original's Boost
//! property tree ([`ptree`]) and written as its `QXmlStreamWriter` writes
//! ([`xml_writer`]); `oracle/commands` checks both against the compiled
//! original.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod active_animation;
pub mod base;
pub mod clone_group;
pub mod command;
pub mod commands;
pub mod defaults;
pub mod item_factory;
pub mod item_types;
pub mod key_value;
pub mod ptree;
pub mod rundown_file;
pub mod rundown_xml;
pub mod signals;
pub mod text;
pub mod transform;
pub mod trigger_bank;
pub mod xml_writer;

pub use base::CommandBase;
pub use command::Command;
pub use commands::*;
pub use key_value::KeyValueModel;
pub use transform::TransformData;

/// What every command module uses.
pub(crate) mod prelude {
    pub use crate::base::CommandBase;
    pub use crate::defaults;
    pub use crate::key_value::KeyValueModel;
    pub use crate::ptree::{Ptree, PtreeError};
    pub use crate::text;
    pub use crate::transform::TransformData;
    pub use crate::xml_writer::XmlWriter;
}
