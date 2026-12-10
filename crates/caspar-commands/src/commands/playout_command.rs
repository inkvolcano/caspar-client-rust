//! `Core/Commands/PlayoutCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `PlayoutCommand`: the settings of a playout-command item (an action on other items) in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayoutCommand {
    pub(crate) base: CommandBase,
    command: String,
}

impl Default for PlayoutCommand {
    fn default() -> Self {
        PlayoutCommand {
            base: CommandBase::default(),
            command: defaults::output::DEFAULT_PLAYOUT_COMMAND.to_string(),
        }
    }
}

impl PlayoutCommand {
    /// Creates a `PlayoutCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The playout command.
    pub fn playout_command(&self) -> &str {
        &self.command
    }

    /// Sets the playout command.
    pub fn set_playout_command(&mut self, value: &str) {
        self.command = value.to_string();
        self.base.signals.emit("playoutCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_playout_command(
            &pt.get_str("playoutcommand", defaults::output::DEFAULT_PLAYOUT_COMMAND),
        );
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("playoutcommand", &self.command);
    }
}
