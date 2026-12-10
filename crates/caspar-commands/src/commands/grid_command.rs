//! `Core/Commands/GridCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct GridCommand {
    pub(crate) base: CommandBase,
    grid: i32,
    transition_duration: i32,
    tween: String,
    defer: bool,
}

impl Default for GridCommand {
    fn default() -> Self {
        GridCommand {
            base: CommandBase::default(),
            grid: defaults::mixer::DEFAULT_GRID as i32,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl GridCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn grid(&self) -> i32 {
        self.grid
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

    pub fn set_grid(&mut self, value: i32) {
        self.grid = value;
        self.base.signals.emit("gridChanged");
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
        self.set_grid((pt.get_f32("grid", defaults::mixer::DEFAULT_GRID)) as i32);
        self.set_transition_duration(
            pt.get_i32("transitionDuration", defaults::mixer::DEFAULT_DURATION),
        );
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("grid", &qt::number_i32(self.grid));
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", qt::bool_text(self.defer));
    }
}
