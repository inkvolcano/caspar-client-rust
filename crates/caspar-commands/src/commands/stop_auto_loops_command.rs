//! `Core/Commands/StopAutoLoopsCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct StopAutoLoopsCommand {
    pub(crate) base: CommandBase,
}

impl Default for StopAutoLoopsCommand {
    fn default() -> Self {
        StopAutoLoopsCommand {
            base: CommandBase::default(),
        }
    }
}

impl StopAutoLoopsCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
    }
}
