//! `Core/Commands/StillCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `StillCommand`: the settings of a still (image) item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct StillCommand {
    pub(crate) base: CommandBase,
    image_name: String,
    transition: String,
    transition_duration: i32,
    tween: String,
    direction: String,
    trigger_on_next: bool,
    use_auto: bool,
    auto_play: bool,
    auto_loop: bool,
    auto_loop_delay: i32,
    transform: TransformData,
}

impl Default for StillCommand {
    fn default() -> Self {
        StillCommand {
            base: CommandBase::default(),
            image_name: defaults::still::DEFAULT_NAME.to_string(),
            transition: defaults::mixer::DEFAULT_TRANSITION.to_string(),
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            direction: defaults::mixer::DEFAULT_DIRECTION.to_string(),
            trigger_on_next: defaults::still::DEFAULT_TRIGGER_ON_NEXT,
            use_auto: defaults::still::DEFAULT_USE_AUTO,
            auto_play: false,
            auto_loop: defaults::still::DEFAULT_AUTO_LOOP,
            auto_loop_delay: defaults::still::DEFAULT_AUTO_LOOP_DELAY,
            transform: TransformData::default(),
        }
    }
}

impl StillCommand {
    /// Creates a `StillCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The image file name.
    pub fn image_name(&self) -> &str {
        &self.image_name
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

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub fn use_auto(&self) -> bool {
        self.use_auto
    }

    /// Whether the next item plays when this one ends.
    pub fn auto_play(&self) -> bool {
        self.auto_play
    }

    /// Whether the item loops by itself.
    pub fn auto_loop(&self) -> bool {
        self.auto_loop
    }

    /// The seconds between automatic loops.
    pub fn auto_loop_delay(&self) -> i32 {
        self.auto_loop_delay
    }

    /// Sets the image file name.
    pub fn set_image_name(&mut self, value: &str) {
        self.image_name = value.to_string();
        self.base.signals.emit("imageNameChanged");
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

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub fn set_use_auto(&mut self, value: bool) {
        self.use_auto = value;
        self.base.signals.emit("useAutoChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the next item plays when this one ends.
    pub fn set_auto_play(&mut self, value: bool) {
        self.auto_play = value;
        self.base.signals.emit("autoPlayChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item loops by itself.
    pub fn set_auto_loop(&mut self, value: bool) {
        self.auto_loop = value;
        self.base.signals.emit("autoLoopChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the seconds between automatic loops.
    pub fn set_auto_loop_delay(&mut self, value: i32) {
        self.auto_loop_delay = value;
        self.base.signals.emit("autoLoopDelayChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// The MIXER transform applied when the item goes to air.
    pub fn transform(&self) -> &TransformData {
        &self.transform
    }

    /// The MIXER transform applied when the item goes to air, for changing.
    pub fn transform_mut(&mut self) -> &mut TransformData {
        &mut self.transform
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_transition(&pt.get_str("transition", defaults::mixer::DEFAULT_TRANSITION));
        self.set_transition_duration(
            pt.get_i32("transitionDuration", defaults::mixer::DEFAULT_DURATION),
        );
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_direction(&pt.get_str("direction", defaults::mixer::DEFAULT_DIRECTION));
        self.set_use_auto(pt.get_bool("useauto", defaults::still::DEFAULT_USE_AUTO));
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::still::DEFAULT_TRIGGER_ON_NEXT),
        );
        self.set_auto_play(pt.get_bool("autoplay", defaults::still::DEFAULT_AUTO_PLAY));
        self.set_auto_loop_delay(
            pt.get_i32("autoloopdelay", defaults::still::DEFAULT_AUTO_LOOP_DELAY),
        );
        self.set_auto_loop(pt.get_bool("autoloop", defaults::still::DEFAULT_AUTO_LOOP));
        if let Some(transform) = pt.child("transform") {
            self.transform.read_properties(transform)?;
        }
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("transition", &self.transition);
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("direction", &self.direction);
        writer.write_text_element("useauto", qt::bool_text(self.use_auto));
        writer.write_text_element("triggeronnext", qt::bool_text(self.trigger_on_next));
        writer.write_text_element("autoplay", qt::bool_text(self.auto_play));
        writer.write_text_element("autoloop", qt::bool_text(self.auto_loop));
        writer.write_text_element("autoloopdelay", &qt::number_i32(self.auto_loop_delay));
        self.transform.write_properties(writer);
    }
}
