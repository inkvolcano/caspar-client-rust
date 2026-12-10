//! When a playing item tells the rundown that the next may start.
//!
//! This is the part of `RundownMovieWidget` and `RundownStillWidget` that
//! feeds autoplay: the flags behind `AutoPlayRundownItemEvent`. The rest of
//! those widgets (what Play sends to the server) belongs to the layer that
//! knows the command types.

/// What a movie reports after one OSC time update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MovieReport {
    /// The movie has started: call `Rundown::auto_play_item` so the next
    /// movie can be loaded behind it.
    pub started: bool,
    /// The movie is within two frames of its end, and had been asked to say
    /// so: call `Rundown::auto_play_item` again.
    pub ending: bool,
}

impl MovieReport {
    /// Whether any.
    pub fn any(self) -> bool {
        self.started || self.ending
    }
}

/// `sendAutoPlay`, `hasSentAutoPlay` and `fireAtEndOfClip` of
/// `RundownMovieWidget`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MovieAutoPlay {
    send_auto_play: bool,
    has_sent_auto_play: bool,
    fire_at_end_of_clip: bool,
}

impl MovieAutoPlay {
    /// Creates a `MovieAutoPlay` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// `executePlay` and `executeNext`: the movie was started. With AutoPlay
    /// it will report once the server shows it running.
    pub fn started(&mut self, auto_play: bool) {
        self.has_sent_auto_play = false;
        self.fire_at_end_of_clip = false;
        if auto_play {
            self.send_auto_play = true;
        }
    }

    /// `executeStop`.
    pub fn stopped(&mut self) {
        self.send_auto_play = false;
        self.fire_at_end_of_clip = false;
        self.has_sent_auto_play = false;
    }

    /// `executeLoad`.
    pub fn loaded(&mut self) {
        self.send_auto_play = false;
    }

    /// `executeClearVideolayer` and `executeClearChannel`. A request to
    /// report at the end survives a clear, as it does in the original.
    pub fn cleared(&mut self) {
        self.send_auto_play = false;
        self.has_sent_auto_play = false;
    }

    /// `requestEndOfClipAutoPlay`: [`crate::Effect::RequestEndOfClip`].
    pub fn request_end_of_clip(&mut self) {
        self.fire_at_end_of_clip = true;
    }

    /// Whether waits for end of clip.
    pub fn waits_for_end_of_clip(&self) -> bool {
        self.fire_at_end_of_clip
    }

    /// `updateOscWidget`, once a complete set of OSC values for this file is
    /// in: `time` and `total_clip` are the server's `file/time` and the second
    /// value of `file/clip`, `remaining` is `ClipWindow::remaining`, all in
    /// seconds.
    ///
    /// The two reports never come from the same update: the first one may
    /// have just asked for the second, on values that are still those of the
    /// clip's first frames. The end is only believed after a second of
    /// playing, for the same reason.
    pub fn osc_update(
        &mut self,
        time: f64,
        total_clip: f64,
        frames_per_second: f64,
        remaining: f64,
    ) -> MovieReport {
        let mut report = MovieReport::default();
        if self.send_auto_play && !self.has_sent_auto_play {
            self.send_auto_play = false;
            self.has_sent_auto_play = true;
            report.started = true;
            return report;
        }
        if self.fire_at_end_of_clip && total_clip > 0.0 && time > 1.0 {
            let frame_time = 1.0 / frames_per_second;
            if remaining <= frame_time * 2.0 {
                self.fire_at_end_of_clip = false;
                report.ending = true;
            }
        }
        report
    }
}

/// What a still's duration running out means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StillStop {
    /// The still is part of an autoplay chain: call
    /// `Rundown::auto_play_item` and send nothing to the server, so the next
    /// item replaces the still with its own transition.
    HandOver,
    /// Stop the layer.
    Stop,
}

/// `sendAutoPlay` of `RundownStillWidget`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StillAutoPlay {
    send_auto_play: bool,
}

impl StillAutoPlay {
    /// Creates a `StillAutoPlay` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Any command but Play cancels a hand-over that was waiting, along with
    /// the item's timers.
    pub fn other_command(&mut self) {
        self.send_auto_play = false;
    }

    /// Play was scheduled: with a duration and AutoPlay, the duration running
    /// out hands over to the next item.
    pub fn play_scheduled(&mut self, duration: i32, auto_play: bool) {
        if duration > 0 && auto_play {
            self.send_auto_play = true;
        }
    }

    /// `executeStop`, from the duration timer or from the operator.
    pub fn stop(&mut self) -> StillStop {
        if self.send_auto_play {
            self.send_auto_play = false;
            StillStop::HandOver
        } else {
            StillStop::Stop
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPS: f64 = 25.0;

    #[test]
    fn a_report_is_anything_when_either_part_is() {
        let report = |started, ending| MovieReport { started, ending }.any();
        assert!(!report(false, false));
        assert!(report(true, false));
        assert!(report(false, true));
        assert!(report(true, true));
    }

    #[test]
    fn a_clear_disarms_the_start_but_not_the_end_request() {
        let mut movie = MovieAutoPlay::new();
        movie.started(true);
        movie.cleared();
        assert!(!movie.osc_update(0.5, 10.0, FPS, 9.5).started);
        assert!(!movie.waits_for_end_of_clip());
        movie.request_end_of_clip();
        assert!(movie.waits_for_end_of_clip());
        movie.cleared();
        assert!(movie.waits_for_end_of_clip());
        // The end is not reported in the first second, even at the end.
        assert!(!movie.osc_update(1.0, 1.04, FPS, 0.04).ending);
        assert!(movie.osc_update(1.01, 1.05, FPS, 0.04).ending);
        assert!(!movie.waits_for_end_of_clip());
    }

    #[test]
    fn a_movie_without_auto_play_reports_nothing() {
        let mut movie = MovieAutoPlay::new();
        movie.started(false);
        assert!(!movie.osc_update(0.5, 10.0, FPS, 9.5).any());
        assert!(!movie.osc_update(9.99, 10.0, FPS, 0.01).any());
    }

    #[test]
    fn a_movie_with_auto_play_reports_its_start_once() {
        let mut movie = MovieAutoPlay::new();
        movie.started(true);
        assert_eq!(
            movie.osc_update(0.04, 10.0, FPS, 9.96),
            MovieReport {
                started: true,
                ending: false
            }
        );
        assert!(!movie.osc_update(0.08, 10.0, FPS, 9.92).any());
    }

    #[test]
    fn the_end_is_reported_within_two_frames_when_asked() {
        let mut movie = MovieAutoPlay::new();
        movie.started(true);
        movie.osc_update(0.04, 10.0, FPS, 9.96);
        movie.request_end_of_clip();
        assert!(!movie.osc_update(5.0, 10.0, FPS, 5.0).any());
        assert!(!movie.osc_update(9.9, 10.0, FPS, 0.1).any());
        assert_eq!(
            movie.osc_update(9.92, 10.0, FPS, 0.08),
            MovieReport {
                started: false,
                ending: true
            }
        );
        assert!(!movie.osc_update(9.96, 10.0, FPS, 0.04).any());
    }

    #[test]
    fn the_end_is_not_reported_in_the_update_that_reports_the_start() {
        let mut movie = MovieAutoPlay::new();
        movie.started(true);
        movie.request_end_of_clip();
        let report = movie.osc_update(9.99, 10.0, FPS, 0.01);
        assert_eq!(
            report,
            MovieReport {
                started: true,
                ending: false
            }
        );
        assert!(movie.osc_update(9.99, 10.0, FPS, 0.01).ending);
    }

    #[test]
    fn the_end_is_not_believed_in_the_first_second_or_without_a_clip_length() {
        let mut movie = MovieAutoPlay::new();
        movie.request_end_of_clip();
        assert!(!movie.osc_update(0.9, 10.0, FPS, 0.0).any());
        assert!(!movie.osc_update(5.0, 0.0, FPS, 0.0).any());
        assert!(movie.waits_for_end_of_clip());
    }

    #[test]
    fn a_stop_forgets_everything_and_a_new_play_starts_over() {
        let mut movie = MovieAutoPlay::new();
        movie.started(true);
        movie.request_end_of_clip();
        movie.stopped();
        assert!(!movie.osc_update(9.99, 10.0, FPS, 0.01).any());
        movie.started(true);
        assert!(movie.osc_update(0.04, 10.0, FPS, 9.96).started);
    }

    #[test]
    fn a_load_cancels_the_start_report() {
        let mut movie = MovieAutoPlay::new();
        movie.started(true);
        movie.loaded();
        assert!(!movie.osc_update(0.04, 10.0, FPS, 9.96).any());
    }

    #[test]
    fn a_clear_keeps_a_request_for_the_end() {
        let mut movie = MovieAutoPlay::new();
        movie.request_end_of_clip();
        movie.cleared();
        assert!(movie.waits_for_end_of_clip());
    }

    #[test]
    fn a_still_hands_over_when_it_has_a_duration_and_auto_play() {
        let mut still = StillAutoPlay::new();
        still.play_scheduled(3000, true);
        assert_eq!(still.stop(), StillStop::HandOver);
        assert_eq!(still.stop(), StillStop::Stop);
    }

    #[test]
    fn a_still_without_either_is_stopped() {
        let mut still = StillAutoPlay::new();
        still.play_scheduled(0, true);
        assert_eq!(still.stop(), StillStop::Stop);
        still.play_scheduled(3000, false);
        assert_eq!(still.stop(), StillStop::Stop);
    }

    #[test]
    fn another_command_cancels_a_waiting_hand_over() {
        let mut still = StillAutoPlay::new();
        still.play_scheduled(3000, true);
        still.other_command();
        assert_eq!(still.stop(), StillStop::Stop);
    }
}
