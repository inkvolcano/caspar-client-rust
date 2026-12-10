//! `Core/Commands/PerspectiveCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `PerspectiveCommand`: the settings of a MIXER PERSPECTIVE item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct PerspectiveCommand {
    pub(crate) base: CommandBase,
    upper_left_x: f32,
    upper_left_y: f32,
    upper_right_x: f32,
    upper_right_y: f32,
    lower_right_x: f32,
    lower_right_y: f32,
    lower_left_x: f32,
    lower_left_y: f32,
    transition_duration: i32,
    tween: String,
    trigger_on_next: bool,
    defer: bool,
    use_mipmap: bool,
}

impl Default for PerspectiveCommand {
    fn default() -> Self {
        PerspectiveCommand {
            base: CommandBase::default(),
            upper_left_x: defaults::mixer::DEFAULT_PERSPECTIVE_UPPERLEFT_X,
            upper_left_y: defaults::mixer::DEFAULT_PERSPECTIVE_UPPERLEFT_Y,
            upper_right_x: defaults::mixer::DEFAULT_PERSPECTIVE_UPPERRIGHT_X,
            upper_right_y: defaults::mixer::DEFAULT_PERSPECTIVE_UPPERRIGHT_Y,
            lower_right_x: defaults::mixer::DEFAULT_PERSPECTIVE_LOWERRIGHT_X,
            lower_right_y: defaults::mixer::DEFAULT_PERSPECTIVE_LOWERRIGHT_Y,
            lower_left_x: defaults::mixer::DEFAULT_PERSPECTIVE_LOWERLEFT_X,
            lower_left_y: defaults::mixer::DEFAULT_PERSPECTIVE_LOWERLEFT_Y,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            trigger_on_next: defaults::fill::DEFAULT_TRIGGER_ON_NEXT,
            defer: defaults::mixer::DEFAULT_DEFER,
            use_mipmap: defaults::mixer::DEFAULT_MIPMAP,
        }
    }
}

impl PerspectiveCommand {
    /// Creates a `PerspectiveCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The upper-left corner, x.
    pub fn upper_left_x(&self) -> f32 {
        self.upper_left_x
    }

    /// The upper-left corner, y.
    pub fn upper_left_y(&self) -> f32 {
        self.upper_left_y
    }

    /// The upper-right corner, x.
    pub fn upper_right_x(&self) -> f32 {
        self.upper_right_x
    }

    /// The upper-right corner, y.
    pub fn upper_right_y(&self) -> f32 {
        self.upper_right_y
    }

    /// The lower-right corner, x.
    pub fn lower_right_x(&self) -> f32 {
        self.lower_right_x
    }

    /// The lower-right corner, y.
    pub fn lower_right_y(&self) -> f32 {
        self.lower_right_y
    }

    /// The lower-left corner, x.
    pub fn lower_left_x(&self) -> f32 {
        self.lower_left_x
    }

    /// The lower-left corner, y.
    pub fn lower_left_y(&self) -> f32 {
        self.lower_left_y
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

    /// Sets the upper-left corner, x.
    pub fn set_upper_left_x(&mut self, value: f32) {
        self.upper_left_x = value;
        self.base.signals.emit("upperLeftXChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the upper-left corner, y.
    pub fn set_upper_left_y(&mut self, value: f32) {
        self.upper_left_y = value;
        self.base.signals.emit("upperLeftYChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the upper-right corner, x.
    pub fn set_upper_right_x(&mut self, value: f32) {
        self.upper_right_x = value;
        self.base.signals.emit("upperRightXChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the upper-right corner, y.
    pub fn set_upper_right_y(&mut self, value: f32) {
        self.upper_right_y = value;
        self.base.signals.emit("upperRightYChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the lower-right corner, x.
    pub fn set_lower_right_x(&mut self, value: f32) {
        self.lower_right_x = value;
        self.base.signals.emit("lowerRightXChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the lower-right corner, y.
    pub fn set_lower_right_y(&mut self, value: f32) {
        self.lower_right_y = value;
        self.base.signals.emit("lowerRightYChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the lower-left corner, x.
    pub fn set_lower_left_x(&mut self, value: f32) {
        self.lower_left_x = value;
        self.base.signals.emit("lowerLeftXChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the lower-left corner, y.
    pub fn set_lower_left_y(&mut self, value: f32) {
        self.lower_left_y = value;
        self.base.signals.emit("lowerLeftYChanged");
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
        self.set_upper_left_x(pt.get_f32(
            "upperleftx",
            defaults::mixer::DEFAULT_PERSPECTIVE_UPPERLEFT_X,
        ));
        self.set_upper_left_y(pt.get_f32(
            "upperlefty",
            defaults::mixer::DEFAULT_PERSPECTIVE_UPPERLEFT_Y,
        ));
        self.set_upper_right_x(pt.get_f32(
            "upperrightx",
            defaults::mixer::DEFAULT_PERSPECTIVE_UPPERRIGHT_X,
        ));
        self.set_upper_right_y(pt.get_f32(
            "upperrighty",
            defaults::mixer::DEFAULT_PERSPECTIVE_UPPERRIGHT_Y,
        ));
        self.set_lower_right_x(pt.get_f32(
            "lowerrightx",
            defaults::mixer::DEFAULT_PERSPECTIVE_LOWERRIGHT_X,
        ));
        self.set_lower_right_y(pt.get_f32(
            "lowerrighty",
            defaults::mixer::DEFAULT_PERSPECTIVE_LOWERRIGHT_Y,
        ));
        self.set_lower_left_x(pt.get_f32(
            "lowerleftx",
            defaults::mixer::DEFAULT_PERSPECTIVE_LOWERLEFT_X,
        ));
        self.set_lower_left_y(pt.get_f32(
            "lowerlefty",
            defaults::mixer::DEFAULT_PERSPECTIVE_LOWERLEFT_Y,
        ));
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
        writer.write_text_element("upperleftx", &qtcompat::fmt_g(f64::from(self.upper_left_x)));
        writer.write_text_element("upperlefty", &qtcompat::fmt_g(f64::from(self.upper_left_y)));
        writer.write_text_element(
            "upperrightx",
            &qtcompat::fmt_g(f64::from(self.upper_right_x)),
        );
        writer.write_text_element(
            "upperrighty",
            &qtcompat::fmt_g(f64::from(self.upper_right_y)),
        );
        writer.write_text_element(
            "lowerrightx",
            &qtcompat::fmt_g(f64::from(self.lower_right_x)),
        );
        writer.write_text_element(
            "lowerrighty",
            &qtcompat::fmt_g(f64::from(self.lower_right_y)),
        );
        writer.write_text_element("lowerleftx", &qtcompat::fmt_g(f64::from(self.lower_left_x)));
        writer.write_text_element("lowerlefty", &qtcompat::fmt_g(f64::from(self.lower_left_y)));
        writer.write_text_element("transitionDuration", &self.transition_duration.to_string());
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
        writer.write_text_element("defer", text::bool_text(self.defer));
        writer.write_text_element("usemipmap", text::bool_text(self.use_mipmap));
    }
}
