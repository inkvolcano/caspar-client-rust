//! `Core/Commands/ClipCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `ClipCommand`: the settings of a MIXER CLIP item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipCommand {
    pub(crate) base: CommandBase,
    left: f32,
    width: f32,
    top: f32,
    height: f32,
    transition_duration: i32,
    tween: String,
    defer: bool,
}

impl Default for ClipCommand {
    fn default() -> Self {
        ClipCommand {
            base: CommandBase::default(),
            left: defaults::mixer::DEFAULT_CLIP_LEFT,
            width: defaults::mixer::DEFAULT_CLIP_WIDTH,
            top: defaults::mixer::DEFAULT_CLIP_TOP,
            height: defaults::mixer::DEFAULT_CLIP_HEIGHT,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl ClipCommand {
    /// Creates a `ClipCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The left edge.
    pub fn left(&self) -> f32 {
        self.left
    }

    /// The width.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// The top edge.
    pub fn top(&self) -> f32 {
        self.top
    }

    /// The height.
    pub fn height(&self) -> f32 {
        self.height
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

    /// Sets the width.
    pub fn set_width(&mut self, value: f32) {
        self.width = value;
        self.base.signals.emit("widthChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the top edge.
    pub fn set_top(&mut self, value: f32) {
        self.top = value;
        self.base.signals.emit("topChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the height.
    pub fn set_height(&mut self, value: f32) {
        self.height = value;
        self.base.signals.emit("heightChanged");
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
        self.set_left(pt.get_f32("left", defaults::mixer::DEFAULT_CLIP_LEFT));
        self.set_width(pt.get_f32("width", defaults::mixer::DEFAULT_CLIP_WIDTH));
        self.set_top(pt.get_f32("top", defaults::mixer::DEFAULT_CLIP_TOP));
        self.set_height(pt.get_f32("height", defaults::mixer::DEFAULT_CLIP_HEIGHT));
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
        writer.write_text_element("width", &qtcompat::fmt_g(f64::from(self.width)));
        writer.write_text_element("top", &qtcompat::fmt_g(f64::from(self.top)));
        writer.write_text_element("height", &qtcompat::fmt_g(f64::from(self.height)));
        writer.write_text_element("transitionDuration", &self.transition_duration.to_string());
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", text::bool_text(self.defer));
    }
}
