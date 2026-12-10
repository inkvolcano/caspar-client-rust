//! `Core/Commands/HtmlCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct HtmlCommand {
    pub(crate) base: CommandBase,
    url: String,
    transition: String,
    transition_duration: i32,
    tween: String,
    direction: String,
    freeze_on_load: bool,
    trigger_on_next: bool,
    use_auto: bool,
    transform: TransformData,
}

impl Default for HtmlCommand {
    fn default() -> Self {
        HtmlCommand {
            base: CommandBase::default(),
            url: defaults::html::DEFAULT_URL.to_string(),
            transition: defaults::mixer::DEFAULT_TRANSITION.to_string(),
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            direction: defaults::mixer::DEFAULT_DIRECTION.to_string(),
            freeze_on_load: defaults::html::DEFAULT_FREEZE_ON_LOAD,
            trigger_on_next: defaults::html::DEFAULT_TRIGGER_ON_NEXT,
            use_auto: defaults::html::DEFAULT_USE_AUTO,
            transform: TransformData::default(),
        }
    }
}

impl HtmlCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn url(&self) -> &str {
        &self.url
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

    pub fn freeze_on_load(&self) -> bool {
        self.freeze_on_load
    }

    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    pub fn use_auto(&self) -> bool {
        self.use_auto
    }

    pub fn set_url(&mut self, value: &str) {
        self.url = value.to_string();
        self.base.signals.emit("urlChanged");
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

    pub fn set_freeze_on_load(&mut self, value: bool) {
        self.freeze_on_load = value;
        self.base.signals.emit("freezeOnLoadChanged");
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

    pub fn transform(&self) -> &TransformData {
        &self.transform
    }

    pub fn transform_mut(&mut self) -> &mut TransformData {
        &mut self.transform
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_url(&pt.get_str("url", defaults::html::DEFAULT_URL));
        self.set_transition(&pt.get_str("transition", defaults::mixer::DEFAULT_TRANSITION));
        self.set_transition_duration(
            pt.get_i32("transitionDuration", defaults::mixer::DEFAULT_DURATION),
        );
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_direction(&pt.get_str("direction", defaults::mixer::DEFAULT_DIRECTION));
        self.set_freeze_on_load(
            pt.get_bool("freezeonload", defaults::html::DEFAULT_FREEZE_ON_LOAD),
        );
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::html::DEFAULT_TRIGGER_ON_NEXT),
        );
        self.set_use_auto(pt.get_bool("useauto", defaults::html::DEFAULT_USE_AUTO));
        if let Some(transform) = pt.child("transform") {
            self.transform.read_properties(transform)?;
        }
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("url", &self.url);
        writer.write_text_element("transition", &self.transition);
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("direction", &self.direction);
        writer.write_text_element("freezeonload", qt::bool_text(self.freeze_on_load));
        writer.write_text_element("triggeronnext", qt::bool_text(self.trigger_on_next));
        writer.write_text_element("useauto", qt::bool_text(self.use_auto));
        self.transform.write_properties(writer);
    }
}
