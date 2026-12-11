//! `Core/Commands/LevelsCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `LevelsCommand`: the settings of a MIXER LEVELS item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelsCommand {
    pub(crate) base: CommandBase,
    min_in: f32,
    max_in: f32,
    min_out: f32,
    max_out: f32,
    gamma: f32,
    transition_duration: i32,
    tween: String,
    defer: bool,
}

impl Default for LevelsCommand {
    fn default() -> Self {
        LevelsCommand {
            base: CommandBase::default(),
            min_in: defaults::mixer::DEFAULT_LEVELS_MIN_IN,
            max_in: defaults::mixer::DEFAULT_LEVELS_MAX_IN,
            min_out: defaults::mixer::DEFAULT_LEVELS_MIN_OUT,
            max_out: defaults::mixer::DEFAULT_LEVELS_MAX_OUT,
            gamma: defaults::mixer::DEFAULT_LEVELS_GAMMA,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl LevelsCommand {
    /// Creates a `LevelsCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The minimum input level.
    pub fn min_in(&self) -> f32 {
        self.min_in
    }

    /// The maximum input level.
    pub fn max_in(&self) -> f32 {
        self.max_in
    }

    /// The minimum output level.
    pub fn min_out(&self) -> f32 {
        self.min_out
    }

    /// The maximum output level.
    pub fn max_out(&self) -> f32 {
        self.max_out
    }

    /// The gamma.
    pub fn gamma(&self) -> f32 {
        self.gamma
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

    /// Sets the minimum input level.
    pub fn set_min_in(&mut self, value: f32) {
        self.min_in = value;
        self.base.signals.emit("minInChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the maximum input level.
    pub fn set_max_in(&mut self, value: f32) {
        self.max_in = value;
        self.base.signals.emit("maxInChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the minimum output level.
    pub fn set_min_out(&mut self, value: f32) {
        self.min_out = value;
        self.base.signals.emit("minOutChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the maximum output level.
    pub fn set_max_out(&mut self, value: f32) {
        self.max_out = value;
        self.base.signals.emit("maxOutChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the gamma.
    pub fn set_gamma(&mut self, value: f32) {
        self.gamma = value;
        self.base.signals.emit("gammaChanged");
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
        self.set_min_in(pt.get_f32("minin", defaults::mixer::DEFAULT_LEVELS_MIN_IN));
        self.set_max_in(pt.get_f32("maxin", defaults::mixer::DEFAULT_LEVELS_MAX_IN));
        self.set_min_out(pt.get_f32("minout", defaults::mixer::DEFAULT_LEVELS_MIN_OUT));
        self.set_max_out(pt.get_f32("maxout", defaults::mixer::DEFAULT_LEVELS_MAX_OUT));
        self.set_gamma(pt.get_f32("gamma", defaults::mixer::DEFAULT_LEVELS_GAMMA));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("minin", &qtcompat::fmt_g(f64::from(self.min_in)));
        writer.write_text_element("maxin", &qtcompat::fmt_g(f64::from(self.max_in)));
        writer.write_text_element("minout", &qtcompat::fmt_g(f64::from(self.min_out)));
        writer.write_text_element("maxout", &qtcompat::fmt_g(f64::from(self.max_out)));
        writer.write_text_element("gamma", &qtcompat::fmt_g(f64::from(self.gamma)));
        writer.write_text_element("transitionDuration", &self.transition_duration.to_string());
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", text::bool_text(self.defer));
    }
}
