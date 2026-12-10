//! `Core/Commands/CommitCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `CommitCommand`: the settings of a MIXER COMMIT item in a rundown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CommitCommand {
    pub(crate) base: CommandBase,
}

impl CommitCommand {
    /// Creates a `CommitCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, _pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, _writer: &mut XmlWriter) {}
}
