//! `Core/Commands/GpiOutputCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `GpiOutputCommand`: the settings of a GPI output item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct GpiOutputCommand {
    pub(crate) base: CommandBase,
    gpo_port: i32,
    trigger_on_next: bool,
}

impl Default for GpiOutputCommand {
    fn default() -> Self {
        GpiOutputCommand {
            base: CommandBase::default(),
            gpo_port: defaults::gpi_output::DEFAULT_PORT,
            trigger_on_next: defaults::gpi_output::DEFAULT_TRIGGER_ON_NEXT,
        }
    }
}

impl GpiOutputCommand {
    /// Creates a `GpiOutputCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The GPO port.
    pub fn gpo_port(&self) -> i32 {
        self.gpo_port
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Sets the GPO port.
    pub fn set_gpo_port(&mut self, value: i32) {
        self.gpo_port = value;
        self.base.signals.emit("gpoPortChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_gpo_port(pt.get_i32("gpoport", defaults::gpi_output::DEFAULT_PORT));
        self.set_trigger_on_next(pt.get_bool(
            "triggeronnext",
            defaults::gpi_output::DEFAULT_TRIGGER_ON_NEXT,
        ));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("gpoport", &qt::number_i32(self.gpo_port));
        writer.write_text_element("triggeronnext", qt::bool_text(self.trigger_on_next));
    }
}
