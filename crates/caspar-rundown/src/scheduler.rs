//! `Widgets/Utils/ItemScheduler`: an item's Delay before it plays and its
//! Duration before it stops.
//!
//! The original ran three `QTimer`s. Here the arithmetic is separate from the
//! waiting: [`play_and_stop`] and [`update`] say how long to wait, and
//! [`ItemScheduler`] keeps the three deadlines against a clock the caller
//! supplies, so it runs the same under a test as under tokio.

/// The unit a Delay or a Duration is typed in: the `DelayType` and
/// `DurationUnit` settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeUnit {
    /// Frames of the channel's video format.
    Frames,
    /// Milliseconds.
    Milliseconds,
}

impl TimeUnit {
    /// "Frames" is frames; anything else, an unset setting included, is
    /// milliseconds.
    pub fn from_setting(value: &str) -> TimeUnit {
        if value == "Frames" {
            TimeUnit::Frames
        } else {
            TimeUnit::Milliseconds
        }
    }
}

/// `ItemScheduler::getMilliseconds`: truncated, not rounded.
pub fn frames_to_milliseconds(frames: i32, frames_per_second: f64) -> i32 {
    (frames as f64 * (1000.0 / frames_per_second)) as i32
}

/// A value in a unit as milliseconds. In frames with no frame rate known it
/// is 0, where the original logged "fps must be specified".
///
/// The frame rate arrives as the channel format's rate (29.97, 59.94) and is
/// truncated to a whole number first: `schedulePlayAndStop` declares it `int`
/// and every caller passes a `double`. A delay of 30 frames on a 29.97
/// channel is therefore 1034 ms, not 1001. Kept, because rundowns have been
/// timed against it.
pub fn to_milliseconds(value: i32, unit: TimeUnit, frames_per_second: f64) -> i32 {
    match unit {
        TimeUnit::Milliseconds => value,
        TimeUnit::Frames => {
            let whole = frames_per_second as i32;
            if whole > 0 {
                frames_to_milliseconds(value, whole as f64)
            } else {
                0
            }
        }
    }
}

/// When to play and when to stop, in milliseconds from now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schedule {
    /// Play after milliseconds.
    pub play_after_ms: i32,
    /// `None` when the item has no duration: it plays until something else
    /// stops it.
    pub stop_after_ms: Option<i32>,
}

/// `schedulePlayAndStop`: play after the delay, stop a duration after that.
pub fn play_and_stop(
    delay: i32,
    duration: i32,
    delay_unit: TimeUnit,
    duration_unit: TimeUnit,
    frames_per_second: f64,
) -> Schedule {
    if (frames_per_second as i32) <= 0 {
        if delay_unit == TimeUnit::Frames {
            log::error!("When delay type is frames, fps must be specified");
        }
        if duration_unit == TimeUnit::Frames {
            log::error!("When duration unit is frames, fps must be specified");
        }
    }
    let delay_ms = to_milliseconds(delay, delay_unit, frames_per_second);
    let duration_ms = to_milliseconds(duration, duration_unit, frames_per_second);
    Schedule {
        play_after_ms: delay_ms,
        stop_after_ms: (duration_ms > 0).then_some(delay_ms + duration_ms),
    }
}

/// `scheduleUpdate`: how long to wait before an update is sent.
pub fn update(delay: i32, delay_unit: TimeUnit, frames_per_second: f64) -> i32 {
    if delay_unit == TimeUnit::Frames && (frames_per_second as i32) <= 0 {
        log::error!("When delay type is frames, fps must be specified");
    }
    to_milliseconds(delay, delay_unit, frames_per_second)
}

/// What a scheduler has come due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// The delay has passed: play.
    Play,
    /// The duration has passed: stop.
    Stop,
    /// The update delay has passed: send the update.
    Update,
}

/// The three single-shot timers of one item, as deadlines on the caller's
/// clock (any monotonic count of milliseconds).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemScheduler {
    play_at: Option<u64>,
    stop_at: Option<u64>,
    update_at: Option<u64>,
}

impl ItemScheduler {
    /// Creates an `ItemScheduler` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// `schedulePlayAndStop`: all three timers are stopped first.
    pub fn schedule_play_and_stop(&mut self, now_ms: u64, schedule: Schedule) {
        self.cancel();
        self.play_at = Some(now_ms + schedule.play_after_ms.max(0) as u64);
        self.stop_at = schedule
            .stop_after_ms
            .map(|after| now_ms + after.max(0) as u64);
    }

    /// `scheduleUpdate`: only the update timer is restarted.
    pub fn schedule_update(&mut self, now_ms: u64, after_ms: i32) {
        self.update_at = Some(now_ms + after_ms.max(0) as u64);
    }

    /// `cancel`: nothing is due any more.
    pub fn cancel(&mut self) {
        *self = ItemScheduler::default();
    }

    /// Whether it is idle.
    pub fn is_idle(&self) -> bool {
        self.play_at.is_none() && self.stop_at.is_none() && self.update_at.is_none()
    }

    /// The earliest moment anything comes due, for the caller to sleep until.
    pub fn next_deadline(&self) -> Option<u64> {
        [self.play_at, self.stop_at, self.update_at]
            .into_iter()
            .flatten()
            .min()
    }

    /// What has come due by `now_ms`, earliest first. Each comes due once.
    pub fn poll(&mut self, now_ms: u64) -> Vec<Due> {
        let mut due = Vec::new();
        for (slot, kind) in [
            (&mut self.play_at, Due::Play),
            (&mut self.stop_at, Due::Stop),
            (&mut self.update_at, Due::Update),
        ] {
            if let Some(at) = *slot {
                if at <= now_ms {
                    due.push((at, kind));
                    *slot = None;
                }
            }
        }
        due.sort_by_key(|&(at, _)| at);
        due.into_iter().map(|(_, kind)| kind).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_waits_its_delay_from_now_and_idles_the_scheduler_only_when_all_are_off() {
        assert_eq!(update(50, TimeUnit::Frames, 25.0), 2000);
        assert_eq!(update(1234, TimeUnit::Milliseconds, 25.0), 1234);

        let mut scheduler = ItemScheduler::new();
        assert!(scheduler.is_idle());
        scheduler.schedule_update(1000, 300);
        assert!(!scheduler.is_idle());
        assert_eq!(scheduler.next_deadline(), Some(1300));
        scheduler.cancel();
        assert!(scheduler.is_idle());

        // Play only, and stop only once play has fired.
        scheduler.schedule_play_and_stop(
            0,
            Schedule {
                play_after_ms: 100,
                stop_after_ms: None,
            },
        );
        assert!(!scheduler.is_idle());
        let mut stop_only = ItemScheduler::new();
        stop_only.schedule_play_and_stop(
            0,
            Schedule {
                play_after_ms: 0,
                stop_after_ms: Some(500),
            },
        );
        stop_only.play_at = None;
        assert!(!stop_only.is_idle());
    }

    #[test]
    fn units_from_settings() {
        assert_eq!(TimeUnit::from_setting("Frames"), TimeUnit::Frames);
        assert_eq!(
            TimeUnit::from_setting("Milliseconds"),
            TimeUnit::Milliseconds
        );
        assert_eq!(TimeUnit::from_setting(""), TimeUnit::Milliseconds);
    }

    #[test]
    fn frames_are_truncated_to_milliseconds() {
        assert_eq!(frames_to_milliseconds(25, 25.0), 1000);
        assert_eq!(frames_to_milliseconds(1, 30.0), 33);
        assert_eq!(frames_to_milliseconds(2, 30.0), 66);
    }

    // difference: rundown/itemscheduler-truncates-frame-rate-whole-number
    #[test]
    fn a_fractional_frame_rate_is_truncated_first() {
        // 30 frames at "29.97" is timed at 29 fps.
        assert_eq!(to_milliseconds(30, TimeUnit::Frames, 29.97), 1034);
        assert_eq!(to_milliseconds(60, TimeUnit::Frames, 59.94), 1016);
        assert_eq!(to_milliseconds(50, TimeUnit::Frames, 50.0), 1000);
    }

    #[test]
    fn frames_without_a_frame_rate_are_nothing() {
        assert_eq!(to_milliseconds(30, TimeUnit::Frames, 0.0), 0);
        assert_eq!(to_milliseconds(30, TimeUnit::Milliseconds, 0.0), 30);
    }

    #[test]
    fn frames_without_a_frame_rate_say_so_as_the_original() {
        caspar_log::capture::start();
        let none = play_and_stop(10, 20, TimeUnit::Frames, TimeUnit::Frames, 0.5);
        assert_eq!(
            none,
            Schedule {
                play_after_ms: 0,
                stop_after_ms: None
            }
        );
        update(10, TimeUnit::Frames, 0.0);
        play_and_stop(10, 20, TimeUnit::Milliseconds, TimeUnit::Milliseconds, 0.0);
        play_and_stop(10, 20, TimeUnit::Frames, TimeUnit::Frames, 25.0);
        assert_eq!(
            caspar_log::capture::taken(),
            [
                "[C] When delay type is frames, fps must be specified",
                "[C] When duration unit is frames, fps must be specified",
                "[C] When delay type is frames, fps must be specified",
            ]
        );
    }

    #[test]
    fn delay_and_duration_have_their_own_units() {
        let schedule = play_and_stop(25, 3000, TimeUnit::Frames, TimeUnit::Milliseconds, 25.0);
        assert_eq!(
            schedule,
            Schedule {
                play_after_ms: 1000,
                stop_after_ms: Some(4000)
            }
        );
    }

    #[test]
    fn no_duration_means_no_stop() {
        let schedule = play_and_stop(500, 0, TimeUnit::Milliseconds, TimeUnit::Milliseconds, 25.0);
        assert_eq!(
            schedule,
            Schedule {
                play_after_ms: 500,
                stop_after_ms: None
            }
        );
    }

    #[test]
    fn play_then_stop_come_due_once_each() {
        let mut scheduler = ItemScheduler::new();
        scheduler.schedule_play_and_stop(
            1000,
            Schedule {
                play_after_ms: 200,
                stop_after_ms: Some(700),
            },
        );
        assert_eq!(scheduler.next_deadline(), Some(1200));
        assert_eq!(scheduler.poll(1100), []);
        assert_eq!(scheduler.poll(1200), [Due::Play]);
        assert_eq!(scheduler.poll(1300), []);
        assert_eq!(scheduler.poll(1700), [Due::Stop]);
        assert!(scheduler.is_idle());
    }

    #[test]
    fn a_late_poll_gives_both_in_order() {
        let mut scheduler = ItemScheduler::new();
        scheduler.schedule_play_and_stop(
            0,
            Schedule {
                play_after_ms: 0,
                stop_after_ms: Some(40),
            },
        );
        assert_eq!(scheduler.poll(100), [Due::Play, Due::Stop]);
    }

    #[test]
    fn scheduling_again_replaces_what_was_waiting() {
        let mut scheduler = ItemScheduler::new();
        scheduler.schedule_play_and_stop(
            0,
            Schedule {
                play_after_ms: 100,
                stop_after_ms: Some(200),
            },
        );
        scheduler.schedule_update(0, 50);
        scheduler.schedule_play_and_stop(
            0,
            Schedule {
                play_after_ms: 300,
                stop_after_ms: None,
            },
        );
        assert_eq!(scheduler.poll(250), []);
        assert_eq!(scheduler.poll(300), [Due::Play]);
        assert!(scheduler.is_idle());
    }

    #[test]
    fn an_update_leaves_play_and_stop_alone() {
        let mut scheduler = ItemScheduler::new();
        scheduler.schedule_play_and_stop(
            0,
            Schedule {
                play_after_ms: 100,
                stop_after_ms: None,
            },
        );
        scheduler.schedule_update(0, 50);
        assert_eq!(scheduler.poll(60), [Due::Update]);
        assert_eq!(scheduler.poll(100), [Due::Play]);
    }

    #[test]
    fn cancel_stops_everything() {
        let mut scheduler = ItemScheduler::new();
        scheduler.schedule_play_and_stop(
            0,
            Schedule {
                play_after_ms: 100,
                stop_after_ms: Some(200),
            },
        );
        scheduler.cancel();
        assert_eq!(scheduler.poll(1000), []);
        assert_eq!(scheduler.next_deadline(), None);
    }
}
