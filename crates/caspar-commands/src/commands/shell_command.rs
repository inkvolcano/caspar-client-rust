//! `Core/Commands/ShellCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `ShellCommand`: the settings of a shell-command item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct ShellCommand {
    pub(crate) base: CommandBase,
    command_line: String,
    working_directory: String,
    trigger_on_next: bool,
    wait_for_finish: bool,
    timeout: i32,
}

impl Default for ShellCommand {
    fn default() -> Self {
        ShellCommand {
            base: CommandBase::default(),
            command_line: String::new(),
            working_directory: String::new(),
            trigger_on_next: false,
            wait_for_finish: false,
            timeout: 10,
        }
    }
}

impl ShellCommand {
    /// Creates a `ShellCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The command line.
    pub fn command_line(&self) -> &str {
        &self.command_line
    }

    /// The working directory.
    pub fn working_directory(&self) -> &str {
        &self.working_directory
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Whether it waits for the command to finish.
    pub fn wait_for_finish(&self) -> bool {
        self.wait_for_finish
    }

    /// Seconds to wait for the program.
    pub fn timeout(&self) -> i32 {
        self.timeout
    }

    /// Sets the command line.
    pub fn set_command_line(&mut self, value: &str) {
        self.command_line = value.to_string();
        self.base.signals.emit("commandLineChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the working directory.
    pub fn set_working_directory(&mut self, value: &str) {
        self.working_directory = value.to_string();
        self.base.signals.emit("workingDirectoryChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether it waits for the command to finish.
    pub fn set_wait_for_finish(&mut self, value: bool) {
        self.wait_for_finish = value;
        self.base.signals.emit("waitForFinishChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// A wait with no ceiling is a frozen client, so there is always one:
    /// clamped to 1..=300 seconds.
    pub fn set_timeout(&mut self, timeout: i32) {
        self.timeout = timeout.clamp(1, 300);
        self.base.signals.emit("timeoutChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_command_line(&pt.get_str("commandline", ""));
        self.set_working_directory(&pt.get_str("workingdirectory", ""));
        self.set_trigger_on_next(pt.get_bool("triggeronnext", false));
        self.set_wait_for_finish(pt.get_bool("waitforfinish", false));
        self.set_timeout(pt.get_i32("timeout", 10));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("commandline", &self.command_line);
        writer.write_text_element("workingdirectory", &self.working_directory);
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
        writer.write_text_element("waitforfinish", text::bool_text(self.wait_for_finish));
        writer.write_text_element("timeout", &self.timeout.to_string());
    }
}
