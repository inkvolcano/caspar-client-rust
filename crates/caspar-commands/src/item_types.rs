//! The item type names a rundown row is saved under (`Rundown::` in
//! `Common/Global.h`, plus `GROUP`), and the colour a new row of each type
//! gets.

use caspar_common::global::{color, rundown};

/// Group.
pub const GROUP: &str = "GROUP";

/// Every type `Command::for_item_type` knows, in the order the original's
/// `RundownItemFactory` tests them.
pub const ALL: [&str; 46] = [
    rundown::BLENDMODE,
    rundown::BRIGHTNESS,
    rundown::CONTRAST,
    rundown::CLIP,
    rundown::CHROMAKEY,
    rundown::DECKLINKINPUT,
    rundown::NDIINPUT,
    rundown::FILERECORDER,
    rundown::FILL,
    rundown::GRID,
    rundown::GPIOUTPUT,
    rundown::KEYER,
    rundown::LEVELS,
    rundown::AUDIO,
    rundown::MOVIE,
    rundown::STILL,
    rundown::OPACITY,
    rundown::SATURATION,
    rundown::TEMPLATE,
    rundown::VOLUME,
    rundown::COMMIT,
    rundown::IMAGESCROLLER,
    rundown::SEPARATOR,
    rundown::PRINT,
    rundown::CLEAROUTPUT,
    rundown::SOLIDCOLOR,
    rundown::CUSTOMCOMMAND,
    rundown::OSCOUTPUT,
    rundown::PLAYOUTCOMMAND,
    rundown::FADETOBLACK,
    rundown::PERSPECTIVE,
    rundown::ROTATION,
    rundown::ANCHOR,
    rundown::CROP,
    rundown::HTTPGET,
    rundown::HTTPPOST,
    rundown::RESET,
    rundown::HTML,
    rundown::ROUTECHANNEL,
    rundown::ROUTEVIDEOLAYER,
    rundown::AUTOPLAYGATEWAY,
    rundown::FOCUSGATEWAY,
    rundown::COMMANDGATEWAY,
    rundown::STOPAUTOLOOPS,
    rundown::SHELLCOMMAND,
    GROUP,
];

/// Whether the type is one of the three gateway rows, which share
/// `GatewayCommand`.
pub fn is_gateway(item_type: &str) -> bool {
    matches!(
        item_type,
        rundown::AUTOPLAYGATEWAY | rundown::FOCUSGATEWAY | rundown::COMMANDGATEWAY
    )
}

/// The colour the row widget starts with before `color` is read: what a
/// rundown without a `<color>` element shows. Every widget's constructor
/// defaults to `Color::DEFAULT_TRANSPARENT_COLOR` except these four.
pub fn default_color(item_type: &str) -> &'static str {
    match item_type {
        rundown::SEPARATOR => color::DEFAULT_SEPARATOR_COLOR,
        rundown::AUTOPLAYGATEWAY => color::DEFAULT_AUTOPLAYGATEWAY_COLOR,
        rundown::FOCUSGATEWAY => color::DEFAULT_FOCUSGATEWAY_COLOR,
        rundown::COMMANDGATEWAY => color::DEFAULT_COMMANDGATEWAY_COLOR,
        _ => color::DEFAULT_TRANSPARENT_COLOR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;

    #[test]
    fn every_type_makes_a_command() {
        for t in ALL {
            assert!(Command::for_item_type(t).is_some(), "{t}");
        }
        assert!(Command::for_item_type("NOPE").is_none());
    }

    /// Four command constructors start on their own layer
    /// (`this->videolayer = Output::DEFAULT_AUDIO_VIDEOLAYER` and so on).
    #[test]
    fn new_audio_volume_template_and_fade_to_black_start_on_their_own_layer() {
        let layer = |t: &str| Command::for_item_type(t).unwrap().base().videolayer();
        assert_eq!(layer(rundown::AUDIO), 30);
        assert_eq!(layer(rundown::VOLUME), 30);
        assert_eq!(layer(rundown::TEMPLATE), 20);
        assert_eq!(layer(rundown::FADETOBLACK), 20);
        assert_eq!(layer(rundown::MOVIE), 10);
        assert_eq!(layer(rundown::OPACITY), 10);
    }
}
