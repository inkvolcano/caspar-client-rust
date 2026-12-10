//! `Core/Commands/StillCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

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
    pub fn new() -> Self {
        Self::default()
    }

    pub fn image_name(&self) -> &str {
        &self.image_name
    }

    pub fn transition(&self) -> &str {
        &self.transition
    }

    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    pub fn tween(&self) -> &str {
        &self.tween
    }

    pub fn direction(&self) -> &str {
        &self.direction
    }

    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    pub fn use_auto(&self) -> bool {
        self.use_auto
    }

    pub fn auto_play(&self) -> bool {
        self.auto_play
    }

    pub fn auto_loop(&self) -> bool {
        self.auto_loop
    }

    pub fn auto_loop_delay(&self) -> i32 {
        self.auto_loop_delay
    }

    pub fn set_image_name(&mut self, value: &str) {
        self.image_name = value.to_string();
        self.base.signals.emit("imageNameChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_transition(&mut self, value: &str) {
        self.transition = value.to_string();
        self.base.signals.emit("transitionChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_transition_duration(&mut self, value: i32) {
        self.transition_duration = value;
        self.base.signals.emit("transitionDurationChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_direction(&mut self, value: &str) {
        self.direction = value.to_string();
        self.base.signals.emit("directionChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_tween(&mut self, value: &str) {
        self.tween = value.to_string();
        self.base.signals.emit("tweenChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_use_auto(&mut self, value: bool) {
        self.use_auto = value;
        self.base.signals.emit("useAutoChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_auto_play(&mut self, value: bool) {
        self.auto_play = value;
        self.base.signals.emit("autoPlayChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_auto_loop(&mut self, value: bool) {
        self.auto_loop = value;
        self.base.signals.emit("autoLoopChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_auto_loop_delay(&mut self, value: i32) {
        self.auto_loop_delay = value;
        self.base.signals.emit("autoLoopDelayChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn transform(&self) -> &TransformData {
        &self.transform
    }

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
