//! `src/Widgets/DurationWidget`: counts down the duration of the item just
//! played, on an LCD and a bar.

use egui::Color32;

use caspar_common::timecode::{from_time_of_day, TimeOfDay};

use crate::lcd;
use crate::osc_time::zero_time;
use caspar_core::events::DurationChangedEvent as DurationChanged;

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
    /// Whether timecodes use drop-frame notation.
    pub use_drop_frame_notation: bool,
    duration: i64,
    started: Option<i64>,
}

impl Duration {
    /// A countdown that is not running.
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
        log::debug!("DurationWidget::durationChanged {}", self.total_text());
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

    /// Draws the panel as `DurationWidget.ui` lays it out: a fixed 451x120
    /// frame holding the 430x100 LCD at (9, 10), over a row of the zero
    /// label, a 20 px gap, a progress bar at most 4 px tall, a 20 px gap and
    /// the duration label. The block is centred by spacers both ways.
    pub fn ui(&mut self, ui: &mut egui::Ui, now: i64, colour: Color32, shadow: Color32) {
        let display = self.display(now);
        let shadow_text: String = display
            .chars()
            .map(|c| if c.is_ascii_digit() { '8' } else { c })
            .collect();
        let fraction = self.fraction(now);
        let zero = zero_time(self.use_drop_frame_notation);
        let total = self.total_text();

        let label_font = egui::FontId::monospace(10.0);
        let row_height = ui
            .fonts_mut(|f| f.row_height(&label_font))
            .max(BAR_MAX_HEIGHT);
        let block = egui::vec2(FRAME_SIZE.x, FRAME_SIZE.y + row_height);
        // Centre in the space the panel has, but never take more height than
        // the original's fixed panel height.
        let mut avail = ui.available_rect_before_wrap();
        avail.set_height(avail.height().min(PANEL_MIN_SIZE.y).max(block.y));
        let origin = egui::pos2(
            avail.left() + ((avail.width() - block.x) / 2.0).max(0.0),
            avail.top() + ((avail.height() - block.y) / 2.0).max(0.0),
        );
        // MainWindow's explicit 200 px minimum wins over the fixed frame's
        // size hint, so a narrower panel keeps the block left-aligned and
        // clips it (Qt clips children to their parent) rather than growing.
        ui.allocate_rect(avail, egui::Sense::hover());
        let painter = ui.painter_at(avail);

        let lcd_rect = egui::Rect::from_min_size(origin + LCD_OFFSET, LCD_SIZE);
        // The form's QLCDNumber: 11 digits, Flat.
        lcd::qt_number(&painter, lcd_rect, &shadow_text, 11, shadow);
        lcd::qt_number(&painter, lcd_rect, &display, 11, colour);

        let row_top = origin.y + FRAME_SIZE.y;
        let text_colour = ui.visuals().text_color();
        let left = painter.text(
            egui::pos2(origin.x, row_top + row_height / 2.0),
            egui::Align2::LEFT_CENTER,
            zero,
            label_font.clone(),
            text_colour,
        );
        let right = painter.text(
            egui::pos2(origin.x + block.x, row_top + row_height / 2.0),
            egui::Align2::RIGHT_CENTER,
            total,
            label_font,
            text_colour,
        );
        let bar_left = left.right() + BAR_SPACER;
        let bar_right = right.left() - BAR_SPACER;
        if bar_right > bar_left {
            let bar = egui::Rect::from_min_max(
                egui::pos2(bar_left, row_top + (row_height - BAR_MAX_HEIGHT) / 2.0),
                egui::pos2(bar_right, row_top + (row_height + BAR_MAX_HEIGHT) / 2.0),
            );
            let visuals = ui.visuals();
            painter.rect_filled(bar, 0.0, visuals.extreme_bg_color);
            if fraction > 0.0 {
                let mut filled = bar;
                filled.set_right(bar.left() + bar.width() * fraction.clamp(0.0, 1.0));
                painter.rect_filled(filled, 0.0, visuals.selection.bg_fill);
            }
        }
        if self.started.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(UPDATE_MS as u64));
        }
    }
}

/// `frameDuration`'s fixed size.
pub const FRAME_SIZE: egui::Vec2 = egui::vec2(451.0, 120.0);
/// `lcdNumber`'s geometry inside the frame.
pub const LCD_OFFSET: egui::Vec2 = egui::vec2(9.0, 10.0);
/// `lcdNumber`'s size.
pub const LCD_SIZE: egui::Vec2 = egui::vec2(430.0, 100.0);
/// `progressBarDuration`'s maximum height.
pub const BAR_MAX_HEIGHT: f32 = 4.0;
/// The fixed spacers either side of the bar.
pub const BAR_SPACER: f32 = 20.0;
/// MainWindow.ui gives the Duration panel this minimum size and a fixed
/// vertical policy, so the host should keep it at this height.
pub const PANEL_MIN_SIZE: egui::Vec2 = egui::vec2(200.0, 190.0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_duration_is_logged_as_the_original() {
        caspar_log::capture::start();
        let mut d = Duration::new(false);
        d.duration_changed(DurationChanged { duration: 0 }, 0);
        d.duration_changed(DurationChanged { duration: 65_000 }, 0);
        assert_eq!(
            caspar_log::capture::taken(),
            ["[D] DurationWidget::durationChanged 00:01:05:00"]
        );
    }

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

    // difference: panel-status/duration-countdown-without-drop-frame-notation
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
    fn a_narrow_panel_clips_instead_of_painting_over_its_neighbours() {
        let ctx = egui::Context::default();
        let mut d = Duration::new(false);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            ui.allocate_ui(egui::vec2(250.0, 190.0), |ui| {
                ui.set_max_width(250.0);
                d.ui(ui, 0, Color32::WHITE, Color32::DARK_GRAY);
            });
        });
        out.textures_delta.clear();
        assert!(!out.shapes.is_empty());
        for shape in &out.shapes {
            assert!(
                shape.clip_rect.right() <= 250.0 + 0.5,
                "{:?}",
                shape.clip_rect
            );
        }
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
