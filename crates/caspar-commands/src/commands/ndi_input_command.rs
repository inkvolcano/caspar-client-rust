//! `Core/Commands/NdiInputCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `NdiInputCommand`: the settings of an NDI input item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct NdiInputCommand {
    pub(crate) base: CommandBase,
    source: String,
    low_bandwidth: bool,
    transition: String,
    transition_duration: i32,
    tween: String,
    direction: String,
}

impl Default for NdiInputCommand {
    fn default() -> Self {
        NdiInputCommand {
            base: CommandBase::default(),
            source: String::new(),
            low_bandwidth: false,
            transition: defaults::mixer::DEFAULT_TRANSITION.to_string(),
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            direction: defaults::mixer::DEFAULT_DIRECTION.to_string(),
        }
    }
}

impl NdiInputCommand {
    /// Creates a `NdiInputCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The source.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Whether the low-bandwidth stream is used.
    pub fn low_bandwidth(&self) -> bool {
        self.low_bandwidth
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

    /// Sets the source.
    pub fn set_source(&mut self, value: &str) {
        self.source = value.to_string();
        self.base.signals.emit("sourceChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the low-bandwidth stream is used.
    pub fn set_low_bandwidth(&mut self, value: bool) {
        self.low_bandwidth = value;
        self.base.signals.emit("lowBandwidthChanged");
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
        self.set_source(&pt.get_str("ndisource", ""));
        self.set_low_bandwidth(pt.get_bool("lowbandwidth", false));
        self.set_transition(&pt.get_str("transition", defaults::mixer::DEFAULT_TRANSITION));
        self.set_transition_duration(
            pt.get_i32("transitionDuration", defaults::mixer::DEFAULT_DURATION),
        );
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_direction(&pt.get_str("direction", defaults::mixer::DEFAULT_DIRECTION));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("ndisource", &self.source);
        writer.write_text_element("lowbandwidth", qt::bool_text(self.low_bandwidth));
        writer.write_text_element("transition", &self.transition);
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("direction", &self.direction);
    }
}
