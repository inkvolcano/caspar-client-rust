//! `Core/Commands/CustomCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `CustomCommand`: the settings of a custom-command item (free AMCP per action) in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomCommand {
    pub(crate) base: CommandBase,
    stop_command: String,
    play_command: String,
    load_command: String,
    pause_command: String,
    next_command: String,
    update_command: String,
    invoke_command: String,
    preview_command: String,
    clear_command: String,
    clear_videolayer_command: String,
    clear_channel_command: String,
    trigger_on_next: bool,
}

impl Default for CustomCommand {
    fn default() -> Self {
        CustomCommand {
            base: CommandBase::default(),
            stop_command: String::new(),
            play_command: String::new(),
            load_command: String::new(),
            pause_command: String::new(),
            next_command: String::new(),
            update_command: String::new(),
            invoke_command: String::new(),
            preview_command: String::new(),
            clear_command: String::new(),
            clear_videolayer_command: String::new(),
            clear_channel_command: String::new(),
            trigger_on_next: defaults::custom::DEFAULT_TRIGGER_ON_NEXT,
        }
    }
}

impl CustomCommand {
    /// Creates a `CustomCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The stop command.
    pub fn stop_command(&self) -> &str {
        &self.stop_command
    }

    /// The play command.
    pub fn play_command(&self) -> &str {
        &self.play_command
    }

    /// The load command.
    pub fn load_command(&self) -> &str {
        &self.load_command
    }

    /// The pause command.
    pub fn pause_command(&self) -> &str {
        &self.pause_command
    }

    /// The next command.
    pub fn next_command(&self) -> &str {
        &self.next_command
    }

    /// The update command.
    pub fn update_command(&self) -> &str {
        &self.update_command
    }

    /// The invoke command.
    pub fn invoke_command(&self) -> &str {
        &self.invoke_command
    }

    /// The preview command.
    pub fn preview_command(&self) -> &str {
        &self.preview_command
    }

    /// The clear command.
    pub fn clear_command(&self) -> &str {
        &self.clear_command
    }

    /// The clear videolayer command.
    pub fn clear_videolayer_command(&self) -> &str {
        &self.clear_videolayer_command
    }

    /// The clear channel command.
    pub fn clear_channel_command(&self) -> &str {
        &self.clear_channel_command
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Sets the stop command.
    pub fn set_stop_command(&mut self, value: &str) {
        self.stop_command = value.to_string();
        self.base.signals.emit("stopCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the play command.
    pub fn set_play_command(&mut self, value: &str) {
        self.play_command = value.to_string();
        self.base.signals.emit("playCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the load command.
    pub fn set_load_command(&mut self, value: &str) {
        self.load_command = value.to_string();
        self.base.signals.emit("loadCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the pause command.
    pub fn set_pause_command(&mut self, value: &str) {
        self.pause_command = value.to_string();
        self.base.signals.emit("pauseCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the next command.
    pub fn set_next_command(&mut self, value: &str) {
        self.next_command = value.to_string();
        self.base.signals.emit("nextCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the update command.
    pub fn set_update_command(&mut self, value: &str) {
        self.update_command = value.to_string();
        self.base.signals.emit("updateCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the invoke command.
    pub fn set_invoke_command(&mut self, value: &str) {
        self.invoke_command = value.to_string();
        self.base.signals.emit("invokeCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the preview command.
    pub fn set_preview_command(&mut self, value: &str) {
        self.preview_command = value.to_string();
        self.base.signals.emit("previewCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the clear command.
    pub fn set_clear_command(&mut self, value: &str) {
        self.clear_command = value.to_string();
        self.base.signals.emit("clearCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the clear videolayer command.
    pub fn set_clear_videolayer_command(&mut self, value: &str) {
        self.clear_videolayer_command = value.to_string();
        self.base.signals.emit("clearVideolayerCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the clear channel command.
    pub fn set_clear_channel_command(&mut self, value: &str) {
        self.clear_channel_command = value.to_string();
        self.base.signals.emit("clearChannelCommandChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_stop_command(&pt.get_str("stopCommand", ""));
        self.set_play_command(&pt.get_str("playCommand", ""));
        self.set_load_command(&pt.get_str("loadCommand", ""));
        self.set_pause_command(&pt.get_str("pauseCommand", ""));
        self.set_next_command(&pt.get_str("nextCommand", ""));
        self.set_update_command(&pt.get_str("updateCommand", ""));
        self.set_invoke_command(&pt.get_str("invokeCommand", ""));
        self.set_preview_command(&pt.get_str("previewCommand", ""));
        self.set_clear_command(&pt.get_str("clearCommand", ""));
        self.set_clear_videolayer_command(&pt.get_str("clearVideolayerCommand", ""));
        self.set_clear_channel_command(&pt.get_str("clearChannelCommand", ""));
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::custom::DEFAULT_TRIGGER_ON_NEXT),
        );
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("stopCommand", &self.stop_command);
        writer.write_text_element("playCommand", &self.play_command);
        writer.write_text_element("loadCommand", &self.load_command);
        writer.write_text_element("pauseCommand", &self.pause_command);
        writer.write_text_element("nextCommand", &self.next_command);
        writer.write_text_element("updateCommand", &self.update_command);
        writer.write_text_element("invokeCommand", &self.invoke_command);
        writer.write_text_element("previewCommand", &self.preview_command);
        writer.write_text_element("clearCommand", &self.clear_command);
        writer.write_text_element("clearVideolayerCommand", &self.clear_videolayer_command);
        writer.write_text_element("clearChannelCommand", &self.clear_channel_command);
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
    }
}
