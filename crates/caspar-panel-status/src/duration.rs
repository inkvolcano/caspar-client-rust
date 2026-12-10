//! `src/Widgets/DurationWidget`: counts down the duration of the item just
//! played, on an LCD and a bar.

use egui::{Color32, RichText};

use caspar_common::timecode::{from_time_of_day, TimeOfDay};

use crate::deps::events::DurationChanged;
use crate::lcd;
use crate::osc_time::zero_time;

/// The countdown redraws this often.
pub const UPDATE_MS: i64 = 50;

/// `QTime(0, 0).addMSecs(ms)`: wraps at a day.
pub fn time_of_day(ms: i64) -> TimeOfDay {
    let ms = ms.rem_euclid(86_400_000) as u32;
    TimeOfDay {
        hour: ms / 3_600_000,
        minute: ms / 60_000 % 60,
        second: ms / 1000 % 60,
        msec: ms % 1000,
    }
}

/// The countdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duration {
    pub use_drop_frame_notation: bool,
    duration: i64,
    started: Option<i64>,
}

impl Duration {
    pub fn new(use_drop_frame_notation: bool) -> Self {
        Duration {
            use_drop_frame_notation,
            duration: 0,
            started: None,
        }
    }

    /// `durationChanged`: a new item's duration in milliseconds, 0 for none.
    pub fn duration_changed(&mut self, event: DurationChanged, now: i64) {
        self.reset();
        if event.duration == 0 {
            return;
        }
        self.duration = event.duration as i64;
        self.started = Some(now);
    }

    /// Stop, Clear, Clear videolayer and Clear channel end the countdown.
    pub fn reset(&mut self) {
        self.started = None;
    }

    /// The milliseconds left at `now`, `None` when nothing counts down. The
    /// countdown ends itself once the duration has passed.
    pub fn remaining(&mut self, now: i64) -> Option<i64> {
        let started = self.started?;
        let elapsed = now - started;
        if elapsed > self.duration {
            self.reset();
            return None;
        }
        Some(self.duration - elapsed)
    }

    /// The LCD's text at `now`.
    pub fn display(&mut self, now: i64) -> String {
        match self.remaining(now) {
            Some(ms) => from_time_of_day(time_of_day(ms), self.use_drop_frame_notation),
            None => zero_time(self.use_drop_frame_notation),
        }
    }

    /// The label under the bar: the full duration while counting.
    pub fn total_text(&self) -> String {
        if self.started.is_some() {
            from_time_of_day(time_of_day(self.duration), self.use_drop_frame_notation)
        } else {
            zero_time(self.use_drop_frame_notation)
        }
    }

    /// How full the bar is, 1 at the start.
    pub fn fraction(&mut self, now: i64) -> f32 {
        match self.remaining(now) {
            Some(ms) if self.duration > 0 => ms as f32 / self.duration as f32,
            _ => 0.0,
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, now: i64, colour: Color32, shadow: Color32) {
        let display = self.display(now);
        let shadow_text: String = display
            .chars()
            .map(|c| if c.is_ascii_digit() { '8' } else { c })
            .collect();
        lcd::readout(
            ui,
            egui::vec2(220.0, 48.0),
            &display,
            colour,
            Some((&shadow_text, shadow)),
        );
        let fraction = self.fraction(now);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(zero_time(self.use_drop_frame_notation))
                    .size(10.0)
                    .monospace(),
            );
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width((ui.available_width() - 90.0).max(20.0)),
            );
            ui.label(RichText::new(self.total_text()).size(10.0).monospace());
        });
        if self.started.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(UPDATE_MS as u64));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_down_and_stops() {
        let mut d = Duration::new(true);
        d.duration_changed(DurationChanged { duration: 65_430 }, 1000);
        assert_eq!(d.total_text(), "00:01:05.43");
        assert_eq!(d.display(1000), "00:01:05.43");
        assert_eq!(d.display(1000 + 5_430), "00:01:00.00");
        assert_eq!(d.fraction(1000), 1.0);
        assert_eq!(d.display(1000 + 65_431), "00:00:00.00");
        assert_eq!(d.remaining(1000 + 70_000), None);
    }

    #[test]
    fn non_drop_frame_counts_down_too() {
        // The original parsed "00:00:00:00" with QTime::fromString, which is
        // invalid, so it showed ":00"; see PORTING.md.
        let mut d = Duration::new(false);
        d.duration_changed(DurationChanged { duration: 2_500 }, 0);
        assert_eq!(d.display(0), "00:00:02:50");
    }

    #[test]
    fn zero_means_nothing_to_count() {
        let mut d = Duration::new(false);
        d.duration_changed(DurationChanged { duration: 1000 }, 0);
        d.duration_changed(DurationChanged { duration: 0 }, 10);
        assert_eq!(d.remaining(10), None);
        assert_eq!(d.display(10), "00:00:00:00");
    }

    #[test]
    fn a_day_wraps() {
        assert_eq!(
            time_of_day(86_400_000 + 1_000),
            TimeOfDay {
                hour: 0,
                minute: 0,
                second: 1,
                msec: 0
            }
        );
    }
}
