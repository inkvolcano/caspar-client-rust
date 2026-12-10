//! `Core/Commands/BrightnessCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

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
    pub fn new() -> Self {
        Self::default()
    }

    pub fn brightness(&self) -> f32 {
        self.brightness
    }

    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    pub fn tween(&self) -> &str {
        &self.tween
    }

    pub fn defer(&self) -> bool {
        self.defer
    }

    pub fn set_brightness(&mut self, value: f32) {
        self.brightness = value;
        self.base.signals.emit("brightnessChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_transition_duration(&mut self, value: i32) {
        self.transition_duration = value;
        self.base.signals.emit("transitionDurationChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_tween(&mut self, value: &str) {
        self.tween = value.to_string();
        self.base.signals.emit("tweenChanged");
        self.base.signals.emit("propertyChanged");
    }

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
