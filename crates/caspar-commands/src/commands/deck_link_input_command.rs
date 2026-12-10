//! `Core/Commands/DeckLinkInputCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `DeckLinkInputCommand`: the settings of a DeckLink input item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct DeckLinkInputCommand {
    pub(crate) base: CommandBase,
    device: i32,
    format: String,
    transition: String,
    transition_duration: i32,
    tween: String,
    direction: String,
}

impl Default for DeckLinkInputCommand {
    fn default() -> Self {
        DeckLinkInputCommand {
            base: CommandBase::default(),
            device: defaults::deck_link_input::DEFAULT_DEVICE,
            format: defaults::deck_link_input::DEFAULT_FORMAT.to_string(),
            transition: defaults::mixer::DEFAULT_TRANSITION.to_string(),
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            direction: defaults::mixer::DEFAULT_DIRECTION.to_string(),
        }
    }
}

impl DeckLinkInputCommand {
    /// Creates a `DeckLinkInputCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The DeckLink device number.
    pub fn device(&self) -> i32 {
        self.device
    }

    /// The format.
    pub fn format(&self) -> &str {
        &self.format
    }

    /// The transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub fn transition(&self) -> &str {
        &self.transition
    }

    /// The transition duration, in frames.
    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    /// The tween (easing curve) of the transition.
    pub fn tween(&self) -> &str {
        &self.tween
    }

    /// The transition direction (`LEFT` or `RIGHT`).
    pub fn direction(&self) -> &str {
        &self.direction
    }

    /// Sets the DeckLink device number.
    pub fn set_device(&mut self, value: i32) {
        self.device = value;
        self.base.signals.emit("deviceChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the format.
    pub fn set_format(&mut self, value: &str) {
        self.format = value.to_string();
        self.base.signals.emit("formatChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub fn set_transition(&mut self, value: &str) {
        self.transition = value.to_string();
        self.base.signals.emit("transitionChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the transition duration, in frames.
    pub fn set_transition_duration(&mut self, value: i32) {
        self.transition_duration = value;
        self.base.signals.emit("transitionDurationChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the transition direction (`LEFT` or `RIGHT`).
    pub fn set_direction(&mut self, value: &str) {
        self.direction = value.to_string();
        self.base.signals.emit("directionChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the tween (easing curve) of the transition.
    pub fn set_tween(&mut self, value: &str) {
        self.tween = value.to_string();
        self.base.signals.emit("tweenChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_device(pt.get_i32("device", defaults::deck_link_input::DEFAULT_DEVICE));
        self.set_format(&pt.get_str("format", defaults::deck_link_input::DEFAULT_FORMAT));
        self.set_transition(&pt.get_str("transition", defaults::mixer::DEFAULT_TRANSITION));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_direction(&pt.get_str("direction", defaults::mixer::DEFAULT_DIRECTION));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("device", &qt::number_i32(self.device));
        writer.write_text_element("format", &self.format);
        writer.write_text_element("transition", &self.transition);
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("direction", &self.direction);
    }
}
