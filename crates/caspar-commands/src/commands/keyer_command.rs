//! `Core/Commands/KeyerCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `KeyerCommand`: the settings of a MIXER KEYER item in a rundown.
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
    /// Creates a `KeyerCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub fn defer(&self) -> bool {
        self.defer
    }

    /// Sets whether the MIXER change waits for a `MIXER COMMIT`.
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
        writer.write_text_element("defer", &i32::from(self.defer).to_string());
    }
}
