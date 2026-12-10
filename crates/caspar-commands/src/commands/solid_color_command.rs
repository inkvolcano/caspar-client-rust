//! `Core/Commands/SolidColorCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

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
    pub fn new() -> Self {
        Self::default()
    }

    pub fn color(&self) -> &str {
        &self.color
    }

    /// `getPremultipliedColor`: `#AARRGGBB` (or `#RRGGBB`, opaque) with the
    /// colour multiplied by its alpha, as CasparCG's colour producer wants.
    pub fn premultiplied_color(&self) -> String {
        let hex = self.color.replace('#', "");
        let part = |at: usize| qt::to_int_hex(&qt::mid(&hex, at, 2));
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
            qt::hex2(alpha),
            qt::hex2(red),
            qt::hex2(green),
            qt::hex2(blue)
        )
    }

    pub fn transition(&self) -> &str {
        &self.transition
    }

    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    pub fn tween(&self) -> &str {
        &self.tween
    }

    pub fn direction(&self) -> &str {
        &self.direction
    }

    pub fn use_auto(&self) -> bool {
        self.use_auto
    }

    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    pub fn set_color(&mut self, value: &str) {
        self.color = value.to_string();
        self.base.signals.emit("colorChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_transition(&mut self, value: &str) {
        self.transition = value.to_string();
        self.base.signals.emit("transitionChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_transition_duration(&mut self, value: i32) {
        self.transition_duration = value;
        self.base.signals.emit("transitionDurationChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_direction(&mut self, value: &str) {
        self.direction = value.to_string();
        self.base.signals.emit("directionChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_tween(&mut self, value: &str) {
        self.tween = value.to_string();
        self.base.signals.emit("tweenChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub fn set_use_auto(&mut self, value: bool) {
        self.use_auto = value;
        self.base.signals.emit("useAutoChanged");
        self.base.signals.emit("propertyChanged");
    }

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
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("direction", &self.direction);
        writer.write_text_element("solidcolor", &self.color);
        writer.write_text_element("useauto", qt::bool_text(self.use_auto));
        writer.write_text_element("triggeronnext", qt::bool_text(self.trigger_on_next));
    }
}
