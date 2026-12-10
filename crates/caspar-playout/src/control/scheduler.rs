//! `src/Widgets/Utils/ItemScheduler`: when a delayed item fires, and when an
//! item with a duration stops itself.
//!
//! The original is three single-shot `QTimer`s. This is the arithmetic; the
//! caller owns the timers and calls the item's `execute_play`,
//! `execute_stop` or `execute_update` when one goes off.

/// `Output::DEFAULT_DELAY_IN_FRAMES`, the value of the `DelayType` and
/// `DurationUnit` settings that means frames.
pub const DELAY_IN_FRAMES: &str = "Frames";
/// `Output::DEFAULT_DELAY_IN_MILLISECONDS`.
pub const DELAY_IN_MILLISECONDS: &str = "Milliseconds";

/// The two settings the scheduler reads from the database on every call.
/// The `delayType` argument the widgets pass is ignored by the original.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScheduleUnits {
    /// The `DelayType` setting.
    pub delay_unit: String,
    /// The `DurationUnit` setting.
    pub duration_unit: String,
}

impl ScheduleUnits {
    /// Creates a `ScheduleUnits` from the given parts.
    pub fn new(delay_unit: &str, duration_unit: &str) -> Self {
        ScheduleUnits {
            delay_unit: delay_unit.into(),
            duration_unit: duration_unit.into(),
        }
    }
}

/// Timer intervals in milliseconds from now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Intervals {
    /// Until the item plays.
    pub play: i32,
    /// Only when the duration came out above zero.
    pub stop: Option<i32>,
}

/// `ItemScheduler::getMilliseconds`.
fn milliseconds(frames: i32, fps: f64) -> i32 {
    (frames as f64 * (1000.0 / fps)) as i32
}

/// A value in the given unit as milliseconds. Frames with no frame rate is
/// logged with `qCritical` by the original and counts as 0.
fn to_ms(value: i32, unit: &str, fps: i32) -> i32 {
    if unit == DELAY_IN_FRAMES {
        if fps > 0 {
            milliseconds(value, fps as f64)
        } else {
            0
        }
    } else {
        value
    }
}

/// `schedulePlayAndStop`: play after the delay, then stop after the duration
/// counted from the play. Cancels whatever was scheduled before.
///
/// Items that pass no frame rate (GPI, OSC, HTTP, shell, playout command)
/// still go through the `Frames` branch when the setting says frames, and
/// so fire at once. That is the original's behaviour and is kept.
pub fn play_and_stop(delay: i32, duration: i32, fps: i32, units: &ScheduleUnits) -> Intervals {
    let play = to_ms(delay, &units.delay_unit, fps);
    let duration = to_ms(duration, &units.duration_unit, fps);
    Intervals {
        play,
        stop: (duration > 0).then(|| play + duration),
    }
}

/// `scheduleUpdate`: the update timer only, in the delay unit.
pub fn update(delay: i32, fps: i32, units: &ScheduleUnits) -> i32 {
    to_ms(delay, &units.delay_unit, fps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> ScheduleUnits {
        ScheduleUnits::new(DELAY_IN_FRAMES, DELAY_IN_FRAMES)
    }

    #[test]
    fn milliseconds_pass_through() {
        let ms = ScheduleUnits::new(DELAY_IN_MILLISECONDS, DELAY_IN_MILLISECONDS);
        assert_eq!(
            play_and_stop(500, 2000, 25, &ms),
            Intervals {
                play: 500,
                stop: Some(2500)
            }
        );
    }

    #[test]
    fn frames_use_the_channel_rate() {
        assert_eq!(
            play_and_stop(25, 50, 25, &frames()),
            Intervals {
                play: 1000,
                stop: Some(3000)
            }
        );
        // 1000/30 = 33.33..., 10 frames = 333.33 -> 333.
        assert_eq!(play_and_stop(10, 0, 30, &frames()).play, 333);
    }

    #[test]
    fn no_stop_without_a_duration() {
        assert_eq!(play_and_stop(10, 0, 25, &frames()).stop, None);
    }

    // difference: playout/gpi-osc-http-shell-playout-command
    #[test]
    fn frames_without_a_rate_fire_at_once() {
        assert_eq!(
            play_and_stop(100, 100, 0, &frames()),
            Intervals {
                play: 0,
                stop: None
            }
        );
    }

    #[test]
    fn units_are_independent() {
        let mixed = ScheduleUnits::new(DELAY_IN_FRAMES, DELAY_IN_MILLISECONDS);
        assert_eq!(
            play_and_stop(50, 400, 50, &mixed),
            Intervals {
                play: 1000,
                stop: Some(1400)
            }
        );
        assert_eq!(update(50, 50, &mixed), 1000);
    }
}
