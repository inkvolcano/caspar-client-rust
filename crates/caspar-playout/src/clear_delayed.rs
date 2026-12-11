//! `clearDelayedCommands()` of every item widget: what an item drops when it
//! is taken away while something of it is still waiting.
//!
//! The original calls it from the Shotbox when a row is removed (and from
//! `RundownTreeWidget::clearDelayedCommands`, which walks an item that is
//! never set). Nothing is sent to a server: the timers are cancelled and,
//! for the items that keep them, the play flags are put back.
//!
//! The bodies differ between the widgets and each is the original's:
//!
//! * movie: scheduler, auto-loop, `paused`/`loaded`/`playing`. The autoplay
//!   flags are left as they are.
//! * still: scheduler, auto-loop, progress bar, `sendAutoPlay`, the flags.
//! * template: both schedulers, auto-loop, `loaded`. `sendAutoPlay` is left.
//! * audio, HTML, image scroller: scheduler and the flags.
//! * clear output: both of its schedulers.
//! * every other item with a scheduler: the scheduler only, so a DeckLink
//!   input, a route or a solid colour keeps `loaded`/`playing` as they were.
//! * group, gateways, separator, stop auto-loops: nothing.

use crate::control::{
    anchor::AnchorItem, blend_mode::BlendModeItem, brightness::BrightnessItem, chroma::ChromaItem,
    clip::ClipItem, commit::CommitItem, contrast::ContrastItem, crop::CropItem,
    custom_command::CustomCommandItem, fill::FillItem, gateway::GatewayItem,
    gpi_output::GpiOutputItem, grid::GridItem, http::HttpItem, keyer::KeyerItem,
    levels::LevelsItem, opacity::OpacityItem, osc_output::OscOutputItem,
    perspective::PerspectiveItem, playout_command::PlayoutCommandItem, reset::ResetItem,
    rotation::RotationItem, saturation::SaturationItem, separator::SeparatorItem,
    shell_command::ShellCommandItem, stop_auto_loops::StopAutoLoopsItem, volume::VolumeItem,
};
use crate::effect::{Effect, Scheduler};
use crate::media::{
    audio::Audio, clear_output::ClearOutput, decklink_input::DeckLinkInput,
    fade_to_black::FadeToBlack, file_recorder::FileRecorder, html::Html,
    image_scroller::ImageScroller, movie::Movie, ndi_input::NdiInput, print::Print,
    route_channel::RouteChannel, route_videolayer::RouteVideolayer, solid_color::SolidColor,
    still::Still, template::Template,
};

fn cancel_main() -> Vec<Effect> {
    vec![Effect::Cancel(Scheduler::Main)]
}

impl Movie {
    /// `RundownMovieWidget::clearDelayedCommands`.
    pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
        self.state.stopped();
        vec![Effect::Cancel(Scheduler::Main), Effect::AutoLoopStop]
    }
}

impl Still {
    /// `RundownStillWidget::clearDelayedCommands`.
    pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
        self.send_auto_play = false;
        self.state.stopped();
        vec![
            Effect::Cancel(Scheduler::Main),
            Effect::AutoLoopStop,
            Effect::StopProgress,
        ]
    }
}

impl Template {
    /// `RundownTemplateWidget::clearDelayedCommands`.
    pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
        self.loaded = false;
        vec![
            Effect::Cancel(Scheduler::Main),
            Effect::Cancel(Scheduler::Preview),
            Effect::AutoLoopStop,
        ]
    }
}

macro_rules! cancel_and_reset {
    ($($ty:ty),* $(,)?) => {$(
        impl $ty {
            /// `clearDelayedCommands`: the scheduler and the play flags.
            pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
                self.state.stopped();
                cancel_main()
            }
        }
    )*};
}
cancel_and_reset!(Audio, Html, ImageScroller);

impl ClearOutput {
    /// `RundownClearOutputWidget::clearDelayedCommands`.
    pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
        vec![
            Effect::Cancel(Scheduler::ClearChannel),
            Effect::Cancel(Scheduler::ClearVideolayer),
        ]
    }
}

macro_rules! cancel_only {
    ($($ty:ty),* $(,)?) => {$(
        impl $ty {
            /// `clearDelayedCommands`: `itemScheduler.cancel()` and nothing
            /// else.
            pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
                cancel_main()
            }
        }
    )*};
}
cancel_only!(
    DeckLinkInput,
    FadeToBlack,
    FileRecorder,
    NdiInput,
    Print,
    RouteChannel,
    RouteVideolayer,
    SolidColor,
    AnchorItem,
    BlendModeItem,
    BrightnessItem,
    ChromaItem,
    ClipItem,
    CommitItem,
    ContrastItem,
    CropItem,
    FillItem,
    GridItem,
    KeyerItem,
    LevelsItem,
    OpacityItem,
    PerspectiveItem,
    ResetItem,
    RotationItem,
    SaturationItem,
    VolumeItem,
    CustomCommandItem,
    GpiOutputItem,
    HttpItem,
    OscOutputItem,
    PlayoutCommandItem,
    ShellCommandItem,
);

macro_rules! nothing_delayed {
    ($($ty:ty),* $(,)?) => {$(
        impl $ty {
            /// `clearDelayedCommands() {}`: the item has no timers.
            pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
                Vec::new()
            }
        }
    )*};
}
nothing_delayed!(SeparatorItem, StopAutoLoopsItem, GatewayItem);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::PlayState;

    const PLAYING: PlayState = PlayState {
        loaded: false,
        loaded_channel: 0,
        paused: true,
        playing: true,
    };

    // difference: onair/cleardelayedcommands-differs-per-item-type
    #[test]
    fn a_movie_drops_its_timers_and_flags_but_keeps_its_autoplay_flags() {
        let mut movie = Movie {
            state: PLAYING,
            send_auto_play: true,
            fire_at_end_of_clip: true,
            ..Movie::default()
        };
        assert_eq!(
            movie.clear_delayed_commands(),
            [Effect::Cancel(Scheduler::Main), Effect::AutoLoopStop]
        );
        assert_eq!(movie.state, PlayState::default());
        assert!(movie.send_auto_play && movie.fire_at_end_of_clip);
    }

    #[test]
    fn a_still_also_stops_its_progress_bar_and_its_hand_over() {
        let mut still = Still {
            state: PLAYING,
            send_auto_play: true,
            ..Still::default()
        };
        assert_eq!(
            still.clear_delayed_commands(),
            [
                Effect::Cancel(Scheduler::Main),
                Effect::AutoLoopStop,
                Effect::StopProgress
            ]
        );
        assert_eq!(still.state, PlayState::default());
        assert!(!still.send_auto_play);
    }

    // difference: onair/cleardelayedcommands-differs-per-item-type
    #[test]
    fn a_template_cancels_both_schedulers_and_keeps_its_hand_over() {
        let mut template = Template {
            loaded: true,
            send_auto_play: true,
            ..Template::default()
        };
        assert_eq!(
            template.clear_delayed_commands(),
            [
                Effect::Cancel(Scheduler::Main),
                Effect::Cancel(Scheduler::Preview),
                Effect::AutoLoopStop
            ]
        );
        assert!(!template.loaded);
        assert!(template.send_auto_play);
    }

    // difference: onair/cleardelayedcommands-differs-per-item-type
    #[test]
    fn audio_resets_its_flags_and_a_solid_colour_does_not() {
        let mut audio = Audio {
            state: PLAYING,
            ..Audio::default()
        };
        assert_eq!(audio.clear_delayed_commands(), cancel_main());
        assert_eq!(audio.state, PlayState::default());

        let mut colour = SolidColor {
            state: PLAYING,
            ..SolidColor::default()
        };
        assert_eq!(colour.clear_delayed_commands(), cancel_main());
        assert_eq!(colour.state, PLAYING);
    }

    #[test]
    fn clear_output_cancels_both_of_its_schedulers() {
        let mut clear = ClearOutput::default();
        assert_eq!(
            clear.clear_delayed_commands(),
            [
                Effect::Cancel(Scheduler::ClearChannel),
                Effect::Cancel(Scheduler::ClearVideolayer)
            ]
        );
    }
}
