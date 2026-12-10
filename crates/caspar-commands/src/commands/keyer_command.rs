//! `Core/Commands/KeyerCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct KeyerCommand {
    pub(crate) base: CommandBase,
    defer: bool,
}

impl Default for KeyerCommand {
    fn default() -> Self {
        KeyerCommand {
            base: CommandBase::default(),
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl KeyerCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn defer(&self) -> bool {
        self.defer
    }

    pub fn set_defer(&mut self, value: bool) {
        self.defer = value;
        self.base.signals.emit("deferChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("defer", &qt::number_bool(self.defer));
    }
}
