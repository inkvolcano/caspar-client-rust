//! `Core/Commands/SaturationCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct SaturationCommand {
    pub(crate) base: CommandBase,
    saturation: f32,
    transition_duration: i32,
    tween: String,
    defer: bool,
}

impl Default for SaturationCommand {
    fn default() -> Self {
        SaturationCommand {
            base: CommandBase::default(),
            saturation: defaults::mixer::DEFAULT_SATURATION,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl SaturationCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn saturation(&self) -> f32 {
        self.saturation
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

    pub fn set_saturation(&mut self, value: f32) {
        self.saturation = value;
        self.base.signals.emit("saturationChanged");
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
        self.set_saturation(pt.get_f32("saturation", defaults::mixer::DEFAULT_SATURATION));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("saturation", &qt::number_f32(self.saturation));
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", qt::bool_text(self.defer));
    }
}
