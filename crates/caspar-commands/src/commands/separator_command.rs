//! `Core/Commands/SeparatorCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeparatorCommand {
    pub(crate) base: CommandBase,
}

impl SeparatorCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn read_own(&mut self, _pt: &Ptree) -> Result<(), PtreeError> {
        Ok(())
    }

    pub(crate) fn write_own(&self, _writer: &mut XmlWriter) {}
}
