//! Every playout item built from its real command.
//!
//! The item structs in [`crate::media`] and [`crate::control`] hold what a
//! row widget reads from its command at the moment it acts. The commands
//! themselves - the data a rundown row keeps, edits and saves - are
//! `caspar_commands`' (`Core/Commands`). This module is the only place the
//! two meet: one `From<&XCommand>` per item, field for field what the
//! widget's `execute*` methods read through the command's getters.
//!
//! Three things are the same for every item:
//!
//! * `channel` is `getChannel()`, the preview override when one is set.
//! * The media name (a movie's video name, a template's name and so on) is
//!   the command's own: the row hands it the library model's name when it is
//!   built (`caspar_commands::Command::set_media_name`).
//! * Converting copies; it changes nothing on the command. A template's
//!   pending invoke override is copied too, and whoever fires the Invoke must
//!   take it from the command (`take_pending_invoke_override`) so it is used
//!   once, as in the original.

use caspar_amcp::commands::Corners;
use caspar_commands as cmd;

use crate::control::{
    anchor::AnchorItem,
    blend_mode::BlendModeItem,
    brightness::BrightnessItem,
    chroma::ChromaItem,
    clip::ClipItem,
    commit::CommitItem,
    contrast::ContrastItem,
    crop::CropItem,
    custom_command::CustomCommandItem,
    fill::FillItem,
    gateway::{GatewayItem, GatewayKind},
    gpi_output::GpiOutputItem,
    grid::GridItem,
    http::{HttpItem, Method},
    keyer::KeyerItem,
    levels::LevelsItem,
    opacity::OpacityItem,
    osc_output::OscOutputItem,
    perspective::PerspectiveItem,
    playout_command::PlayoutCommandItem,
    reset::ResetItem,
    rotation::RotationItem,
    saturation::SaturationItem,
    separator::SeparatorItem,
    shell_command::ShellCommandItem,
    stop_auto_loops::StopAutoLoopsItem,
    volume::VolumeItem,
    ItemBase,
};
use crate::media::{
    audio, clear_output, decklink_input, fade_to_black, file_recorder, html, image_scroller, movie,
    ndi_input, print, route_channel, route_videolayer, solid_color, still, template, transform,
};

impl From<&cmd::CommandBase> for ItemBase {
    fn from(base: &cmd::CommandBase) -> Self {
        ItemBase {
            channel: base.channel(),
            videolayer: base.videolayer(),
            delay: base.delay(),
            duration: base.duration(),
            disabled: base.disabled(),
        }
    }
}

// ---- embedded transforms -------------------------------------------------

impl From<&cmd::transform::TransformData> for transform::TransformData {
    fn from(t: &cmd::transform::TransformData) -> Self {
        transform::TransformData {
            fill: t.fill.map(|f| transform::Fill {
                x: f.x,
                y: f.y,
                scale_x: f.scale_x,
                scale_y: f.scale_y,
                mipmap: f.mipmap,
            }),
            clip: t.clip.map(|c| transform::Clip {
                x: c.x,
                y: c.y,
                width: c.width,
                height: c.height,
            }),
            crop: t.crop.map(|c| transform::Crop {
                left: c.left,
                top: c.top,
                right: c.right,
                bottom: c.bottom,
            }),
            anchor: t.anchor.map(|a| transform::Anchor { x: a.x, y: a.y }),
            perspective: t.perspective.map(|p| transform::Perspective {
                corners: Corners {
                    upper_left: (p.ul_x, p.ul_y),
                    upper_right: (p.ur_x, p.ur_y),
                    lower_right: (p.lr_x, p.lr_y),
                    lower_left: (p.ll_x, p.ll_y),
                },
                mipmap: p.mipmap,
            }),
            opacity: t.opacity,
            rotation: t.rotation,
            brightness: t.brightness,
            contrast: t.contrast,
            saturation: t.saturation,
            volume: t.volume,
            levels: t.levels.map(|l| transform::Levels {
                min_in: l.min_in,
                max_in: l.max_in,
                gamma: l.gamma,
                min_out: l.min_out,
                max_out: l.max_out,
            }),
            blend_mode: t.blend_mode,
            keyer: t.keyer,
            entrance: t.entrance.as_ref().map(|e| transform::Entrance {
                property: e.property.clone(),
                from: e.from,
                to: e.to,
                duration: e.duration,
                tween: e.tween.clone(),
            }),
        }
    }
}

// ---- media items ----------------------------------------------------------

impl From<&cmd::AudioCommand> for audio::AudioCommand {
    fn from(c: &cmd::AudioCommand) -> Self {
        audio::AudioCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            trigger_on_next: c.trigger_on_next(),
            audio_name: c.audio_name().to_string(),
            transition: c.transition().to_string(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            direction: c.direction().to_string(),
            looping: c.looping(),
            use_auto: c.use_auto(),
            transform: c.transform().into(),
        }
    }
}

impl From<&cmd::ClearOutputCommand> for clear_output::ClearOutputCommand {
    fn from(c: &cmd::ClearOutputCommand) -> Self {
        clear_output::ClearOutputCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            trigger_on_next: c.trigger_on_next(),
            clear_channel: c.clear_channel(),
        }
    }
}

impl From<&cmd::DeckLinkInputCommand> for decklink_input::DeckLinkInputCommand {
    fn from(c: &cmd::DeckLinkInputCommand) -> Self {
        decklink_input::DeckLinkInputCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            device: c.device(),
            format: c.format().to_string(),
        }
    }
}

impl From<&cmd::FadeToBlackCommand> for fade_to_black::FadeToBlackCommand {
    fn from(c: &cmd::FadeToBlackCommand) -> Self {
        fade_to_black::FadeToBlackCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            trigger_on_next: c.trigger_on_next(),
            color: c.color().to_string(),
            transition: c.transition().to_string(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            direction: c.direction().to_string(),
            use_auto: c.use_auto(),
        }
    }
}

impl From<&cmd::FileRecorderCommand> for file_recorder::FileRecorderCommand {
    fn from(c: &cmd::FileRecorderCommand) -> Self {
        file_recorder::FileRecorderCommand {
            channel: c.channel(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            output: c.output().to_string(),
            preset: c.preset().to_string(),
            with_alpha: c.with_alpha(),
        }
    }
}

impl From<&cmd::HtmlCommand> for html::HtmlCommand {
    fn from(c: &cmd::HtmlCommand) -> Self {
        html::HtmlCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            trigger_on_next: c.trigger_on_next(),
            url: c.url().to_string(),
            transition: c.transition().to_string(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            direction: c.direction().to_string(),
            freeze_on_load: c.freeze_on_load(),
            use_auto: c.use_auto(),
            transform: c.transform().into(),
        }
    }
}

impl From<&cmd::ImageScrollerCommand> for image_scroller::ImageScrollerCommand {
    fn from(c: &cmd::ImageScrollerCommand) -> Self {
        image_scroller::ImageScrollerCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            image_scroller_name: c.image_scroller_name().to_string(),
            blur: c.blur(),
            speed: c.speed(),
            premultiply: c.premultiply(),
            progressive: c.progressive(),
            transform: c.transform().into(),
        }
    }
}

impl From<&cmd::MovieCommand> for movie::MovieCommand {
    fn from(c: &cmd::MovieCommand) -> Self {
        movie::MovieCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            trigger_on_next: c.trigger_on_next(),
            auto_play: c.auto_play(),
            video_name: c.video_name().to_string(),
            transition: c.transition().to_string(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            direction: c.direction().to_string(),
            seek: c.seek(),
            length: c.length(),
            looping: c.looping(),
            freeze_on_load: c.freeze_on_load(),
            auto_loop: c.auto_loop(),
            auto_loop_delay: c.auto_loop_delay(),
            transform: c.transform().into(),
        }
    }
}

impl From<&cmd::NdiInputCommand> for ndi_input::NdiInputCommand {
    fn from(c: &cmd::NdiInputCommand) -> Self {
        ndi_input::NdiInputCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            source: c.source().to_string(),
            transition: c.transition().to_string(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            direction: c.direction().to_string(),
            low_bandwidth: c.low_bandwidth(),
        }
    }
}

impl From<&cmd::PrintCommand> for print::PrintCommand {
    fn from(c: &cmd::PrintCommand) -> Self {
        print::PrintCommand {
            channel: c.channel(),
            delay: c.delay(),
            disabled: c.disabled(),
            output: c.output().to_string(),
        }
    }
}

impl From<&cmd::RouteChannelCommand> for route_channel::RouteChannelCommand {
    fn from(c: &cmd::RouteChannelCommand) -> Self {
        route_channel::RouteChannelCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            from_channel: c.from_channel(),
            output_delay: c.output_delay(),
        }
    }
}

impl From<&cmd::RouteVideolayerCommand> for route_videolayer::RouteVideolayerCommand {
    fn from(c: &cmd::RouteVideolayerCommand) -> Self {
        route_videolayer::RouteVideolayerCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            from_channel: c.from_channel(),
            from_videolayer: c.from_videolayer(),
            output_delay: c.output_delay(),
        }
    }
}

/// The colour is the one the user picked (`getColor()`); the item
/// premultiplies it when it sends, as `getPremultipliedColor()` does.
impl From<&cmd::SolidColorCommand> for solid_color::SolidColorCommand {
    fn from(c: &cmd::SolidColorCommand) -> Self {
        solid_color::SolidColorCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            trigger_on_next: c.trigger_on_next(),
            color: c.color().to_string(),
            transition: c.transition().to_string(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            direction: c.direction().to_string(),
            use_auto: c.use_auto(),
        }
    }
}

impl From<&cmd::StillCommand> for still::StillCommand {
    fn from(c: &cmd::StillCommand) -> Self {
        still::StillCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            trigger_on_next: c.trigger_on_next(),
            auto_play: c.auto_play(),
            image_name: c.image_name().to_string(),
            transition: c.transition().to_string(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            direction: c.direction().to_string(),
            use_auto: c.use_auto(),
            auto_loop: c.auto_loop(),
            auto_loop_delay: c.auto_loop_delay(),
            transform: c.transform().into(),
        }
    }
}

impl From<&cmd::TemplateCommand> for template::TemplateData {
    fn from(c: &cmd::TemplateCommand) -> Self {
        template::TemplateData {
            models: c
                .template_data_models()
                .iter()
                .map(|m| (m.key().to_string(), m.value().to_string()))
                .collect(),
            use_stored_data: c.use_stored_data(),
            send_as_json: c.send_as_json(),
            use_uppercase_data: c.use_uppercase_data(),
            newline_behavior: template::NewlineBehavior::from_index(c.newline_behavior()),
        }
    }
}

impl From<&cmd::TemplateCommand> for template::TemplateCommand {
    fn from(c: &cmd::TemplateCommand) -> Self {
        template::TemplateCommand {
            channel: c.channel(),
            videolayer: c.videolayer(),
            delay: c.delay(),
            duration: c.duration(),
            disabled: c.disabled(),
            flashlayer: c.flashlayer(),
            trigger_on_next: c.trigger_on_next(),
            auto_play: c.auto_play(),
            template_name: c.template_name().to_string(),
            data: c.into(),
            invokes: c.invokes().to_vec(),
            invoke_hotkey_index: c.invoke_hotkey_index(),
            pending_invoke_override: c.pending_invoke_override().to_string(),
            auto_loop: c.auto_loop(),
            auto_loop_delay: c.auto_loop_delay(),
            transform: c.transform().into(),
        }
    }
}

// ---- mixer and control items ---------------------------------------------

impl From<&cmd::AnchorCommand> for AnchorItem {
    fn from(c: &cmd::AnchorCommand) -> Self {
        AnchorItem {
            base: ItemBase::from(&**c),
            position_x: c.position_x(),
            position_y: c.position_y(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            trigger_on_next: c.trigger_on_next(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::BlendModeCommand> for BlendModeItem {
    fn from(c: &cmd::BlendModeCommand) -> Self {
        BlendModeItem {
            base: ItemBase::from(&**c),
            blend_mode: c.blend_mode().to_string(),
        }
    }
}

impl From<&cmd::BrightnessCommand> for BrightnessItem {
    fn from(c: &cmd::BrightnessCommand) -> Self {
        BrightnessItem {
            base: ItemBase::from(&**c),
            brightness: c.brightness(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::ChromaCommand> for ChromaItem {
    fn from(c: &cmd::ChromaCommand) -> Self {
        ChromaItem {
            base: ItemBase::from(&**c),
            key: c.key().to_string(),
            threshold: c.threshold(),
            spread: c.spread(),
            spill: c.spill(),
        }
    }
}

impl From<&cmd::ClipCommand> for ClipItem {
    fn from(c: &cmd::ClipCommand) -> Self {
        ClipItem {
            base: ItemBase::from(&**c),
            left: c.left(),
            top: c.top(),
            width: c.width(),
            height: c.height(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::CommitCommand> for CommitItem {
    fn from(c: &cmd::CommitCommand) -> Self {
        CommitItem {
            base: ItemBase::from(&**c),
        }
    }
}

impl From<&cmd::ContrastCommand> for ContrastItem {
    fn from(c: &cmd::ContrastCommand) -> Self {
        ContrastItem {
            base: ItemBase::from(&**c),
            contrast: c.contrast(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::CropCommand> for CropItem {
    fn from(c: &cmd::CropCommand) -> Self {
        CropItem {
            base: ItemBase::from(&**c),
            left: c.left(),
            top: c.top(),
            right: c.right(),
            bottom: c.bottom(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::CustomCommand> for CustomCommandItem {
    fn from(c: &cmd::CustomCommand) -> Self {
        CustomCommandItem {
            base: ItemBase::from(&**c),
            stop_command: c.stop_command().to_string(),
            play_command: c.play_command().to_string(),
            load_command: c.load_command().to_string(),
            pause_command: c.pause_command().to_string(),
            next_command: c.next_command().to_string(),
            update_command: c.update_command().to_string(),
            invoke_command: c.invoke_command().to_string(),
            preview_command: c.preview_command().to_string(),
            clear_command: c.clear_command().to_string(),
            clear_videolayer_command: c.clear_videolayer_command().to_string(),
            clear_channel_command: c.clear_channel_command().to_string(),
            trigger_on_next: c.trigger_on_next(),
        }
    }
}

impl From<&cmd::FillCommand> for FillItem {
    fn from(c: &cmd::FillCommand) -> Self {
        FillItem {
            base: ItemBase::from(&**c),
            position_x: c.position_x(),
            position_y: c.position_y(),
            scale_x: c.scale_x(),
            scale_y: c.scale_y(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            trigger_on_next: c.trigger_on_next(),
            defer: c.defer(),
            use_mipmap: c.use_mipmap(),
        }
    }
}

impl From<&cmd::GpiOutputCommand> for GpiOutputItem {
    fn from(c: &cmd::GpiOutputCommand) -> Self {
        GpiOutputItem {
            base: ItemBase::from(&**c),
            gpo_port: c.gpo_port(),
            trigger_on_next: c.trigger_on_next(),
        }
    }
}

impl From<&cmd::GridCommand> for GridItem {
    fn from(c: &cmd::GridCommand) -> Self {
        GridItem {
            base: ItemBase::from(&**c),
            grid: c.grid(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::KeyerCommand> for KeyerItem {
    fn from(c: &cmd::KeyerCommand) -> Self {
        KeyerItem {
            base: ItemBase::from(&**c),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::LevelsCommand> for LevelsItem {
    fn from(c: &cmd::LevelsCommand) -> Self {
        LevelsItem {
            base: ItemBase::from(&**c),
            min_in: c.min_in(),
            max_in: c.max_in(),
            gamma: c.gamma(),
            min_out: c.min_out(),
            max_out: c.max_out(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::OpacityCommand> for OpacityItem {
    fn from(c: &cmd::OpacityCommand) -> Self {
        OpacityItem {
            base: ItemBase::from(&**c),
            opacity: c.opacity(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            trigger_on_next: c.trigger_on_next(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::OscOutputCommand> for OscOutputItem {
    fn from(c: &cmd::OscOutputCommand) -> Self {
        OscOutputItem {
            base: ItemBase::from(&**c),
            output: c.output().to_string(),
            path: c.path().to_string(),
            message: c.message().to_string(),
            message_type: c.osc_type().to_string(),
            use_bundle: c.use_bundle(),
            trigger_on_next: c.trigger_on_next(),
        }
    }
}

impl From<&cmd::PerspectiveCommand> for PerspectiveItem {
    fn from(c: &cmd::PerspectiveCommand) -> Self {
        PerspectiveItem {
            base: ItemBase::from(&**c),
            upper_left_x: c.upper_left_x(),
            upper_left_y: c.upper_left_y(),
            upper_right_x: c.upper_right_x(),
            upper_right_y: c.upper_right_y(),
            lower_right_x: c.lower_right_x(),
            lower_right_y: c.lower_right_y(),
            lower_left_x: c.lower_left_x(),
            lower_left_y: c.lower_left_y(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            trigger_on_next: c.trigger_on_next(),
            defer: c.defer(),
            use_mipmap: c.use_mipmap(),
        }
    }
}

impl From<&cmd::PlayoutCommand> for PlayoutCommandItem {
    fn from(c: &cmd::PlayoutCommand) -> Self {
        PlayoutCommandItem {
            base: ItemBase::from(&**c),
            playout_command: c.playout_command().to_string(),
        }
    }
}

impl From<&cmd::ResetCommand> for ResetItem {
    fn from(c: &cmd::ResetCommand) -> Self {
        ResetItem {
            base: ItemBase::from(&**c),
        }
    }
}

impl From<&cmd::RotationCommand> for RotationItem {
    fn from(c: &cmd::RotationCommand) -> Self {
        RotationItem {
            base: ItemBase::from(&**c),
            rotation: c.rotation(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            trigger_on_next: c.trigger_on_next(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::SaturationCommand> for SaturationItem {
    fn from(c: &cmd::SaturationCommand) -> Self {
        SaturationItem {
            base: ItemBase::from(&**c),
            saturation: c.saturation(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::SeparatorCommand> for SeparatorItem {
    fn from(c: &cmd::SeparatorCommand) -> Self {
        SeparatorItem {
            base: ItemBase::from(&**c),
        }
    }
}

impl From<&cmd::ShellCommand> for ShellCommandItem {
    fn from(c: &cmd::ShellCommand) -> Self {
        ShellCommandItem {
            base: ItemBase::from(&**c),
            command_line: c.command_line().to_string(),
            working_directory: c.working_directory().to_string(),
            wait_for_finish: c.wait_for_finish(),
            timeout: c.timeout(),
            trigger_on_next: c.trigger_on_next(),
        }
    }
}

impl From<&cmd::StopAutoLoopsCommand> for StopAutoLoopsItem {
    fn from(c: &cmd::StopAutoLoopsCommand) -> Self {
        StopAutoLoopsItem {
            base: ItemBase::from(&**c),
        }
    }
}

impl From<&cmd::VolumeCommand> for VolumeItem {
    fn from(c: &cmd::VolumeCommand) -> Self {
        VolumeItem {
            base: ItemBase::from(&**c),
            volume: c.volume(),
            transition_duration: c.transition_duration(),
            tween: c.tween().to_string(),
            defer: c.defer(),
        }
    }
}

impl From<&cmd::HttpGetCommand> for HttpItem {
    fn from(c: &cmd::HttpGetCommand) -> Self {
        HttpItem {
            method: Method::Get,
            base: ItemBase::from(&**c),
            url: c.url().to_string(),
            http_data: c.http_data(),
            trigger_on_next: c.trigger_on_next(),
        }
    }
}

impl From<&cmd::HttpPostCommand> for HttpItem {
    fn from(c: &cmd::HttpPostCommand) -> Self {
        HttpItem {
            method: Method::Post,
            base: ItemBase::from(&**c),
            url: c.url().to_string(),
            http_data: c.http_data(),
            trigger_on_next: c.trigger_on_next(),
        }
    }
}

impl GatewayKind {
    /// The gateway a rundown item type names; the three share one command
    /// class, so the type is what tells them apart.
    pub fn from_item_type(item_type: &str) -> Option<GatewayKind> {
        use caspar_common::global::rundown;
        match item_type {
            rundown::AUTOPLAYGATEWAY => Some(GatewayKind::AutoPlay),
            rundown::COMMANDGATEWAY => Some(GatewayKind::Command),
            rundown::FOCUSGATEWAY => Some(GatewayKind::Focus),
            _ => None,
        }
    }
}

impl GatewayItem {
    /// A gateway item from its command and which of the three it is.
    pub fn from_command(kind: GatewayKind, c: &cmd::GatewayCommand) -> Self {
        GatewayItem {
            kind,
            base: ItemBase::from(&**c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_commands::{Command, KeyValueModel};

    /// Both crates took their defaults from the C++ on their own; a command
    /// with its defaults must convert to the item with its defaults.
    #[test]
    fn default_commands_convert_to_default_items() {
        let mut differing = Vec::new();
        macro_rules! same {
            ($($command:ident => $item:ty),* $(,)?) => {$(
                let converted = <$item>::from(&cmd::$command::default());
                if converted != <$item>::default() {
                    differing.push(format!(
                        "{}:\n  from command {converted:?}\n  item default {:?}",
                        stringify!($command),
                        <$item>::default()
                    ));
                }
            )*};
        }
        same!(
            AudioCommand => audio::AudioCommand,
            ClearOutputCommand => clear_output::ClearOutputCommand,
            DeckLinkInputCommand => decklink_input::DeckLinkInputCommand,
            FadeToBlackCommand => fade_to_black::FadeToBlackCommand,
            FileRecorderCommand => file_recorder::FileRecorderCommand,
            HtmlCommand => html::HtmlCommand,
            ImageScrollerCommand => image_scroller::ImageScrollerCommand,
            MovieCommand => movie::MovieCommand,
            NdiInputCommand => ndi_input::NdiInputCommand,
            PrintCommand => print::PrintCommand,
            RouteChannelCommand => route_channel::RouteChannelCommand,
            RouteVideolayerCommand => route_videolayer::RouteVideolayerCommand,
            SolidColorCommand => solid_color::SolidColorCommand,
            StillCommand => still::StillCommand,
            TemplateCommand => template::TemplateCommand,
        );
        assert!(differing.is_empty(), "{}", differing.join("\n"));
    }

    /// The other direction of the test above: a command's own values make it
    /// through, not the item's defaults.
    #[test]
    fn a_changed_channel_reaches_every_item() {
        let mut differing = Vec::new();
        macro_rules! carried {
            ($($command:ident => $item:ty),* $(,)?) => {$(
                let mut command = cmd::$command::default();
                command.set_channel(7);
                let converted = <$item>::from(&command);
                if converted.channel != 7 {
                    differing.push(stringify!($command));
                }
            )*};
        }
        carried!(
            AudioCommand => audio::AudioCommand,
            ClearOutputCommand => clear_output::ClearOutputCommand,
            DeckLinkInputCommand => decklink_input::DeckLinkInputCommand,
            FadeToBlackCommand => fade_to_black::FadeToBlackCommand,
            FileRecorderCommand => file_recorder::FileRecorderCommand,
            HtmlCommand => html::HtmlCommand,
            ImageScrollerCommand => image_scroller::ImageScrollerCommand,
            MovieCommand => movie::MovieCommand,
            NdiInputCommand => ndi_input::NdiInputCommand,
            PrintCommand => print::PrintCommand,
            RouteChannelCommand => route_channel::RouteChannelCommand,
            RouteVideolayerCommand => route_videolayer::RouteVideolayerCommand,
            SolidColorCommand => solid_color::SolidColorCommand,
            StillCommand => still::StillCommand,
            TemplateCommand => template::TemplateCommand,
        );
        assert!(differing.is_empty(), "{differing:?}");
    }

    #[test]
    fn a_custom_command_keeps_its_texts() {
        let mut command = cmd::CustomCommand::default();
        command.set_channel(5);
        command.set_play_command("PLAY 1-1 RED");
        command.set_stop_command("STOP 1-1");
        let item = CustomCommandItem::from(&command);
        assert_eq!(item.base.channel, 5);
        assert_eq!(item.play_command, "PLAY 1-1 RED");
        assert_eq!(item.stop_command, "STOP 1-1");
    }

    #[test]
    fn gateway_kinds_come_from_the_item_type() {
        use caspar_common::global::rundown;
        assert_eq!(
            GatewayKind::from_item_type(rundown::AUTOPLAYGATEWAY),
            Some(GatewayKind::AutoPlay)
        );
        assert_eq!(
            GatewayKind::from_item_type(rundown::COMMANDGATEWAY),
            Some(GatewayKind::Command)
        );
        assert_eq!(
            GatewayKind::from_item_type(rundown::FOCUSGATEWAY),
            Some(GatewayKind::Focus)
        );
        assert_eq!(GatewayKind::from_item_type("MOVIE"), None);
    }

    #[test]
    fn the_channel_is_the_preview_override_when_one_is_set() {
        let mut movie = cmd::MovieCommand::default();
        movie.set_channel(3);
        movie.set_channel_override(2);
        assert_eq!(movie::MovieCommand::from(&movie).channel, 2);

        let mut opacity = cmd::OpacityCommand::default();
        opacity.set_channel(3);
        opacity.set_channel_override(2);
        assert_eq!(OpacityItem::from(&opacity).base.channel, 2);
    }

    #[test]
    fn the_media_name_comes_from_the_command() {
        let mut command = Command::for_item_type("MOVIE").unwrap();
        command.set_media_name("AMB");
        let Command::Movie(movie) = &command else {
            unreachable!()
        };
        assert_eq!(movie::MovieCommand::from(movie).video_name, "AMB");
    }

    /// `getTemplateData` is ported in both crates (the command's own and the
    /// item's); they must give the same text for the same rows.
    #[test]
    fn template_data_text_is_the_commands() {
        let rows = vec![
            KeyValueModel::new("f0", "Line \"one\"\nnext <b>"),
            KeyValueModel::new("f1", "ünï & co"),
            KeyValueModel::new("f0", "again"),
        ];
        for (stored, json, upper, newline) in [
            (false, false, false, 2),
            (false, false, true, 0),
            (false, false, false, 1),
            (false, true, false, 2),
            (false, true, true, 2),
            (true, false, false, 2),
        ] {
            let mut command = cmd::TemplateCommand::default();
            command.set_template_data_models(rows.clone());
            command.set_use_stored_data(stored);
            command.set_send_as_json(json);
            command.set_use_uppercase_data(upper);
            command.set_newline_behavior(newline);
            assert_eq!(
                template::TemplateData::from(&command).text(),
                command.template_data(),
                "stored {stored} json {json} upper {upper} newline {newline}"
            );
        }
    }

    #[test]
    fn a_pending_invoke_override_is_copied_and_left_on_the_command() {
        let mut command = cmd::TemplateCommand::default();
        command.set_pending_invoke_override("next");
        let item = template::TemplateCommand::from(&command);
        assert_eq!(item.pending_invoke_override, "next");
        assert_eq!(command.take_pending_invoke_override(), "next");
    }

    #[test]
    fn http_rows_become_query_items_in_order() {
        let mut get = cmd::HttpGetCommand::default();
        get.set_url("http://x/");
        get.set_http_data_models(vec![
            KeyValueModel::new("b", "2"),
            KeyValueModel::new("a", "1 1"),
        ]);
        let item = HttpItem::from(&get);
        assert_eq!(item.method, Method::Get);
        assert_eq!(
            item.http_data,
            [
                ("b".to_string(), "2".to_string()),
                ("a".to_string(), "1 1".to_string())
            ]
        );
        assert_eq!(
            HttpItem::from(&cmd::HttpPostCommand::default()).method,
            Method::Post
        );
    }

    #[test]
    fn an_embedded_transform_converts_field_for_field() {
        let data = cmd::transform::TransformData {
            perspective: Some(cmd::transform::Perspective {
                ul_x: 0.1,
                ul_y: 0.2,
                ur_x: 0.9,
                ur_y: 0.3,
                lr_x: 0.8,
                lr_y: 0.7,
                ll_x: 0.4,
                ll_y: 0.6,
                mipmap: true,
            }),
            opacity: Some(0.5),
            blend_mode: Some(3),
            ..Default::default()
        };
        let item = transform::TransformData::from(&data);
        let perspective = item.perspective.unwrap();
        assert_eq!(perspective.corners.upper_left, (0.1, 0.2));
        assert_eq!(perspective.corners.upper_right, (0.9, 0.3));
        assert_eq!(perspective.corners.lower_right, (0.8, 0.7));
        assert_eq!(perspective.corners.lower_left, (0.4, 0.6));
        assert!(perspective.mipmap);
        assert_eq!(item.opacity, Some(0.5));
        assert_eq!(item.blend_mode, Some(3));
        assert!(item.has_any_transform());
        assert!(
            !transform::TransformData::from(&cmd::transform::TransformData::default())
                .has_any_transform()
        );
    }

    #[test]
    fn the_item_type_tells_the_gateways_apart() {
        assert_eq!(
            GatewayKind::from_item_type("FOCUSGATEWAY"),
            Some(GatewayKind::Focus)
        );
        assert_eq!(GatewayKind::from_item_type("MOVIE"), None);
        let mut gateway = cmd::GatewayCommand::default();
        gateway.set_disabled(true);
        assert!(GatewayItem::from_command(GatewayKind::AutoPlay, &gateway).execute());
    }
}
