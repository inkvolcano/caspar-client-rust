//! `Core/Commands/MovieCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `MovieCommand`: the settings of a movie (video clip) item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct MovieCommand {
    pub(crate) base: CommandBase,
    video_name: String,
    transition: String,
    transition_duration: i32,
    tween: String,
    direction: String,
    looping: bool,
    freeze_on_load: bool,
    trigger_on_next: bool,
    seek: i32,
    length: i32,
    auto_play: bool,
    auto_loop: bool,
    auto_loop_delay: i32,
    transform: TransformData,
}

impl Default for MovieCommand {
    fn default() -> Self {
        MovieCommand {
            base: CommandBase::default(),
            video_name: defaults::movie::DEFAULT_NAME.to_string(),
            transition: defaults::mixer::DEFAULT_TRANSITION.to_string(),
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            direction: defaults::mixer::DEFAULT_DIRECTION.to_string(),
            looping: defaults::movie::DEFAULT_LOOP,
            freeze_on_load: defaults::movie::DEFAULT_FREEZE_ON_LOAD,
            trigger_on_next: defaults::movie::DEFAULT_TRIGGER_ON_NEXT,
            seek: defaults::movie::DEFAULT_SEEK,
            length: defaults::movie::DEFAULT_LENGTH,
            auto_play: defaults::movie::DEFAULT_AUTO_PLAY,
            auto_loop: defaults::movie::DEFAULT_AUTO_LOOP,
            auto_loop_delay: defaults::movie::DEFAULT_AUTO_LOOP_DELAY,
            transform: TransformData::default(),
        }
    }
}

impl MovieCommand {
    /// Creates a `MovieCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The video file name.
    pub fn video_name(&self) -> &str {
        &self.video_name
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

    /// Whether playback loops.
    pub fn looping(&self) -> bool {
        self.looping
    }

    /// Whether the clip freezes on its first frame when loaded.
    pub fn freeze_on_load(&self) -> bool {
        self.freeze_on_load
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// The frame to start from.
    pub fn seek(&self) -> i32 {
        self.seek
    }

    /// The number of frames to play.
    pub fn length(&self) -> i32 {
        self.length
    }

    /// Whether the next item plays when this one ends.
    pub fn auto_play(&self) -> bool {
        self.auto_play
    }

    /// Whether the item loops by itself.
    pub fn auto_loop(&self) -> bool {
        self.auto_loop
    }

    /// The seconds between automatic loops.
    pub fn auto_loop_delay(&self) -> i32 {
        self.auto_loop_delay
    }

    /// Sets the video file name.
    pub fn set_video_name(&mut self, value: &str) {
        self.video_name = value.to_string();
        self.base.signals.emit("videoNameChanged");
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

    /// Sets whether playback loops.
    pub fn set_loop(&mut self, value: bool) {
        self.looping = value;
        self.base.signals.emit("loopChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the clip freezes on its first frame when loaded.
    pub fn set_freeze_on_load(&mut self, value: bool) {
        self.freeze_on_load = value;
        self.base.signals.emit("freezeOnLoadChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the frame to start from.
    pub fn set_seek(&mut self, value: i32) {
        self.seek = value;
        self.base.signals.emit("seekChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the number of frames to play.
    pub fn set_length(&mut self, value: i32) {
        self.length = value;
        self.base.signals.emit("lengthChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the next item plays when this one ends.
    pub fn set_auto_play(&mut self, value: bool) {
        self.auto_play = value;
        self.base.signals.emit("autoPlayChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item loops by itself.
    pub fn set_auto_loop(&mut self, value: bool) {
        self.auto_loop = value;
        self.base.signals.emit("autoLoopChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the seconds between automatic loops.
    pub fn set_auto_loop_delay(&mut self, value: i32) {
        self.auto_loop_delay = value;
        self.base.signals.emit("autoLoopDelayChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// The MIXER transform applied when the item goes to air.
    pub fn transform(&self) -> &TransformData {
        &self.transform
    }

    /// The MIXER transform applied when the item goes to air, for changing.
    pub fn transform_mut(&mut self) -> &mut TransformData {
        &mut self.transform
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_transition(&pt.get_str("transition", defaults::mixer::DEFAULT_TRANSITION));
        self.set_transition_duration(
            pt.get_i32("transitionDuration", defaults::mixer::DEFAULT_DURATION),
        );
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_direction(&pt.get_str("direction", defaults::mixer::DEFAULT_DIRECTION));
        self.set_seek(pt.get_i32("seek", defaults::movie::DEFAULT_SEEK));
        self.set_length(pt.get_i32("length", defaults::movie::DEFAULT_LENGTH));
        self.set_loop(pt.get_bool("loop", defaults::movie::DEFAULT_LOOP));
        self.set_freeze_on_load(
            pt.get_bool("freezeonload", defaults::movie::DEFAULT_FREEZE_ON_LOAD),
        );
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::movie::DEFAULT_TRIGGER_ON_NEXT),
        );
        self.set_auto_play(pt.get_bool("autoplay", defaults::movie::DEFAULT_AUTO_PLAY));
        self.set_auto_loop_delay(
            pt.get_i32("autoloopdelay", defaults::movie::DEFAULT_AUTO_LOOP_DELAY),
        );
        self.set_auto_loop(pt.get_bool("autoloop", defaults::movie::DEFAULT_AUTO_LOOP));
        if let Some(transform) = pt.child("transform") {
            self.transform.read_properties(transform)?;
        }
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
        writer.write_text_element("seek", &qt::number_i32(self.seek));
        writer.write_text_element("length", &qt::number_i32(self.length));
        writer.write_text_element("loop", qt::bool_text(self.looping));
        writer.write_text_element("freezeonload", qt::bool_text(self.freeze_on_load));
        writer.write_text_element("triggeronnext", qt::bool_text(self.trigger_on_next));
        writer.write_text_element("autoplay", qt::bool_text(self.auto_play));
        writer.write_text_element("autoloop", qt::bool_text(self.auto_loop));
        writer.write_text_element("autoloopdelay", &qt::number_i32(self.auto_loop_delay));
        self.transform.write_properties(writer);
    }
}
