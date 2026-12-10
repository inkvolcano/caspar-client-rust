//! `Core/Commands/CommitCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct CommitCommand {
    pub(crate) base: CommandBase,
}

impl Default for CommitCommand {
    fn default() -> Self {
        CommitCommand {
            base: CommandBase::default(),
        }
    }
}

impl CommitCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
    }
}
