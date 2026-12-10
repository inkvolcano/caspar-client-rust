//! [`PlayoutSource`] for `caspar_commands::Command`: a rundown row of the
//! real client as the item its widget is when it acts.
//!
//! The field-for-field conversions are `caspar_playout::from_commands`. What
//! is added here is what the widget has besides its command: the row's label
//! (the Auto-Loop countdown shows it) and, for the three gateway types that
//! share one command class, which gateway the row is.

use caspar_commands::Command;
use caspar_playout::control::gateway::{GatewayItem, GatewayKind};
use caspar_playout::control::http::HttpItem;
use caspar_playout::media::{
    audio::Audio, clear_output::ClearOutput, decklink_input::DeckLinkInput,
    fade_to_black::FadeToBlack, file_recorder::FileRecorder, html::Html,
    image_scroller::ImageScroller, movie::Movie, ndi_input::NdiInput, print::Print,
    route_channel::RouteChannel, route_videolayer::RouteVideolayer, solid_color::SolidColor,
    still::Still, template::Template,
};
use caspar_rundown::Item;

use crate::group::GroupItem;
use crate::item::PlayItem;
use crate::player::PlayoutSource;

impl PlayoutSource for Command {
    /// The template's pending invoke override is used once, as
    /// `takePendingInvokeOverride` in the original.
    fn invoke_executed(&mut self) {
        if let Command::Template(c) = self {
            c.take_pending_invoke_override();
        }
    }

    fn is_movie(item: &Item<Self>) -> bool {
        matches!(item.command, Command::Movie(_))
    }

    fn movie_name_and_loop(item: &Item<Self>) -> Option<(std::borrow::Cow<'_, str>, bool)> {
        // Borrowed: asked for every movie OSC message.
        match &item.command {
            Command::Movie(c) => Some((c.video_name().into(), c.looping())),
            _ => None,
        }
    }

    fn play_item(item: &Item<Self>) -> Option<PlayItem> {
        let label = || item.label.clone();
        Some(match &item.command {
            // ---- items with a label and autoplay state ----
            Command::Movie(c) => Movie {
                command: c.into(),
                label: label(),
                ..Movie::default()
            }
            .into(),
            Command::Still(c) => Still {
                command: c.into(),
                label: label(),
                ..Still::default()
            }
            .into(),
            Command::Template(c) => Template {
                command: c.into(),
                label: label(),
                ..Template::default()
            }
            .into(),
            Command::Group(c) => GroupItem {
                channel: c.channel(),
                videolayer: c.videolayer(),
                duration: c.duration(),
                disabled: c.disabled(),
                auto_loop: c.auto_loop(),
                auto_loop_delay: c.auto_loop_delay(),
                label: label(),
            }
            .into(),

            // ---- the other items that put something on a layer ----
            Command::Audio(c) => Audio {
                command: c.into(),
                ..Audio::default()
            }
            .into(),
            Command::ClearOutput(c) => ClearOutput { command: c.into() }.into(),
            Command::DeckLinkInput(c) => DeckLinkInput {
                command: c.into(),
                ..DeckLinkInput::default()
            }
            .into(),
            Command::FadeToBlack(c) => FadeToBlack {
                command: c.into(),
                ..FadeToBlack::default()
            }
            .into(),
            Command::FileRecorder(c) => FileRecorder::new(c.into()).into(),
            Command::Html(c) => Html {
                command: c.into(),
                ..Html::default()
            }
            .into(),
            Command::ImageScroller(c) => ImageScroller {
                command: c.into(),
                ..ImageScroller::default()
            }
            .into(),
            Command::NdiInput(c) => NdiInput {
                command: c.into(),
                ..NdiInput::default()
            }
            .into(),
            Command::Print(c) => Print { command: c.into() }.into(),
            Command::RouteChannel(c) => RouteChannel {
                command: c.into(),
                ..RouteChannel::default()
            }
            .into(),
            Command::RouteVideolayer(c) => RouteVideolayer {
                command: c.into(),
                ..RouteVideolayer::default()
            }
            .into(),
            Command::SolidColor(c) => SolidColor {
                command: c.into(),
                ..SolidColor::default()
            }
            .into(),

            // ---- mixer items ----
            Command::Anchor(c) => PlayItem::Anchor(c.into()),
            Command::BlendMode(c) => PlayItem::BlendMode(c.into()),
            Command::Brightness(c) => PlayItem::Brightness(c.into()),
            Command::Chroma(c) => PlayItem::Chroma(c.into()),
            Command::Clip(c) => PlayItem::Clip(c.into()),
            Command::Commit(c) => PlayItem::Commit(c.into()),
            Command::Contrast(c) => PlayItem::Contrast(c.into()),
            Command::Crop(c) => PlayItem::Crop(c.into()),
            Command::Fill(c) => PlayItem::Fill(c.into()),
            Command::Grid(c) => PlayItem::Grid(c.into()),
            Command::Keyer(c) => PlayItem::Keyer(c.into()),
            Command::Levels(c) => PlayItem::Levels(c.into()),
            Command::Opacity(c) => PlayItem::Opacity(c.into()),
            Command::Perspective(c) => PlayItem::Perspective(c.into()),
            Command::Reset(c) => PlayItem::Reset(c.into()),
            Command::Rotation(c) => PlayItem::Rotation(c.into()),
            Command::Saturation(c) => PlayItem::Saturation(c.into()),
            Command::Volume(c) => PlayItem::Volume(c.into()),

            // ---- control items ----
            Command::Custom(c) => PlayItem::CustomCommand(c.into()),
            Command::GpiOutput(c) => PlayItem::GpiOutput(c.into()),
            Command::HttpGet(c) => PlayItem::Http(HttpItem::from(c)),
            Command::HttpPost(c) => PlayItem::Http(HttpItem::from(c)),
            Command::OscOutput(c) => PlayItem::OscOutput(c.into()),
            Command::Playout(c) => PlayItem::PlayoutCommand(c.into()),
            Command::Shell(c) => PlayItem::ShellCommand(c.into()),
            Command::StopAutoLoops(c) => PlayItem::StopAutoLoops(c.into()),
            Command::Separator(c) => PlayItem::Separator(c.into()),
            // A gateway command on a row whose type is not a gateway's cannot
            // come out of the item factory or a file; it would have no widget.
            Command::Gateway(c) => PlayItem::Gateway(GatewayItem::from_command(
                GatewayKind::from_item_type(&item.type_name)?,
                c,
            )),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_commands::item_types;
    use caspar_rundown::file::new_item;
    use caspar_rundown::RundownCommand;

    #[test]
    fn an_invoke_uses_the_templates_override_once() {
        let mut command = Command::for_item_type("TEMPLATE").unwrap();
        if let Command::Template(c) = &mut command {
            c.set_pending_invoke_override("next");
        }
        command.invoke_executed();
        let Command::Template(c) = &command else {
            panic!("a template")
        };
        assert_eq!(c.pending_invoke_override(), "");
    }

    #[test]
    fn every_item_type_of_the_client_is_playable() {
        for item_type in item_types::ALL {
            let item = new_item(item_type).unwrap();
            assert!(Command::play_item(&item).is_some(), "{item_type}");
        }
    }

    #[test]
    fn every_item_type_takes_its_rows_command_and_label() {
        let mut same = Vec::new();
        for item_type in item_types::ALL {
            let mut item = new_item(item_type).unwrap();
            let plain = Command::play_item(&item);
            item.command.base_mut().set_channel(4);
            let moved = Command::play_item(&item);
            item.label = "Renamed".into();
            let renamed = Command::play_item(&item);
            if plain == moved {
                same.push(format!("{item_type}: channel"));
            }
            if ["MOVIE", "STILL", "TEMPLATE", "GROUP"].contains(&item_type) && moved == renamed {
                same.push(format!("{item_type}: label"));
            }
        }
        assert_eq!(same, Vec::<String>::new());
    }

    #[test]
    fn a_movie_row_plays_its_library_name_on_its_effective_channel() {
        let mut item = new_item("MOVIE").unwrap();
        item.label = "Opener".into();
        item.command.set_media_name("AMB");
        item.command.base_mut().set_channel(2);
        item.command.set_channel_override(3);
        let Some(PlayItem::Movie(movie)) = Command::play_item(&item) else {
            panic!("not a movie");
        };
        assert_eq!(movie.label, "Opener");
        assert_eq!(movie.command.video_name, "AMB");
        assert_eq!(movie.command.channel, 3);
        assert!(!movie.state.playing);
    }

    #[test]
    fn a_group_row_carries_its_auto_loop_and_label() {
        let mut item = new_item("GROUP").unwrap();
        item.label = "Loop".into();
        if let Command::Group(group) = &mut item.command {
            group.set_auto_loop(true);
            group.set_auto_loop_delay(8);
        }
        let Some(PlayItem::Group(group)) = Command::play_item(&item) else {
            panic!("not a group");
        };
        assert_eq!(
            group,
            GroupItem {
                auto_loop: true,
                auto_loop_delay: 8,
                label: "Loop".into(),
                ..GroupItem::default()
            }
        );
    }

    #[test]
    fn the_three_gateway_rows_are_told_apart_by_their_type() {
        for (item_type, kind) in [
            ("AUTOPLAYGATEWAY", GatewayKind::AutoPlay),
            ("COMMANDGATEWAY", GatewayKind::Command),
            ("FOCUSGATEWAY", GatewayKind::Focus),
        ] {
            let item = new_item(item_type).unwrap();
            let Some(PlayItem::Gateway(gateway)) = Command::play_item(&item) else {
                panic!("{item_type}");
            };
            assert_eq!(gateway.kind, kind);
        }
        // The same command on a row of another type is nothing to play.
        let mut odd = new_item("AUTOPLAYGATEWAY").unwrap();
        odd.type_name = "MOVIE".into();
        assert!(Command::play_item(&odd).is_none());
    }
}
