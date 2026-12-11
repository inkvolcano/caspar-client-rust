//! `Core/Commands/FillCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `FillCommand`: the settings of a MIXER FILL item in a rundown.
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
    /// Creates a `FillCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The horizontal position.
    pub fn position_x(&self) -> f32 {
        self.position_x
    }

    /// The vertical position.
    pub fn position_y(&self) -> f32 {
        self.position_y
    }

    /// The horizontal scale.
    pub fn scale_x(&self) -> f32 {
        self.scale_x
    }

    /// The vertical scale.
    pub fn scale_y(&self) -> f32 {
        self.scale_y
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

    /// Whether mipmapping is on.
    pub fn use_mipmap(&self) -> bool {
        self.use_mipmap
    }

    /// Sets the horizontal position.
    pub fn set_position_x(&mut self, value: f32) {
        self.position_x = value;
        self.base.signals.emit("positionXChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the vertical position.
    pub fn set_position_y(&mut self, value: f32) {
        self.position_y = value;
        self.base.signals.emit("positionYChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the horizontal scale.
    pub fn set_scale_x(&mut self, value: f32) {
        self.scale_x = value;
        self.base.signals.emit("scaleXChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the vertical scale.
    pub fn set_scale_y(&mut self, value: f32) {
        self.scale_y = value;
        self.base.signals.emit("scaleYChanged");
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

    /// Sets whether mipmapping is on.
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
        writer.write_text_element("positionx", &qtcompat::fmt_g(f64::from(self.position_x)));
        writer.write_text_element("positiony", &qtcompat::fmt_g(f64::from(self.position_y)));
        writer.write_text_element("scalex", &qtcompat::fmt_g(f64::from(self.scale_x)));
        writer.write_text_element("scaley", &qtcompat::fmt_g(f64::from(self.scale_y)));
        writer.write_text_element("transitionDuration", &self.transition_duration.to_string());
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
        writer.write_text_element("defer", text::bool_text(self.defer));
        writer.write_text_element("usemipmap", text::bool_text(self.use_mipmap));
    }
}
