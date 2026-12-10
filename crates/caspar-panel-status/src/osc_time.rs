//! `src/Widgets/OscTimeWidget`: the time, in and out points and progress a
//! rundown row shows while its clip plays, from OSC.
//!
//! The row feeds it with the setters as OSC arrives; when updates stop for
//! half a second (and the clip is not paused) it resets itself.

use egui::Color32;

/// `Osc::DEFAULT_TIME`.
pub const DEFAULT_TIME: &str = "00:00:00:00";
/// Updates stopping for this long ends the display.
pub const CHECK_MS: i64 = 500;

/// "00:00:00:00", or "00:00:00.00" in drop-frame notation.
pub fn zero_time(use_drop_frame_notation: bool) -> String {
    format!(
        "00:00:00{}",
        if use_drop_frame_notation {
            ".00"
        } else {
            ":00"
        }
    )
}

/// `QProgressBar`'s range and value, with its rule that a value outside the
/// range is ignored (unless the range is 0..0), and `reset` leaving it empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// The range's start.
    pub minimum: i32,
    /// The range's end.
    pub maximum: i32,
    /// `None` after `reset()`: nothing drawn.
    pub value: Option<i32>,
}

impl Default for Progress {
    fn default() -> Self {
        Progress {
            minimum: 0,
            maximum: 100,
            value: None,
        }
    }
}

impl Progress {
    /// `setRange`.
    pub fn set_range(&mut self, minimum: i32, maximum: i32) {
        self.minimum = minimum;
        self.maximum = maximum.max(minimum);
        if let Some(v) = self.value {
            if v < self.minimum || v > self.maximum {
                self.value = None;
            }
        }
    }

    /// `setValue`: ignored outside the range.
    pub fn set_value(&mut self, value: i32) {
        if (value > self.maximum || value < self.minimum)
            && (self.maximum != 0 || self.minimum != 0)
        {
            return;
        }
        self.value = Some(value);
    }

    /// `reset`: nothing drawn.
    pub fn reset(&mut self) {
        self.value = None;
    }

    /// How full the bar is, 0 to 1.
    pub fn fraction(&self) -> f32 {
        match self.value {
            Some(v) if self.maximum > self.minimum => {
                (v - self.minimum) as f32 / (self.maximum - self.minimum) as f32
            }
            _ => 0.0,
        }
    }
}

/// The OSC time display of one rundown row.
#[derive(Debug, Clone, PartialEq)]
pub struct OscTime {
    /// Whether timecodes use drop-frame notation.
    pub use_drop_frame_notation: bool,
    /// Whether the in and out points are hidden by setting.
    pub disable_in_out_points: bool,
    /// Whether the display is shown.
    pub visible: bool,
    /// Whether the progress bar is shown.
    pub progress_visible: bool,
    /// Whether the in and out points are shown.
    pub in_out_visible: bool,
    /// The time shown.
    pub time_text: String,
    /// The in point.
    pub in_text: String,
    /// The out point.
    pub out_text: String,
    /// The progress bar.
    pub progress: Progress,
    /// Whether the row records.
    pub recording: bool,
    /// Whether the row only records (no bar, no in and out).
    pub record_only: bool,
    /// Compact view: the bar alone.
    pub compact: bool,
    fps: f64,
    timestamp: i64,
    paused: bool,
    start_time: String,
    reverse: bool,
    check_at: Option<i64>,
}

impl OscTime {
    /// From UseDropFrameNotation and DisableInAndOutPoints.
    pub fn new(use_drop_frame_notation: bool, disable_in_out_points: bool) -> Self {
        let zero = zero_time(use_drop_frame_notation);
        OscTime {
            use_drop_frame_notation,
            disable_in_out_points,
            visible: false,
            progress_visible: false,
            in_out_visible: !disable_in_out_points,
            time_text: zero.clone(),
            in_text: zero.clone(),
            out_text: zero,
            progress: Progress::default(),
            recording: false,
            record_only: false,
            compact: false,
            fps: 0.0,
            timestamp: 0,
            paused: false,
            start_time: String::new(),
            reverse: false,
            check_at: None,
        }
    }

    fn timecode(&self, seconds: f64) -> String {
        caspar_common::timecode::from_seconds(seconds, self.fps, self.use_drop_frame_notation)
    }

    /// `setRecording`.
    pub fn set_recording(&mut self, enabled: bool) {
        self.recording = enabled;
    }

    /// `setRecordOnly`: hides the bar and the in and out points.
    pub fn set_record_only(&mut self, enabled: bool) {
        self.record_only = enabled;
        self.in_out_visible = !enabled;
        self.progress_visible = !enabled;
    }

    /// The frame rate times are counted in; zero when not playing.
    pub fn fps(&self) -> f64 {
        self.fps
    }

    /// Sets the frame rate times are counted in.
    pub fn set_frames_per_second(&mut self, fps: f64) {
        self.fps = fps;
    }

    /// `reset`: back to the start time, unless paused.
    pub fn reset(&mut self) {
        if self.paused {
            return;
        }
        self.fps = 0.0;
        self.timestamp = 0;
        self.progress.reset();
        if self.start_time.is_empty() {
            self.visible = false;
            self.time_text = DEFAULT_TIME.to_string();
        } else {
            self.progress_visible = false;
            self.time_text = self.start_time.clone();
        }
    }

    /// Sets the time shown from the server's current time.
    pub fn set_time(&mut self, current_time: f64, now: i64) {
        if self.fps == 0.0 {
            return;
        }
        self.visible = true;
        self.time_text = self.timecode(current_time);
        if !self.record_only {
            if self.timestamp == 0 {
                self.check_at = Some(now + CHECK_MS);
            }
            self.timestamp = now;
        }
    }

    /// `setStartTime`: what is shown before playing; `reverse` counts down.
    pub fn set_start_time(&mut self, start_time: &str, reverse: bool) {
        if start_time.is_empty() {
            return;
        }
        self.start_time = start_time.to_string();
        self.reverse = reverse;
        self.time_text = self.start_time.clone();
        if reverse {
            let max = self.progress.maximum;
            self.progress.set_value(max);
        }
        self.visible = true;
    }

    /// Sets the in and out points.
    pub fn set_in_out_time(&mut self, in_time: f64, out_time: f64) {
        if self.fps == 0.0 {
            return;
        }
        self.visible = true;
        self.in_text = self.timecode(in_time);
        self.out_text = self.timecode(out_time);
        self.progress
            .set_range((in_time * self.fps) as i32, (out_time * self.fps) as i32);
    }

    /// Moves the progress bar.
    pub fn set_progress(&mut self, current_time: f64) {
        if self.fps == 0.0 {
            return;
        }
        self.visible = true;
        self.progress_visible = true;
        self.progress.set_value((current_time * self.fps) as i32);
    }

    /// `setPaused`.
    pub fn set_paused(&mut self, paused: bool) {
        if self.fps == 0.0 {
            return;
        }
        self.paused = paused;
        if paused && !self.progress_visible {
            self.progress_visible = true;
        }
    }

    /// `setCompactView`: the bar alone, thinner.
    pub fn set_compact_view(&mut self, compact: bool) {
        self.compact = compact;
        self.in_out_visible = if compact {
            false
        } else {
            !self.disable_in_out_points
        };
    }

    /// `checkState`, every half second after the first update.
    pub fn tick(&mut self, now: i64) {
        let Some(at) = self.check_at else {
            return;
        };
        if now < at {
            return;
        }
        if !self.paused && now - self.timestamp >= CHECK_MS {
            self.check_at = None;
            self.reset();
            return;
        }
        self.check_at = Some(now + CHECK_MS);
    }

    /// Whether [`tick`](Self::tick) has work to do.
    pub fn needs_ticks(&self) -> bool {
        self.check_at.is_some()
    }

    /// Draws the display for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, now: i64) {
        self.tick(now);
        if !self.visible {
            return;
        }
        // OscTimeWidget.ui places its children by hand in a 220x31 widget:
        // the progress bar 89x24 at (64, 3) (11 px high in compact view),
        // the time centred over it in an 81x20 label at (68, 5), the in and
        // out points in 67x16 labels at (2, 8) and (151, 8). Extended.css:
        // 13 px time, 11 px light grey points, a 1 px lime border and a
        // green chunk.
        let height = if self.compact { 11.0 } else { 31.0 };
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width().max(220.0), height),
            egui::Sense::hover(),
        );
        let painter = ui.painter_at(rect);
        let at = |x: f32, y: f32, w: f32, h: f32| {
            egui::Rect::from_min_size(rect.min + egui::vec2(x, y), egui::vec2(w, h))
        };
        if self.progress_visible && !self.record_only {
            let bar = if self.compact {
                at(64.0, 0.0, 89.0, 11.0)
            } else {
                at(64.0, 3.0, 89.0, 24.0)
            };
            painter.rect_filled(bar, 0.0, ui.visuals().extreme_bg_color);
            let inner = bar.shrink(1.0);
            let fraction = self.progress.fraction().clamp(0.0, 1.0);
            if fraction > 0.0 {
                let mut chunk = inner;
                chunk.set_width(inner.width() * fraction);
                painter.rect_filled(chunk, 0.0, Color32::from_rgb(0, 128, 0));
            }
            painter.rect_stroke(
                bar.shrink(0.5),
                0.0,
                egui::Stroke::new(1.0, Color32::from_rgb(0, 255, 0)),
                egui::StrokeKind::Middle,
            );
        }
        if !self.compact {
            let colour = if self.recording {
                Color32::RED
            } else {
                ui.visuals().text_color()
            };
            painter.text(
                at(68.0, 5.0, 81.0, 20.0).center(),
                egui::Align2::CENTER_CENTER,
                &self.time_text,
                egui::FontId::proportional(13.0),
                colour,
            );
            if self.in_out_visible && !self.record_only {
                let points = egui::FontId::proportional(11.0);
                let grey = Color32::from_rgb(190, 190, 190);
                painter.text(
                    at(2.0, 8.0, 67.0, 16.0).left_center(),
                    egui::Align2::LEFT_CENTER,
                    &self.in_text,
                    points.clone(),
                    grey,
                );
                painter.text(
                    at(151.0, 8.0, 67.0, 16.0).right_center(),
                    egui::Align2::RIGHT_CENTER,
                    &self.out_text,
                    points,
                    grey,
                );
            }
        }
        if self.needs_ticks() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(CHECK_MS as u64));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_hidden_at_zero() {
        let t = OscTime::new(false, false);
        assert!(!t.visible && !t.progress_visible && t.in_out_visible);
        assert_eq!(t.time_text, "00:00:00:00");
        assert_eq!(OscTime::new(true, true).time_text, "00:00:00.00");
        assert!(!OscTime::new(true, true).in_out_visible);
    }

    #[test]
    fn nothing_shows_without_a_rate() {
        let mut t = OscTime::new(false, false);
        t.set_time(5.0, 0);
        t.set_progress(5.0);
        assert!(!t.visible);
    }

    #[test]
    fn plays_then_resets_when_updates_stop() {
        let mut t = OscTime::new(false, false);
        t.set_frames_per_second(25.0);
        t.set_in_out_time(0.0, 10.0);
        t.set_time(1.0, 1000);
        t.set_progress(1.0);
        assert!(t.visible && t.progress_visible);
        assert_eq!(
            t.time_text,
            caspar_common::timecode::from_seconds(1.0, 25.0, false)
        );
        assert_eq!(
            t.out_text,
            caspar_common::timecode::from_seconds(10.0, 25.0, false)
        );
        assert_eq!(
            t.progress,
            Progress {
                minimum: 0,
                maximum: 250,
                value: Some(25)
            }
        );

        t.set_time(1.2, 1400);
        t.tick(1500);
        assert!(t.visible, "updated 100 ms ago");
        t.tick(2000);
        assert!(!t.visible, "nothing for half a second");
        assert_eq!(t.time_text, DEFAULT_TIME);
        assert_eq!(t.progress.value, None);
    }

    #[test]
    fn a_paused_clip_keeps_its_display() {
        let mut t = OscTime::new(false, false);
        t.set_frames_per_second(25.0);
        t.set_time(1.0, 0);
        t.set_paused(true);
        t.tick(5000);
        assert!(t.visible && t.progress_visible);
        t.set_paused(false);
        t.tick(5500);
        assert!(!t.visible);
    }

    #[test]
    fn a_start_time_stays_after_reset() {
        let mut t = OscTime::new(false, false);
        t.set_start_time("00:01:00:00", false);
        t.set_frames_per_second(25.0);
        t.set_time(3.0, 0);
        t.set_progress(3.0);
        t.tick(600);
        assert!(t.visible && !t.progress_visible);
        assert_eq!(t.time_text, "00:01:00:00");
    }

    #[test]
    fn progress_ignores_values_outside_its_range() {
        let mut p = Progress::default();
        p.set_range(50, 100);
        p.set_value(10);
        assert_eq!(p.value, None);
        p.set_value(75);
        assert_eq!(p.fraction(), 0.5);
        let mut zero = Progress {
            minimum: 0,
            maximum: 0,
            value: None,
        };
        zero.set_value(7);
        assert_eq!(zero.value, Some(7), "a 0..0 bar takes anything");
    }

    #[test]
    fn record_only_and_compact() {
        let mut t = OscTime::new(false, true);
        t.set_record_only(true);
        assert!(!t.in_out_visible && !t.progress_visible);
        t.set_compact_view(false);
        assert!(
            !t.in_out_visible,
            "in and out points stay off when disabled"
        );
    }
}
