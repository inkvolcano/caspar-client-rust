//! `Core/Commands/SeparatorCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct SeparatorCommand {
    pub(crate) base: CommandBase,
}

impl Default for SeparatorCommand {
    fn default() -> Self {
        SeparatorCommand {
            base: CommandBase::default(),
        }
    }
}

impl SeparatorCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
    }
}
