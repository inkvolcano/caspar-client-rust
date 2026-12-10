//! `Core/Commands/RotationCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `RotationCommand`: the settings of a MIXER ROTATION item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct RotationCommand {
    pub(crate) base: CommandBase,
    rotation: f32,
    transition_duration: i32,
    tween: String,
    trigger_on_next: bool,
    defer: bool,
}

impl Default for RotationCommand {
    fn default() -> Self {
        RotationCommand {
            base: CommandBase::default(),
            rotation: defaults::mixer::DEFAULT_ROTATION,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            trigger_on_next: defaults::rotation::DEFAULT_TRIGGER_ON_NEXT,
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl RotationCommand {
    /// Creates a `RotationCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The rotation, in degrees.
    pub fn rotation(&self) -> f32 {
        self.rotation
    }

    /// The transition duration, in frames.
    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    /// The tween (easing curve) of the transition.
    pub fn tween(&self) -> &str {
        &self.tween
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub fn defer(&self) -> bool {
        self.defer
    }

    /// Sets the rotation, in degrees.
    pub fn set_rotation(&mut self, value: f32) {
        self.rotation = value;
        self.base.signals.emit("rotationChanged");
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

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the MIXER change waits for a `MIXER COMMIT`.
    pub fn set_defer(&mut self, value: bool) {
        self.defer = value;
        self.base.signals.emit("deferChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_rotation(pt.get_f32("rotation", defaults::mixer::DEFAULT_ROTATION));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::rotation::DEFAULT_TRIGGER_ON_NEXT),
        );
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("rotation", &qt::number_f32(self.rotation));
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", qt::bool_text(self.defer));
        writer.write_text_element("triggeronnext", qt::bool_text(self.trigger_on_next));
    }
}
