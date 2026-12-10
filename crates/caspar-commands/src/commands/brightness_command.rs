//! `Core/Commands/BrightnessCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `BrightnessCommand`: the settings of a MIXER BRIGHTNESS item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct BrightnessCommand {
    pub(crate) base: CommandBase,
    brightness: f32,
    transition_duration: i32,
    tween: String,
    defer: bool,
}

impl Default for BrightnessCommand {
    fn default() -> Self {
        BrightnessCommand {
            base: CommandBase::default(),
            brightness: defaults::mixer::DEFAULT_BRIGHTNESS,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl BrightnessCommand {
    /// Creates a `BrightnessCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The brightness.
    pub fn brightness(&self) -> f32 {
        self.brightness
    }

    /// The transition duration, in frames.
    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    /// The tween (easing curve) of the transition.
    pub fn tween(&self) -> &str {
        &self.tween
    }

    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub fn defer(&self) -> bool {
        self.defer
    }

    /// Sets the brightness.
    pub fn set_brightness(&mut self, value: f32) {
        self.brightness = value;
        self.base.signals.emit("brightnessChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the transition duration, in frames.
    pub fn set_transition_duration(&mut self, value: i32) {
        self.transition_duration = value;
        self.base.signals.emit("transitionDurationChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the tween (easing curve) of the transition.
    pub fn set_tween(&mut self, value: &str) {
        self.tween = value.to_string();
        self.base.signals.emit("tweenChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the MIXER change waits for a `MIXER COMMIT`.
    pub fn set_defer(&mut self, value: bool) {
        self.defer = value;
        self.base.signals.emit("deferChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_brightness(pt.get_f32("brightness", defaults::mixer::DEFAULT_BRIGHTNESS));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("brightness", &qt::number_f32(self.brightness));
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", qt::bool_text(self.defer));
    }
}
