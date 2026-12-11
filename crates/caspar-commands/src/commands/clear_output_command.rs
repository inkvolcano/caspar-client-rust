//! `Core/Commands/ClearOutputCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `ClearOutputCommand`: the settings of a clear-output item (CLEAR of a layer or channel) in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct ClearOutputCommand {
    pub(crate) base: CommandBase,
    clear_channel: bool,
    trigger_on_next: bool,
}

impl Default for ClearOutputCommand {
    fn default() -> Self {
        ClearOutputCommand {
            base: CommandBase::default(),
            clear_channel: defaults::clear_output::DEFAULT_CLEAR_CHANNEL,
            trigger_on_next: defaults::clear_output::DEFAULT_TRIGGER_ON_NEXT,
        }
    }
}

impl ClearOutputCommand {
    /// Creates a `ClearOutputCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the whole channel is cleared, not only the layer.
    pub fn clear_channel(&self) -> bool {
        self.clear_channel
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Sets whether the whole channel is cleared, not only the layer.
    pub fn set_clear_channel(&mut self, value: bool) {
        self.clear_channel = value;
        self.base.signals.emit("clearChannelChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_clear_channel(pt.get_bool(
            "clearchannel",
            defaults::clear_output::DEFAULT_CLEAR_CHANNEL,
        ));
        self.set_trigger_on_next(pt.get_bool(
            "triggeronnext",
            defaults::clear_output::DEFAULT_TRIGGER_ON_NEXT,
        ));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("clearchannel", text::bool_text(self.clear_channel));
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
    }
}
