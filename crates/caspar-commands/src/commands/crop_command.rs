//! `Core/Commands/CropCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `CropCommand`: the settings of a MIXER CROP item in a rundown.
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
    /// Creates a `CropCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The left edge.
    pub fn left(&self) -> f32 {
        self.left
    }

    /// The top edge.
    pub fn top(&self) -> f32 {
        self.top
    }

    /// The right edge.
    pub fn right(&self) -> f32 {
        self.right
    }

    /// The bottom edge.
    pub fn bottom(&self) -> f32 {
        self.bottom
    }

    /// The transition duration, in frames.
    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    /// The tween (easing curve) of the transition.
    pub fn tween(&self) -> &str {
        &self.tween
    }

    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub fn defer(&self) -> bool {
        self.defer
    }

    /// Sets the left edge.
    pub fn set_left(&mut self, value: f32) {
        self.left = value;
        self.base.signals.emit("leftChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the top edge.
    pub fn set_top(&mut self, value: f32) {
        self.top = value;
        self.base.signals.emit("topChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the right edge.
    pub fn set_right(&mut self, value: f32) {
        self.right = value;
        self.base.signals.emit("rightChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the bottom edge.
    pub fn set_bottom(&mut self, value: f32) {
        self.bottom = value;
        self.base.signals.emit("bottomChanged");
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

    /// Sets whether the MIXER change waits for a `MIXER COMMIT`.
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
        writer.write_text_element("left", &qtcompat::fmt_g(f64::from(self.left)));
        writer.write_text_element("top", &qtcompat::fmt_g(f64::from(self.top)));
        writer.write_text_element("right", &qtcompat::fmt_g(f64::from(self.right)));
        writer.write_text_element("bottom", &qtcompat::fmt_g(f64::from(self.bottom)));
        writer.write_text_element("transitionDuration", &self.transition_duration.to_string());
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", text::bool_text(self.defer));
    }
}
