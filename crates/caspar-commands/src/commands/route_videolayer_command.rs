//! `Core/Commands/RouteVideolayerCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `RouteVideolayerCommand`: the settings of a video layer route item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteVideolayerCommand {
    pub(crate) base: CommandBase,
    from_channel: i32,
    from_videolayer: i32,
    output_delay: i32,
}

impl Default for RouteVideolayerCommand {
    fn default() -> Self {
        RouteVideolayerCommand {
            base: CommandBase::default(),
            from_channel: defaults::route::DEFAULT_FROM_CHANNEL,
            from_videolayer: defaults::route::DEFAULT_FROM_VIDEOLAYER,
            output_delay: defaults::route::DEFAULT_OUTPUT_DELAY,
        }
    }
}

impl RouteVideolayerCommand {
    /// Creates a `RouteVideolayerCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds it from channel.
    pub fn from_channel(&self) -> i32 {
        self.from_channel
    }

    /// Builds it from videolayer.
    pub fn from_videolayer(&self) -> i32 {
        self.from_videolayer
    }

    /// The delay before the output fires.
    pub fn output_delay(&self) -> i32 {
        self.output_delay
    }

    /// Sets the channel the route takes its picture from.
    pub fn set_from_channel(&mut self, value: i32) {
        self.from_channel = value;
        self.base.signals.emit("fromChannelChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the video layer the route takes its picture from.
    pub fn set_from_videolayer(&mut self, value: i32) {
        self.from_videolayer = value;
        self.base.signals.emit("fromVideolayerChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the delay before the output fires.
    pub fn set_output_delay(&mut self, value: i32) {
        self.output_delay = value;
        self.base.signals.emit("outputDelayChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_from_channel(pt.get_i32("fromchannel", defaults::route::DEFAULT_FROM_CHANNEL));
        self.set_from_videolayer(
            pt.get_i32("fromvideolayer", defaults::route::DEFAULT_FROM_VIDEOLAYER),
        );
        self.set_output_delay(pt.get_i32("outputdelay", defaults::route::DEFAULT_OUTPUT_DELAY));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("fromchannel", &qt::number_i32(self.from_channel));
        writer.write_text_element("fromvideolayer", &qt::number_i32(self.from_videolayer));
        writer.write_text_element("outputdelay", &qt::number_i32(self.output_delay));
    }
}
