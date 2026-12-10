//! `Core/Commands/FillCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct FillCommand {
    pub(crate) base: CommandBase,
    position_x: f32,
    position_y: f32,
    scale_x: f32,
    scale_y: f32,
    transition_duration: i32,
    tween: String,
    trigger_on_next: bool,
    defer: bool,
    use_mipmap: bool,
}

impl Default for FillCommand {
    fn default() -> Self {
        FillCommand {
            base: CommandBase::default(),
            position_x: defaults::mixer::DEFAULT_FILL_XPOS,
            position_y: defaults::mixer::DEFAULT_FILL_YPOS,
            scale_x: defaults::mixer::DEFAULT_FILL_XSCALE,
            scale_y: defaults::mixer::DEFAULT_FILL_YSCALE,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            trigger_on_next: defaults::fill::DEFAULT_TRIGGER_ON_NEXT,
            defer: defaults::mixer::DEFAULT_DEFER,
            use_mipmap: defaults::mixer::DEFAULT_MIPMAP,
        }
    }
}

impl FillCommand {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn position_x(&self) -> f32 {
        self.position_x
    }

    pub fn position_y(&self) -> f32 {
        self.position_y
    }

    pub fn scale_x(&self) -> f32 {
        self.scale_x
    }

    pub fn scale_y(&self) -> f32 {
        self.scale_y
    }

    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    pub fn tween(&self) -> &str {
        &self.tween
    }

    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    pub fn defer(&self) -> bool {
        self.defer
    }

    pub fn use_mipmap(&self) -> bool {
        self.use_mipmap
    }

    pub fn set_position_x(&mut self, value: f32) {
        self.position_x = value;
        self.base.signals.emit("positionXChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_position_y(&mut self, value: f32) {
        self.position_y = value;
        self.base.signals.emit("positionYChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_scale_x(&mut self, value: f32) {
        self.scale_x = value;
        self.base.signals.emit("scaleXChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_scale_y(&mut self, value: f32) {
        self.scale_y = value;
        self.base.signals.emit("scaleYChanged");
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

    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_defer(&mut self, value: bool) {
        self.defer = value;
        self.base.signals.emit("deferChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_use_mipmap(&mut self, value: bool) {
        self.use_mipmap = value;
        self.base.signals.emit("useMipmapChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_position_x(pt.get_f32("positionx", defaults::mixer::DEFAULT_FILL_XPOS));
        self.set_position_y(pt.get_f32("positiony", defaults::mixer::DEFAULT_FILL_YPOS));
        self.set_scale_x(pt.get_f32("scalex", defaults::mixer::DEFAULT_FILL_XSCALE));
        self.set_scale_y(pt.get_f32("scaley", defaults::mixer::DEFAULT_FILL_YSCALE));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::fill::DEFAULT_TRIGGER_ON_NEXT),
        );
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        self.set_use_mipmap(pt.get_bool("usemipmap", defaults::mixer::DEFAULT_MIPMAP));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("positionx", &qt::number_f32(self.position_x));
        writer.write_text_element("positiony", &qt::number_f32(self.position_y));
        writer.write_text_element("scalex", &qt::number_f32(self.scale_x));
        writer.write_text_element("scaley", &qt::number_f32(self.scale_y));
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("triggeronnext", qt::bool_text(self.trigger_on_next));
        writer.write_text_element("defer", qt::bool_text(self.defer));
        writer.write_text_element("usemipmap", qt::bool_text(self.use_mipmap));
    }
}
