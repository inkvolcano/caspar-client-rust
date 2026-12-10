//! `Core/Commands/CropCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct CropCommand {
    pub(crate) base: CommandBase,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    transition_duration: i32,
    tween: String,
    defer: bool,
}

impl Default for CropCommand {
    fn default() -> Self {
        CropCommand {
            base: CommandBase::default(),
            left: defaults::mixer::DEFAULT_CROP_LEFT,
            top: defaults::mixer::DEFAULT_CROP_TOP,
            right: defaults::mixer::DEFAULT_CROP_RIGHT,
            bottom: defaults::mixer::DEFAULT_CROP_BOTTOM,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl CropCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn left(&self) -> f32 {
        self.left
    }

    pub fn top(&self) -> f32 {
        self.top
    }

    pub fn right(&self) -> f32 {
        self.right
    }

    pub fn bottom(&self) -> f32 {
        self.bottom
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

    pub fn set_left(&mut self, value: f32) {
        self.left = value;
        self.base.signals.emit("leftChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_top(&mut self, value: f32) {
        self.top = value;
        self.base.signals.emit("topChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_right(&mut self, value: f32) {
        self.right = value;
        self.base.signals.emit("rightChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_bottom(&mut self, value: f32) {
        self.bottom = value;
        self.base.signals.emit("bottomChanged");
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
        self.set_left(pt.get_f32("left", defaults::mixer::DEFAULT_CROP_LEFT));
        self.set_top(pt.get_f32("top", defaults::mixer::DEFAULT_CROP_TOP));
        self.set_right(pt.get_f32("right", defaults::mixer::DEFAULT_CROP_RIGHT));
        self.set_bottom(pt.get_f32("bottom", defaults::mixer::DEFAULT_CROP_BOTTOM));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("left", &qt::number_f32(self.left));
        writer.write_text_element("top", &qt::number_f32(self.top));
        writer.write_text_element("right", &qt::number_f32(self.right));
        writer.write_text_element("bottom", &qt::number_f32(self.bottom));
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", qt::bool_text(self.defer));
    }
}
