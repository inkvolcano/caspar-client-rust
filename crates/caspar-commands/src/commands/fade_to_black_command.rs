//! `Core/Commands/FadeToBlackCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `FadeToBlackCommand`: the settings of a fade-to-black item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct FadeToBlackCommand {
    pub(crate) base: CommandBase,
    color: String,
    transition: String,
    transition_duration: i32,
    tween: String,
    direction: String,
    use_auto: bool,
    trigger_on_next: bool,
}

impl Default for FadeToBlackCommand {
    fn default() -> Self {
        FadeToBlackCommand {
            base: CommandBase::on_videolayer(
                caspar_common::global::output::DEFAULT_FLASH_VIDEOLAYER,
            ),
            color: defaults::fade_to_black::DEFAULT_COLOR.to_string(),
            transition: defaults::fade_to_black::DEFAULT_TRANSITION.to_string(),
            transition_duration: defaults::fade_to_black::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            direction: defaults::mixer::DEFAULT_DIRECTION.to_string(),
            use_auto: defaults::fade_to_black::DEFAULT_USE_AUTO,
            trigger_on_next: defaults::fade_to_black::DEFAULT_TRIGGER_ON_NEXT,
        }
    }
}

impl FadeToBlackCommand {
    /// Creates a `FadeToBlackCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The colour.
    pub fn color(&self) -> &str {
        &self.color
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

    /// Whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub fn use_auto(&self) -> bool {
        self.use_auto
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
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

    /// Sets whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub fn set_use_auto(&mut self, value: bool) {
        self.use_auto = value;
        self.base.signals.emit("useAutoChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_transition(&pt.get_str("transition", defaults::mixer::DEFAULT_TRANSITION));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_direction(&pt.get_str("direction", defaults::mixer::DEFAULT_DIRECTION));
        self.set_use_auto(pt.get_bool("useauto", defaults::fade_to_black::DEFAULT_USE_AUTO));
        self.set_trigger_on_next(pt.get_bool(
            "triggeronnext",
            defaults::fade_to_black::DEFAULT_TRIGGER_ON_NEXT,
        ));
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
    }
}
