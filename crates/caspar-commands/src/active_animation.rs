//! `Core/Animations/ActiveAnimation`: the flash on a row that is playing, from
//! white to the channel's colour, 350 ms a round.
//!
//! The original is a `QPropertyAnimation` that writes a stylesheet onto a
//! widget each frame. Here the owner calls [`ActiveAnimation::style_at`] with
//! the time since [`ActiveAnimation::start`] when it paints, and gets the
//! stylesheet the original would have set by then.

use caspar_common::channel_badge::hsl_f_name;
use caspar_common::global::channel_color;

/// `animation->setDuration(350)`.
pub const DURATION_MS: i64 = 350;

/// `ActiveAnimation`: the flash on a row that is playing.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveAnimation {
    value: i32,
    channel: i32,
    /// `None` when stopped; the loop count otherwise (-1 is forever).
    running: Option<i32>,
}

impl Default for ActiveAnimation {
    fn default() -> Self {
        ActiveAnimation {
            value: 255,
            channel: 1,
            running: None,
        }
    }
}

impl ActiveAnimation {
    /// Creates an `ActiveAnimation` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// `start(loopCount)`: -1 runs until stopped.
    pub fn start(&mut self, loop_count: i32) {
        self.running = Some(loop_count);
    }

    /// Stops the flash.
    pub fn stop(&mut self) {
        self.running = None;
    }

    /// Whether it is running.
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Sets the channel on the server.
    pub fn set_channel(&mut self, channel: i32) {
        self.channel = channel;
    }

    /// The `color` property: 255 at the start of a round, 0 at its end.
    pub fn value(&self) -> i32 {
        self.value
    }

    /// The value the animation has `elapsed_ms` after it started, and
    /// whether it is still running then. A run of `n` rounds ends on 0.
    pub fn value_at(loop_count: i32, elapsed_ms: i64) -> (i32, bool) {
        let elapsed = elapsed_ms.max(0);
        if loop_count >= 0 && elapsed >= DURATION_MS * loop_count as i64 {
            let value = if loop_count == 0 { 255 } else { 0 };
            return (value, false);
        }
        let time = elapsed % DURATION_MS;
        // Linear easing between the key values 255 and 0, then int(f + (t - f) * p).
        let progress = time as f64 / DURATION_MS as f64;
        ((255.0 + (0.0 - 255.0) * progress) as i32, true)
    }

    /// Moves the animation to `elapsed_ms` after `start` and returns the
    /// stylesheet it sets, or `None` when it is not running.
    pub fn style_at(&mut self, elapsed_ms: i64) -> Option<String> {
        let loop_count = self.running?;
        let (value, running) = Self::value_at(loop_count, elapsed_ms);
        if !running {
            self.running = None;
        }
        Some(self.set_color(value))
    }

    /// `channelColor`: brighter than the badge, so the flash shows.
    pub fn channel_rgb(channel: i32) -> (i32, i32, i32) {
        let name = hsl_f_name(
            channel_color::hue(channel) / 360.0,
            channel_color::active_saturation(),
            channel_color::active_lightness(),
        );
        let part = |i: usize| i32::from_str_radix(&name[i..i + 2], 16).unwrap_or(0);
        (part(1), part(3), part(5))
    }

    /// `setColor`: the stylesheet for a value, from white at 255 to the
    /// channel colour at 0.
    pub fn set_color(&mut self, value: i32) -> String {
        self.value = value;
        Self::style_for(value, self.channel)
    }

    /// The style sheet at animation value `value` (255 is white, 0 the full
    /// colour of `channel`).
    pub fn style_for(value: i32, channel: i32) -> String {
        let (red, green, blue) = Self::channel_rgb(channel);
        let t = (255.0 - value as f64) / 255.0;
        let mix = |c: i32| (255.0 + t * (c - 255) as f64) as i32;
        format!(
            "background-color: rgb({},{},{});",
            mix(red),
            mix(green),
            mix(blue)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_to_channel_colour() {
        assert_eq!(
            ActiveAnimation::style_for(255, 1),
            "background-color: rgb(255,255,255);"
        );
        let (r, g, b) = ActiveAnimation::channel_rgb(1);
        assert_eq!(
            ActiveAnimation::style_for(0, 1),
            format!("background-color: rgb({r},{g},{b});")
        );
    }

    #[test]
    fn rounds_and_finish() {
        assert_eq!(ActiveAnimation::value_at(-1, 0), (255, true));
        assert_eq!(ActiveAnimation::value_at(-1, 175), (127, true));
        assert_eq!(ActiveAnimation::value_at(-1, 350), (255, true));
        assert_eq!(ActiveAnimation::value_at(2, 699), (0, true));
        assert_eq!(ActiveAnimation::value_at(2, 700), (0, false));
        let mut animation = ActiveAnimation::new();
        assert_eq!(animation.style_at(0), None);
        animation.start(1);
        assert!(animation.style_at(400).is_some());
        assert!(!animation.is_running());
        assert_eq!(animation.value(), 0);
    }
}
