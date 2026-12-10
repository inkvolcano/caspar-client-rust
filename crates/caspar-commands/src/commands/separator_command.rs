//! `Core/Commands/SeparatorCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `SeparatorCommand`: the settings of a separator item in a rundown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeparatorCommand {
    pub(crate) base: CommandBase,
}

impl SeparatorCommand {
    /// Creates a `SeparatorCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, _pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, _writer: &mut XmlWriter) {}
}
