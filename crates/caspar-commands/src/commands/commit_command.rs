//! `Core/Commands/CommitCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CommitCommand {
    pub(crate) base: CommandBase,
}

impl CommitCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, _pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, _writer: &mut XmlWriter) {}
}
