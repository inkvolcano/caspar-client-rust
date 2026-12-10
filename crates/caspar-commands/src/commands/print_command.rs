//! `Core/Commands/PrintCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `PrintCommand`: the settings of a print (channel snapshot) item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintCommand {
    pub(crate) base: CommandBase,
    output: String,
}

impl Default for PrintCommand {
    fn default() -> Self {
        PrintCommand {
            base: CommandBase::default(),
            output: defaults::print::DEFAULT_OUTPUT.to_string(),
        }
    }
}

impl PrintCommand {
    /// Creates a `PrintCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The output.
    pub fn output(&self) -> &str {
        &self.output
    }

    /// Sets the output.
    pub fn set_output(&mut self, value: &str) {
        self.output = value.to_string();
        self.base.signals.emit("outputChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_output(&pt.get_str("output", defaults::print::DEFAULT_OUTPUT));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("output", &self.output);
    }
}
