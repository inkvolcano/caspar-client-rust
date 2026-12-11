//! `Core/Commands/StopAutoLoopsCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `StopAutoLoopsCommand`: the settings of a stop-auto-loops item in a rundown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StopAutoLoopsCommand {
    pub(crate) base: CommandBase,
}

impl StopAutoLoopsCommand {
    /// Creates a `StopAutoLoopsCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, _pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, _writer: &mut XmlWriter) {}
}
