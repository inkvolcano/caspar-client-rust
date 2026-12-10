//! `Core/Commands/ResetCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct ResetCommand {
    pub(crate) base: CommandBase,
}

impl Default for ResetCommand {
    fn default() -> Self {
        ResetCommand {
            base: CommandBase::default(),
        }
    }
}

impl ResetCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
    }
}
