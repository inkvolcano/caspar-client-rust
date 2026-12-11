//! `Core/Commands/SolidColorCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `SolidColorCommand`: the settings of a solid colour item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidColorCommand {
    pub(crate) base: CommandBase,
    color: String,
    transition: String,
    transition_duration: i32,
    tween: String,
    direction: String,
    use_auto: bool,
    trigger_on_next: bool,
}

impl Default for SolidColorCommand {
    fn default() -> Self {
        SolidColorCommand {
            base: CommandBase::default(),
            color: defaults::solid_color::DEFAULT_COLOR.to_string(),
            transition: defaults::mixer::DEFAULT_TRANSITION.to_string(),
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            direction: defaults::mixer::DEFAULT_DIRECTION.to_string(),
            use_auto: defaults::solid_color::DEFAULT_USE_AUTO,
            trigger_on_next: defaults::solid_color::DEFAULT_TRIGGER_ON_NEXT,
        }
    }
}

impl SolidColorCommand {
    /// Creates a `SolidColorCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The colour.
    pub fn color(&self) -> &str {
        &self.color
    }

    /// `getPremultipliedColor`: `#AARRGGBB` (or `#RRGGBB`, opaque) with the
    /// colour multiplied by its alpha, as CasparCG's colour producer wants.
    pub fn premultiplied_color(&self) -> String {
        let hex = self.color.replace('#', "");
        let part = |at: usize| {
            qtcompat::to_int_base(&qtcompat::string::mid_utf16(&hex, at, Some(2)), 16).unwrap_or(0)
        };
        let (alpha, red, green, blue) = if hex.encode_utf16().count() >= 8 {
            (part(0), part(2), part(4), part(6))
        } else {
            (255, part(0), part(2), part(4))
        };
        let red = red.wrapping_mul(alpha) / 255;
        let green = green.wrapping_mul(alpha) / 255;
        let blue = blue.wrapping_mul(alpha) / 255;
        format!(
            "#{}{}{}{}",
            qtcompat::string::arg_int(i64::from(alpha), 2, 16, '0'),
            qtcompat::string::arg_int(i64::from(red), 2, 16, '0'),
            qtcompat::string::arg_int(i64::from(green), 2, 16, '0'),
            qtcompat::string::arg_int(i64::from(blue), 2, 16, '0')
        )
    }

    /// The transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub fn transition(&self) -> &str {
        &self.transition
    }

    /// The transition duration, in frames.
    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    /// The tween (easing curve) of the transition.
    pub fn tween(&self) -> &str {
        &self.tween
    }

    /// The transition direction (`LEFT` or `RIGHT`).
    pub fn direction(&self) -> &str {
        &self.direction
    }

    /// Whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub fn use_auto(&self) -> bool {
        self.use_auto
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Sets the colour.
    pub fn set_color(&mut self, value: &str) {
        self.color = value.to_string();
        self.base.signals.emit("colorChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub fn set_transition(&mut self, value: &str) {
        self.transition = value.to_string();
        self.base.signals.emit("transitionChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the transition duration, in frames.
    pub fn set_transition_duration(&mut self, value: i32) {
        self.transition_duration = value;
        self.base.signals.emit("transitionDurationChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the transition direction (`LEFT` or `RIGHT`).
    pub fn set_direction(&mut self, value: &str) {
        self.direction = value.to_string();
        self.base.signals.emit("directionChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the tween (easing curve) of the transition.
    pub fn set_tween(&mut self, value: &str) {
        self.tween = value.to_string();
        self.base.signals.emit("tweenChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub fn set_use_auto(&mut self, value: bool) {
        self.use_auto = value;
        self.base.signals.emit("useAutoChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_transition(&pt.get_str("transition", defaults::mixer::DEFAULT_TRANSITION));
        self.set_transition_duration(pt.get_i32(
            "transitionDuration",
            pt.get_i32("transtitionDuration", defaults::mixer::DEFAULT_DURATION),
        ));
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_direction(&pt.get_str("direction", defaults::mixer::DEFAULT_DIRECTION));
        self.set_color(&pt.get_str("solidcolor", defaults::solid_color::DEFAULT_COLOR));
        self.set_use_auto(pt.get_bool("useauto", defaults::solid_color::DEFAULT_USE_AUTO));
        self.set_trigger_on_next(pt.get_bool(
            "triggeronnext",
            defaults::solid_color::DEFAULT_TRIGGER_ON_NEXT,
        ));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("transition", &self.transition);
        writer.write_text_element("transitionDuration", &self.transition_duration.to_string());
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("direction", &self.direction);
        writer.write_text_element("solidcolor", &self.color);
        writer.write_text_element("useauto", text::bool_text(self.use_auto));
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
    }
}
