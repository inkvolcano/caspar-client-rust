//! One rundown item as the playout layer holds it: any of the item types of
//! `caspar-playout`, behind one set of calls.
//!
//! `caspar-playout` ports each item widget as its own type with the
//! `execute*` methods that widget has. [`PlayItem`] is the widget seen as an
//! `AbstractRundownWidget`: `execute` for `executeCommand`, [`PlayItem::fire`]
//! for the slots its timers are connected to, [`PlayItem::auto_loop_fired`]
//! for the auto-loop's `firePlay`, and `clear_delayed_commands`. Which slot a
//! timer runs is per widget, and is the original's `QObject::connect` list:
//!
//! * most items: play timer -> `executePlay`, stop timer -> `executeStop`;
//! * template: also update timer -> `executeUpdate`, and the preview
//!   scheduler's play and stop -> `executePlayPreview`, `executeStopPreview`;
//! * custom command: also update timer -> `executeUpdate`;
//! * clear output: its two play timers -> `executeClearChannel` and
//!   `executeClearVideolayer`, no stop timer;
//! * grid and playout command: play timer only.

use caspar_playout::control::{
    anchor::AnchorItem, blend_mode::BlendModeItem, brightness::BrightnessItem, chroma::ChromaItem,
    clip::ClipItem, commit::CommitItem, contrast::ContrastItem, crop::CropItem,
    custom_command::CustomCommandItem, fill::FillItem, gateway::GatewayItem,
    gpi_output::GpiOutputItem, grid::GridItem, http::HttpItem, keyer::KeyerItem,
    levels::LevelsItem, opacity::OpacityItem, osc_output::OscOutputItem,
    perspective::PerspectiveItem, playout_command::PlayoutCommandItem, reset::ResetItem,
    rotation::RotationItem, saturation::SaturationItem, separator::SeparatorItem,
    shell_command::ShellCommandItem, stop_auto_loops::StopAutoLoopsItem, volume::VolumeItem,
};
use caspar_playout::media::{
    audio::Audio, clear_output::ClearOutput, decklink_input::DeckLinkInput,
    fade_to_black::FadeToBlack, file_recorder::FileRecorder, html::Html,
    image_scroller::ImageScroller, movie::Movie, ndi_input::NdiInput, print::Print,
    route_channel::RouteChannel, route_videolayer::RouteVideolayer, solid_color::SolidColor,
    still::Still, template::Template, Context,
};
use caspar_playout::{Effect, PlayoutType};

use crate::env::Env;
use crate::group::GroupItem;
use crate::timers::{SchedulerId, TimerKind};

/// What an item's `executeCommand` needs besides its [`Context`].
pub struct Outside<'a> {
    /// The servers, shadows and settings.
    pub env: &'a dyn Env,
    /// Whether the program this item started is still running (shell
    /// command items).
    pub shell_running: bool,
}

macro_rules! play_item {
    (
        layer { $($layer:ident($layer_ty:ty)),* $(,)? }
        mixer { $($mixer:ident($mixer_ty:ty)),* $(,)? }
        other { $($other:ident($other_ty:ty)),* $(,)? }
    ) => {
        /// A rundown item of any type, with the play state its widget kept.
        #[derive(Debug, Clone, PartialEq)]
        pub enum PlayItem {
            $(#[doc = concat!("A layer item: `", stringify!($layer_ty), "`.")] $layer($layer_ty),)*
            $(#[doc = concat!("A mixer item: `", stringify!($mixer_ty), "`.")] $mixer($mixer_ty),)*
            $(#[doc = concat!("An item of another kind: `", stringify!($other_ty), "`.")] $other($other_ty),)*
        }

        $(impl From<$layer_ty> for PlayItem {
            fn from(item: $layer_ty) -> Self { PlayItem::$layer(item) }
        })*
        $(impl From<$mixer_ty> for PlayItem {
            fn from(item: $mixer_ty) -> Self { PlayItem::$mixer(item) }
        })*
        $(impl From<$other_ty> for PlayItem {
            fn from(item: $other_ty) -> Self { PlayItem::$other(item) }
        })*

        impl PlayItem {
            /// The item's settings were read again from its command: take
            /// them, and keep what the widget kept between commands (loaded,
            /// playing, paused, the autoplay flags). An item that changed
            /// type starts over.
            pub fn adopt(&mut self, fresh: PlayItem) {
                match (&mut *self, fresh) {
                    (PlayItem::Movie(old), PlayItem::Movie(new)) => {
                        old.command = new.command;
                        old.label = new.label;
                    }
                    (PlayItem::Still(old), PlayItem::Still(new)) => {
                        old.command = new.command;
                        old.label = new.label;
                    }
                    (PlayItem::Template(old), PlayItem::Template(new)) => {
                        // A one-shot invoke label waiting on the old command
                        // was set through it and is part of the new one.
                        old.command = new.command;
                        old.label = new.label;
                    }
                    (PlayItem::Audio(old), PlayItem::Audio(new)) => old.command = new.command,
                    (PlayItem::DeckLinkInput(old), PlayItem::DeckLinkInput(new)) => {
                        old.command = new.command
                    }
                    (PlayItem::FadeToBlack(old), PlayItem::FadeToBlack(new)) => {
                        old.command = new.command
                    }
                    (PlayItem::Html(old), PlayItem::Html(new)) => old.command = new.command,
                    // `recording` is the widget's, kept between commands.
                    (PlayItem::FileRecorder(old), PlayItem::FileRecorder(new)) => {
                        old.command = new.command
                    }
                    (PlayItem::ImageScroller(old), PlayItem::ImageScroller(new)) => {
                        old.command = new.command
                    }
                    (PlayItem::NdiInput(old), PlayItem::NdiInput(new)) => {
                        old.command = new.command
                    }
                    (PlayItem::RouteChannel(old), PlayItem::RouteChannel(new)) => {
                        old.command = new.command
                    }
                    (PlayItem::RouteVideolayer(old), PlayItem::RouteVideolayer(new)) => {
                        old.command = new.command
                    }
                    (PlayItem::SolidColor(old), PlayItem::SolidColor(new)) => {
                        old.command = new.command
                    }
                    (_, fresh) => *self = fresh,
                }
            }

            /// `executeCommand`.
            pub fn execute(
                &mut self,
                action: PlayoutType,
                ctx: &Context,
                outside: &Outside,
            ) -> Vec<Effect> {
                match self {
                    $(PlayItem::$layer(item) => item.execute(action, ctx),)*
                    $(PlayItem::$mixer(item) => item.execute(action, ctx),)*
                    PlayItem::Print(item) => item.execute(action, ctx),
                    PlayItem::ClearOutput(item) => item.execute(action, ctx),
                    PlayItem::CustomCommand(item) => item.execute(action, ctx),
                    PlayItem::GpiOutput(item) => {
                        item.execute(action, ctx, outside.env.gpi_connected())
                    }
                    PlayItem::Http(item) => item.execute(action, ctx),
                    PlayItem::OscOutput(item) => {
                        let output = outside.env.osc_output(&item.output);
                        item.execute(action, ctx, &output)
                    }
                    PlayItem::PlayoutCommand(item) => item.execute(action),
                    PlayItem::ShellCommand(item) => item.execute(
                        action,
                        ctx,
                        outside.env.settings().allow_shell_commands,
                        outside.shell_running,
                    ),
                    PlayItem::StopAutoLoops(item) => item.execute(action, ctx),
                    // Neither sends nor schedules anything.
                    PlayItem::Separator(item) => {
                        item.execute();
                        Vec::new()
                    }
                    PlayItem::Gateway(item) => {
                        item.execute();
                        Vec::new()
                    }
                    PlayItem::Group(item) => item.execute(action, ctx),
                }
            }

            /// The slot a timer of this item is connected to. A timer the
            /// widget connects to nothing gives nothing.
            pub fn fire(&mut self, kind: TimerKind, ctx: &Context, outside: &Outside) -> Vec<Effect> {
                use SchedulerId::*;
                use TimerKind::*;
                match (self, kind) {
                    (PlayItem::Template(item), Update(Main)) => item.execute_update(ctx),
                    (PlayItem::Template(item), Play(Preview)) => item.execute_play_preview(ctx),
                    (PlayItem::Template(item), Stop(Preview)) => item.execute_stop_preview(ctx),
                    $((PlayItem::$layer(item), Play(Main)) => item.execute_play(ctx),)*
                    $((PlayItem::$layer(item), Stop(Main)) => item.execute_stop(ctx),)*
                    $((PlayItem::$mixer(item), Play(Main)) => item.execute_play(ctx),)*
                    // Grid connects no stop timer; `execute_stop` knows.
                    $((PlayItem::$mixer(item), Stop(Main)) => item.execute_stop(ctx),)*
                    (PlayItem::Print(item), Play(Main)) => item.execute_play(ctx),
                    (PlayItem::Print(item), Stop(Main)) => item.execute_stop(),
                    (PlayItem::ClearOutput(item), Play(ClearChannel)) => {
                        item.execute_clear_channel(ctx)
                    }
                    (PlayItem::ClearOutput(item), Play(ClearVideolayer)) => {
                        item.execute_clear_videolayer(ctx)
                    }
                    (PlayItem::CustomCommand(item), Play(Main)) => item.execute_play(ctx),
                    (PlayItem::CustomCommand(item), Stop(Main)) => item.execute_stop(ctx),
                    (PlayItem::CustomCommand(item), Update(Main)) => item.execute_update(ctx),
                    (PlayItem::GpiOutput(item), Play(Main)) => item.execute_play(ctx),
                    (PlayItem::GpiOutput(item), Stop(Main)) => item.execute_stop(),
                    (PlayItem::Http(item), Play(Main)) => item.execute_play(ctx),
                    (PlayItem::Http(item), Stop(Main)) => item.execute_stop(),
                    (PlayItem::OscOutput(item), Play(Main)) => {
                        let output = outside.env.osc_output(&item.output);
                        item.execute_play(ctx, &output)
                    }
                    (PlayItem::OscOutput(item), Stop(Main)) => item.execute_stop(),
                    (PlayItem::PlayoutCommand(item), Play(Main)) => item.execute_play(ctx),
                    (PlayItem::ShellCommand(item), Play(Main)) => {
                        item.execute_play(ctx, outside.env.settings().allow_shell_commands)
                    }
                    (PlayItem::ShellCommand(item), Stop(Main)) => {
                        item.execute_stop(outside.shell_running)
                    }
                    _ => Vec::new(),
                }
            }

            /// `clearDelayedCommands`.
            pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
                match self {
                    $(PlayItem::$layer(item) => item.clear_delayed_commands(),)*
                    $(PlayItem::$mixer(item) => item.clear_delayed_commands(),)*
                    $(PlayItem::$other(item) => item.clear_delayed_commands(),)*
                }
            }
        }
    };
}

play_item! {
    layer {
        Audio(Audio),
        DeckLinkInput(DeckLinkInput),
        FadeToBlack(FadeToBlack),
        FileRecorder(FileRecorder),
        Html(Html),
        ImageScroller(ImageScroller),
        Movie(Movie),
        NdiInput(NdiInput),
        RouteChannel(RouteChannel),
        RouteVideolayer(RouteVideolayer),
        SolidColor(SolidColor),
        Still(Still),
        Template(Template),
    }
    mixer {
        Anchor(AnchorItem),
        BlendMode(BlendModeItem),
        Brightness(BrightnessItem),
        Chroma(ChromaItem),
        Clip(ClipItem),
        Commit(CommitItem),
        Contrast(ContrastItem),
        Crop(CropItem),
        Fill(FillItem),
        Grid(GridItem),
        Keyer(KeyerItem),
        Levels(LevelsItem),
        Opacity(OpacityItem),
        Perspective(PerspectiveItem),
        Reset(ResetItem),
        Rotation(RotationItem),
        Saturation(SaturationItem),
        Volume(VolumeItem),
    }
    other {
        Print(Print),
        ClearOutput(ClearOutput),
        CustomCommand(CustomCommandItem),
        GpiOutput(GpiOutputItem),
        Http(HttpItem),
        OscOutput(OscOutputItem),
        PlayoutCommand(PlayoutCommandItem),
        ShellCommand(ShellCommandItem),
        StopAutoLoops(StopAutoLoopsItem),
        Separator(SeparatorItem),
        Gateway(GatewayItem),
        Group(GroupItem),
    }
}

impl PlayItem {
    /// The auto-loop controller's `firePlay`. `None` for an item that has
    /// no auto-loop.
    pub fn auto_loop_fired(&mut self, ctx: &Context) -> Option<Vec<Effect>> {
        match self {
            PlayItem::Movie(item) => Some(item.auto_loop_fired(ctx)),
            PlayItem::Still(item) => Some(item.auto_loop_fired(ctx)),
            PlayItem::Template(item) => Some(item.auto_loop_fired(ctx)),
            PlayItem::Group(item) => Some(item.auto_loop_fired()),
            _ => None,
        }
    }

    /// The channel and layer an auto-loop is tied to, with whether the
    /// device takes part in the match (it does not for a group).
    pub fn loop_target(&self) -> Option<LoopTarget> {
        let (channel, videolayer, group) = match self {
            PlayItem::Movie(item) => (item.command.channel, item.command.videolayer, false),
            PlayItem::Still(item) => (item.command.channel, item.command.videolayer, false),
            PlayItem::Template(item) => (item.command.channel, item.command.videolayer, false),
            PlayItem::Group(item) => (item.channel, item.videolayer, true),
            _ => return None,
        };
        Some(LoopTarget {
            channel,
            videolayer,
            group,
        })
    }
}

/// See [`PlayItem::loop_target`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopTarget {
    /// The item's effective channel.
    pub channel: i32,
    /// The item's effective video layer.
    pub videolayer: i32,
    /// Whether the item is a group; a group's loop matches any device.
    pub group: bool,
}
