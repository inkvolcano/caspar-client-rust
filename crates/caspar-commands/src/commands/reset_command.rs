//! `Core/Commands/ResetCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `ResetCommand`: the settings of a MIXER CLEAR (reset) item in a rundown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResetCommand {
    pub(crate) base: CommandBase,
}

impl ResetCommand {
    /// Creates a `ResetCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, _pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, _writer: &mut XmlWriter) {}
}
